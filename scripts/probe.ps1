param([string]$Bin)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path "$Bin\skewfiles.exe").Path; $skew = (Resolve-Path "$Bin\skew.exe").Path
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
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string p);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr folder, uint n, IntPtr[] items, uint flags);
  // As browsers do it for "Show in folder".
  public static int Reveal(string file) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(file), 0, null, 0); }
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
function Say($t) { Write-Host "## $t" }
function Wait($seconds, [scriptblock]$for) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $for) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 10 }
  $null
}
function Ours { @(Get-Process skewfiles -ErrorAction SilentlyContinue) }
function Mine { @(Ours | ForEach-Object { [Desk]::Titles($_.Id) }) }
function Theirs { @([Desk]::Titles(0)) }
function Away {
  Ours | ForEach-Object { [Desk]::Close($_.Id) }; [Desk]::Close(0)
  $null = Wait 6 { (Mine).Count + (Theirs).Count -eq 0 }; Start-Sleep -Milliseconds 700
}
function Go($what, [scriptblock]$do, $times = 1) {
  $r = foreach ($i in 1..$times) {
    $t = [Diagnostics.Stopwatch]::StartNew(); & $do | Out-Null
    $null = Wait 9 { (Mine).Count + (Theirs).Count -gt 0 }; $ms = $t.ElapsedMilliseconds
    if ($times -eq 1) { Start-Sleep 3 }
    "$ms ms [skewfiles: $((Mine) -join '|')] [explorer: $((Theirs) -join '|')]"
    Away
  }
  Say "$what"; $r | ForEach-Object { Say "    $_" }
}
foreach ($i in 1..3) { Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 3 }
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 10 }
$dir = Join-Path ([IO.Path]::GetTempPath()) "probe"
New-Item -ItemType Directory -Force "$dir\work\Inside" | Out-Null
"one" | Set-Content "$dir\work\one.txt"; "two" | Set-Content "$dir\work\two.txt"
Compress-Archive "$dir\work\one.txt", "$dir\work\two.txt" "$dir\work\got.zip" -Force
tar -cf "$dir\work\got.tar" -C "$dir\work" one.txt two.txt
tar -a -cf "$dir\work\got.7z" -C "$dir\work" one.txt two.txt
foreach ($e in ".zip", ".7z", ".tar", ".rar", ".gz") {
  $id = (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\$e" -ErrorAction SilentlyContinue)."(default)"
  $shell = Get-Item "Registry::HKEY_CLASSES_ROOT\$id\shell" -ErrorAction SilentlyContinue
  Say "$e is '$id', default verb '$(if ($shell) { $shell.GetValue('') })', verbs $(if ($shell) { $shell.GetSubKeyNames() -join ',' }), open: $((Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\$id\shell\open\command" -ErrorAction SilentlyContinue | Out-String).Trim() -replace '\s+', ' ')"
}
Go "Explorer, folder" { Start-Process "$dir\work" } 5
Go "Explorer, zip" { Start-Process "$dir\work\got.zip" } 3
$env:SKEW_HOME = "$dir\home"
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
Set-Content "$env:SKEW_HOME\folders.on" ""
$main = Start-Process $skew -PassThru
$classes = "HKCU:\Software\Classes"
$null = Wait 25 { (Get-Item "$classes\Directory\shell" -ErrorAction SilentlyContinue)?.GetValue("") -eq "skewfiles" }
Start-Sleep 8
Go "Skew, folder, nothing running" { Start-Process "$dir\work" } 6
Go "skewfiles alone, nothing running" { Start-Process $Exe "$dir\work" } 4
$r = foreach ($i in 1..6) { (Measure-Command { Start-Process $skew "--version" -Wait }).TotalMilliseconds -as [int] }; Say "skew.exe --version start to end: $($r -join ', ') ms"
$r = foreach ($i in 1..6) { (Measure-Command { Start-Process $Exe "--version" -Wait }).TotalMilliseconds -as [int] }; Say "skewfiles.exe --version start to end: $($r -join ', ') ms"
function Ready { if (-not (Ours)) { Start-Process $Exe "--background"; Start-Sleep 3 } }
foreach ($i in 1..6) { Ready; Go "Skew, folder, skewfiles waiting" { Start-Process "$dir\work" } }
foreach ($i in 1..4) { Ready; Go "skewfiles alone, one waiting" { Start-Process $Exe "$dir\work" } }
Ready; Start-Sleep 5; Ours | ForEach-Object { Say "waiting: $([int]($_.PrivateMemorySize64/1MB)) MB private, $([int]($_.WorkingSet64/1MB)) MB in memory" }
& $Exe --quit
Go "Show in folder" { [Desk]::Reveal("$dir\work\two.txt") } 2
Go "explorer /select" { Start-Process explorer.exe "/select,`"$dir\work\two.txt`"" } 2
Go "zip" { Start-Process "$dir\work\got.zip" } 2
Say "--- with keys for archives"
foreach ($c in "CompressedFolder", "ArchiveFolder") {
  New-Item "$classes\$c\shell\skewfiles\command" -Force -Value "`"$skew`" --files `"%1`"" | Out-Null
  Set-Item "$classes\$c\shell" "skewfiles"
}
Add-Type 'using System; using System.Runtime.InteropServices; public static class N { [DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b); }'
[N]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 2
foreach ($e in "zip", "tar", "7z") { Go "$e" { Start-Process "$dir\work\got.$e" } 2 }
Say "--- with keys for Folder"
foreach ($v in "open", "explore") {
  New-Item "$classes\Folder\shell\$v\command" -Force -Value "`"$skew`" --files `"%1`"" | Out-Null
  New-ItemProperty "$classes\Folder\shell\$v\command" DelegateExecute -Value "" -Force | Out-Null
}
[N]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 2
Go "Show in folder" { [Desk]::Reveal("$dir\work\two.txt") } 3
Go "explorer /select" { Start-Process explorer.exe "/select,`"$dir\work\two.txt`"" } 2
Go "explorer folder" { Start-Process explorer.exe "`"$dir\work`"" } 2
Go "folder" { Start-Process "$dir\work" } 2
Go "Control Panel" { Start-Process control.exe } 2
Go "shell:Fonts" { Start-Process "shell:Fonts" } 2
Go "This PC" { Start-Process "shell:MyComputerFolder" } 2
Stop-Process $main -Force
