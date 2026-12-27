# Tries the file manager on a real desktop: how fast it is there, what it costs, and that folders
# open in it only while that is wished for. It changes what opens folders, so it is meant for a build machine.
#   pwsh scripts/files-test.ps1 -Exe target\fast\examples\files.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "files-test")
$limits = @{
  "start"  = 1200 # ms until the window can be seen
  "memory" = 40   # MB that belong to it alone, with 3000 files listed
  "idle"   = 0.3  # % of one core with nothing going on
}
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Desk {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct Box { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box b);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr x);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // The titles of the windows of one process, or of every folder window of Explorer.
  static List<IntPtr> All(uint of) {
    var v = new List<IntPtr>();
    EnumWindows((h, l) => {
      var s = new StringBuilder(64); GetClassName(h, s, 64); uint pid; GetWindowThreadProcessId(h, out pid);
      if (IsWindowVisible(h) && (of == 0 ? s.ToString() == "CabinetWClass" : pid == of)) v.Add(h);
      return true;
    }, IntPtr.Zero);
    return v;
  }
  public static string[] Titles(uint of) {
    var v = new List<string>();
    foreach (var h in All(of)) { var t = new StringBuilder(260); GetWindowText(h, t, 260); if (t.Length > 0) v.Add(t.ToString()); }
    return v.ToArray();
  }
  // Windows without a title, and what they are.
  public static string[] Nameless(uint of) {
    var v = new List<string>();
    foreach (var h in All(of)) {
      var t = new StringBuilder(260); GetWindowText(h, t, 260); if (t.Length > 0) continue;
      GetClassName(h, t, 260); Box b; GetWindowRect(h, out b); v.Add(t + " " + (b.R - b.L) + "x" + (b.B - b.T) + " at " + b.L + "," + b.T);
    }
    return v.ToArray();
  }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  public static string InFront() {
    var h = GetForegroundWindow(); var c = new StringBuilder(128); var t = new StringBuilder(128);
    GetClassName(h, c, 128); GetWindowText(h, t, 128);
    return c + " \"" + t + "\"";
  }
  public static void Close(uint of) { foreach (var h in All(of)) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static void Front(uint of) { foreach (var h in All(of)) { keybd_event(0x12, 0, 0, IntPtr.Zero); keybd_event(0x12, 0, 2, IntPtr.Zero); SetForegroundWindow(h); } }
  public static void WinE() {
    keybd_event(0x5B, 0, 0, IntPtr.Zero); keybd_event(0x45, 0, 0, IntPtr.Zero); keybd_event(0x45, 0, 2, IntPtr.Zero); keybd_event(0x5B, 0, 2, IntPtr.Zero);
  }
}
"@
$failed = @()
function Say($t) { Write-Host $t; Add-Content "$Out\report.txt" $t }
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name } }
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
}
# Whatever comes up in between would get the keys, so ours is brought back first, and the report says so.
function Keys($k) {
  if ([Desk]::InFront() -notmatch "^SkewWindow ") {
    Say "      in the way: $([Desk]::InFront())"
    Calm; Ours | ForEach-Object { [Desk]::Front($_.Id) }; Start-Sleep 1
  }
  [Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds (400 * $slow)
}
function Wait($seconds, [scriptblock]$for) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $for) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 10 }
  $null
}
function Ours { @(Get-Process files -ErrorAction SilentlyContinue) }
function OurTitles { @(Ours | ForEach-Object { [Desk]::Titles($_.Id) }) }
function CloseAll {
  Ours | ForEach-Object { [Desk]::Close($_.Id) }
  [Desk]::Close(0)
  Check "the windows close" ($null -ne (Wait 10 { (Ours).Count -eq 0 -and [Desk]::Titles(0).Count -eq 0 }))
}

# The questions of a new machine cover everything.
foreach ($i in 1..3) {
  Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep 4
}
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 10 }
# On a new machine Start or the search opens by itself and keeps the keyboard, and Windows 11 on ARM offers
# to install Linux in a window that takes any key for a yes.
function Calm {
  Get-Process wsl -ErrorAction SilentlyContinue | ForEach-Object { Say "      closing wsl"; Stop-Process $_ -Force -ErrorAction SilentlyContinue; Start-Sleep 1 }
  foreach ($i in 1..5) {
    if ([Desk]::InFront() -notmatch '"(Search|Start)"') { return }
    Say "      closing $([Desk]::InFront())"
    [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 2
  }
}

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-files-test-data"
$dir = Join-Path ([IO.Path]::GetTempPath()) "skew files test"
New-Item -ItemType Directory -Force $env:SKEW_HOME, "$dir\many", "$dir\work\Inside" | Out-Null
foreach ($i in 1..3000) { [IO.File]::WriteAllText("$dir\many\Note $i.txt", "x" * ($i % 500)) }
[IO.File]::WriteAllText("$dir\work\one.txt", "first"); [IO.File]::WriteAllText("$dir\work\two.txt", "second")

Say "How fast it is and what it costs"
$slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }
$times = foreach ($i in 1..4) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process $Exe "--files", "`"$dir\many`"" -PassThru
  $null = Wait 20 { [Desk]::Titles($p.Id).Count -gt 0 }
  $t.ElapsedMilliseconds
  if ($i -lt 4) { Start-Sleep 1; [Desk]::Close($p.Id); $null = $p.WaitForExit(10000) }
}
Say "      window after $($times -join ', ') ms"
$best = ($times | Measure-Object -Minimum).Minimum
Check "start is $best, at most $($limits.start * $slow)" ($best -le $limits.start * $slow)
Calm; [Desk]::Front($p.Id); Start-Sleep 2
foreach ($i in 1..8) { Keys "{PGDN}" }
Shot "1-many"
$p.Refresh(); $mb = [int]($p.PrivateMemorySize64 / 1MB)
Check "memory is $mb, at most $($limits.memory * $slow)" ($mb -le $limits.memory * $slow)
Start-Sleep 3
$p.Refresh(); $a = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 12; $p.Refresh()
$idle = ($p.TotalProcessorTime.TotalMilliseconds - $a) / 120
Check ("idle is {0:n2}, at most {1}" -f $idle, ($limits.idle * $slow)) ($idle -le $limits.idle * $slow)
CloseAll

Say "Working with it by keyboard"
Calm
$p = Start-Process $Exe "--files", "`"$dir\work`"" -PassThru
$null = Wait 20 { [Desk]::Titles($p.Id).Count -gt 0 }
Start-Sleep (2 * $slow); [Desk]::Front($p.Id); Start-Sleep 1
Say "      now in front: $([Desk]::InFront())"
Shot "2-before"
Keys "o"; Keys "^c"; Keys "^v"; Start-Sleep 1
$copied = $null -ne (Wait 8 { (Get-ChildItem "$dir\work" -File).Count -eq 3 })
Check "copied beside itself" $copied
Shot "2-copied"
Keys "^z"; Start-Sleep 1
Check "and undone" ($copied -and $null -ne (Wait 8 { ((Get-ChildItem "$dir\work" -File).Count -eq 2) }))
Keys "o"; Keys "{DEL}"; Start-Sleep 1
$deleted = $null -ne (Wait 8 { -not (Test-Path "$dir\work\one.txt") })
Check "deleted" $deleted
Keys "^z"; Start-Sleep 1
Check "and back from the Recycle Bin" ($deleted -and $null -ne (Wait 8 { ((Test-Path "$dir\work\one.txt") -and [IO.File]::ReadAllText("$dir\work\one.txt") -eq "first") }))
Keys "t"; Keys "{F2}"; Keys "^a"; Keys "three.txt"; Shot "3-renaming"; Keys "{ENTER}"; Start-Sleep 1
Check "renamed" ($null -ne (Wait 8 { ((Test-Path "$dir\work\three.txt") -and -not (Test-Path "$dir\work\two.txt")) }))
[IO.File]::WriteAllText("$dir\work\new.txt", "from outside"); Start-Sleep 1
Shot "4-new-file"
# The same names in two folders.
[IO.File]::WriteAllText("$dir\work\Inside\one.txt", "the other one")
Keys "o"; Keys "^c"; Keys "i"; Keys "{ENTER}"; Start-Sleep 1; Keys "^v"; Start-Sleep 1
Shot "5-taken"
Keys "{ENTER}"; Start-Sleep 1
Check "both are kept" ($null -ne (Wait 8 { ((Get-ChildItem "$dir\work\Inside" -File).Count -eq 2 -and [IO.File]::ReadAllText("$dir\work\Inside\one.txt") -eq "the other one") }))
CloseAll

Say "Folders open in it"
function Opens($what, [scriptblock]$how, $ours) {
  & $how
  $ms = Wait 15 { (OurTitles).Count -gt 0 -or [Desk]::Titles(0).Count -gt 0 }
  Start-Sleep 3 # to see whether more come
  $o = @(OurTitles); $e = @([Desk]::Titles(0))
  Say "      $what after $ms ms: ours [$($o -join '; ')], Explorer [$($e -join '; ')], processes $((Ours).Count)"
  Ours | ForEach-Object { [Desk]::Nameless($_.Id) } | ForEach-Object { Say "      also $_" }
  Check "$what opens in $(if ($ours) { 'Skew' } else { 'Explorer' })" $(if ($ours) { $o.Count -eq 1 -and $e.Count -eq 0 } else { $o.Count -eq 0 -and $e.Count -eq 1 })
  CloseAll
}
$keys = "HKCU:\Software\Classes\Directory\shell", "HKCU:\Software\Classes\Drive\shell", "HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}"
$before = @($keys | ForEach-Object { Test-Path $_ })
Opens "a folder, before," { Start-Process "$dir\work" } $false
Start-Process $Exe "--take-over", "on" -Wait
Opens "a folder" { Start-Process "$dir\work" } $true
Opens "a drive" { Start-Process "C:\" } $true
# Whoever names Explorer gets Explorer. That is why Skew can hand a folder on to it without getting it back.
Opens "explorer.exe with a folder" { Start-Process explorer.exe "`"$dir\work`"" } $false
Opens "Win+E" { [Desk]::WinE() } $true
Opens "the Recycle Bin" { Start-Process explorer.exe "shell:RecycleBinFolder" } $false
Opens "the Control Panel" { Start-Process explorer.exe "shell:ControlPanelFolder" } $false
Start-Process $Exe "--take-over", "off" -Wait
Opens "a folder, after," { Start-Process "$dir\work" } $false
Opens "Win+E, after," { [Desk]::WinE() } $false
$after = @($keys | ForEach-Object { Test-Path $_ })
Check "no key is left" ((-join $before) -eq (-join $after))

if ($failed) { Say "$($failed.Count) failed"; exit 1 }
Say "all good"
