# Tries the file explorer (explorer/) on a real desktop: that it opens, shows what is there and closes, and what it costs.
#   pwsh scripts/explorer-test.ps1 -Bin explorer\target\fast -Out shots
param([Parameter(Mandatory)][string]$Bin, [string]$Out = "explorer-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path (Join-Path $Bin "skewfiles.exe")).Path
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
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
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string p);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr folder, uint n, IntPtr[] items, uint flags);
  // As browsers do it for "Show in folder".
  public static int Reveal(string file) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(file), 0, null, 0); }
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
function Wait($seconds, [scriptblock]$for) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $for) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 10 }
  $null
}
function Ours { @(Get-Process $name -ErrorAction SilentlyContinue) }
function OurTitles { @(Ours | ForEach-Object { [Desk]::Titles($_.Id) }) }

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

$dir = Join-Path ([IO.Path]::GetTempPath()) "skew explorer test"
$env:SKEWFILES_CONFIG_DIR = Join-Path ([IO.Path]::GetTempPath()) "skew-explorer-test-data"
New-Item -ItemType Directory -Force $env:SKEWFILES_CONFIG_DIR, "$dir\many", "$dir\work\Inside" | Out-Null
foreach ($i in 1..3000) { [IO.File]::WriteAllText("$dir\many\Note $i.txt", "x" * ($i % 500)) }
[IO.File]::WriteAllText("$dir\work\one.txt", "first"); [IO.File]::WriteAllText("$dir\work\two.txt", "second")

Say "What it costs"
Say ("      {0} is {1:n1} MB" -f $name, ((Get-Item $Exe).Length / 1MB))
$times = foreach ($i in 1..4) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process $Exe "`"$dir\many`"" -PassThru
  $null = Wait 30 { (OurTitles).Count -gt 0 }
  $t.ElapsedMilliseconds
  if ($i -lt 4) { Start-Sleep 2; Ours | ForEach-Object { [Desk]::Close($_.Id) }; $null = Wait 10 { (Ours).Count -eq 0 } }
}
Say "      window after $($times -join ', ') ms"
Check "a window opens" ((OurTitles).Count -gt 0)
Start-Sleep 5; Calm; Ours | ForEach-Object { [Desk]::Front($_.Id) }; Start-Sleep 2
Shot "1-first"
Start-Sleep 15
foreach ($o in Ours) {
  $a = $o.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $o.Refresh()
  Say ("      process {0}: {1} MB of its own, idle {2:n2} %, {3} threads" -f $o.Id, [int]($o.PrivateMemorySize64 / 1MB), (($o.TotalProcessorTime.TotalMilliseconds - $a) / 100), $o.Threads.Count)
}
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
Start-Process $Exe "`"$dir\work`""; Start-Sleep 4
Shot "2-second-folder"
Say "      titles: $((OurTitles) -join ' | ')"
Ours | ForEach-Object { [Desk]::Close($_.Id) }
$gone = Wait 15 { (OurTitles).Count -eq 0 }
Check "the window closes" ($null -ne $gone)
Start-Sleep 3
Say "      processes left: $((Ours).Count)"
Say "      what it wrote: $((Get-ChildItem $env:SKEWFILES_CONFIG_DIR -Recurse -File | ForEach-Object { $_.Name }) -join ', ')"

Start-Process $Exe "`"$dir\work`""; $null = Wait 15 { (OurTitles).Count -gt 0 }
$q = Start-Process $Exe "--quit" -PassThru -Wait
Say "      --quit answered $($q.ExitCode), processes left: $((Ours).Count)"
Check "--quit ends it, and says so" ($q.ExitCode -eq 0 -and (Ours).Count -eq 0)

# Sending files listens on the network only once it is switched on; folders take the chosen colour; Settings opens.
function Ports { @(Ours | ForEach-Object { Get-NetUDPEndpoint -OwningProcess $_.Id -ErrorAction SilentlyContinue; Get-NetTCPConnection -OwningProcess $_.Id -State Listen -ErrorAction SilentlyContinue }) }
# (Classic has Windows' yellow folders)
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-explorer-test-home"
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
function Theme($t) { Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndesign = `"$t`"" }
Theme "classic"
Start-Process $Exe "`"$dir`""; $null = Wait 15 { (OurTitles).Count -gt 0 }; Start-Sleep 6
Check "nothing listens on the network by itself" ((Ports).Count -eq 0); Shot "8-folders"
& $Exe --quit | Out-Null; $null = Wait 10 { (Ours).Count -eq 0 }
$toml = "$env:SKEWFILES_CONFIG_DIR\settings.toml"
# (Windows' question about the network would stand over everything that follows)
New-NetFirewallRule -DisplayName "skew test" -Program $Exe -Action Allow | Out-Null
$had = if (Test-Path $toml) { @(Get-Content $toml | Where-Object { $_ -notmatch "^(ferry_enabled|folder_color|corners) =" }) } else { @() }
[IO.File]::WriteAllLines($toml, [string[]](@("ferry_enabled = true", "folder_color = 5017078", 'corners = "small"') + $had))
Start-Process $Exe "`"$dir`""; $null = Wait 15 { (OurTitles).Count -gt 0 }
Check "sending files listens once it is on" ($null -ne (Wait 15 { (Ports).Count -gt 0 })); Start-Sleep 4; Shot "8-folders-blue"
Say "      ports: $((Ports | ForEach-Object { $_.LocalPort }) -join ', '); $([int]((Ours | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)) MB of its own"
function Yellow($file) {
  $b = [Drawing.Bitmap]::FromFile("$Out\$file.png"); $n = 0
  for ($y = 0; $y -lt $b.Height - 60; $y += 2) { for ($x = 0; $x -lt $b.Width; $x += 2) { $c = $b.GetPixel($x, $y); if ($c.R -gt 200 -and $c.G -gt 140 -and $c.G -lt 230 -and $c.B -lt 130) { $n++ } } }
  $b.Dispose(); $n
}
$was, $now = (Yellow "8-folders"), (Yellow "8-folders-blue"); Say "      yellow: $was, then $now"
Check "folders take the chosen colour" ($was -gt 10 -and $now -lt $was / 3)
& $Exe --quit | Out-Null; $null = Wait 10 { (Ours).Count -eq 0 }
[IO.File]::WriteAllLines($toml, [string[]]$had)

Say "Skew's themes, changed while a window is open"
Theme "classic"; Start-Process $Exe "`"$dir`""; $null = Wait 15 { (OurTitles).Count -gt 0 }; Start-Sleep 5; Shot "t-classic"
# How much of the picture has this colour, in per cent, give or take 3 steps.
function Ground($file, $r, $g, $b) {
  $p = [Drawing.Bitmap]::FromFile("$Out\$file.png"); $n = 0; $all = 0
  for ($y = 0; $y -lt $p.Height; $y += 4) { for ($x = 0; $x -lt $p.Width; $x += 4) { $c = $p.GetPixel($x, $y); $all++; if ([Math]::Abs($c.R - $r) -le 3 -and [Math]::Abs($c.G - $g) -le 3 -and [Math]::Abs($c.B - $b) -le 3) { $n++ } } }
  $p.Dispose(); [int](100 * $n / $all)
}
foreach ($t in "graphite", "clear", "daylight", "cove") { Theme $t; Start-Sleep 4; Shot "t-$t" }
$dark, $light = (Ground "t-graphite" 12 12 13), (Ground "t-daylight" 255 255 255)
Say "      ground: Graphite $dark %, Daylight $light %, before $(Ground "t-classic" 12 12 13) and $(Ground "t-classic" 255 255 255) %"
Check "an open window takes Skew's theme" ($dark -gt 15 -and $light -gt 15)
Say "      $([int]((Ours | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)) MB of its own after five themes"
& $Exe --quit | Out-Null; $null = Wait 10 { (Ours).Count -eq 0 }; Remove-Item "$env:SKEW_HOME\profiles\main\config.toml"
[IO.File]::WriteAllLines($toml, [string[]](@("ferry_enabled = true") + $had))
foreach ($page in "appearance/theme", "files/view", "addons/ferry") {
  Start-Process $Exe "--settings=$page"; Start-Sleep 4; Shot "9-$($page -replace '\W', '-')"
  Check "Settings opens at $page" ((OurTitles) -match "Settings")
}
& $Exe --quit | Out-Null; $null = Wait 10 { (Ours).Count -eq 0 }
Remove-Item $toml -Force -ErrorAction SilentlyContinue; Remove-NetFirewallRule -DisplayName "skew test"

$v = & $Exe --version | Out-String
Check "--version answers: $($v.Trim())" ($v -match "^Skew Files \d+\.\d+\.\d+\s*$")
$info = (Get-Item $Exe).VersionInfo
Check "Windows shows it as $($info.FileDescription), $($info.CompanyName), $($info.FileVersion)" ($info.FileDescription -eq "Skew Files" -and "$($info.CompanyName) $($info.ProductName) $($info.LegalCopyright)" -notmatch "Rusty|Gelen")

$skew = Join-Path (Split-Path $Exe) "skew.exe"
if (Test-Path $skew) {
  Say "Skew opens folders with it, and only while Skew runs"
  $env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-explorer-test-home"
  New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
  Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
  $classes = "HKCU:\Software\Classes"
  function Verbs($is, $seconds) { $null -ne (Wait $seconds { ((Get-Item "$classes\Directory\shell" -ErrorAction SilentlyContinue)?.GetValue("") -eq "skewfiles") -eq $is }) }
  function Opens($folder) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    Start-Process $folder
    $null = Wait 12 { (OurTitles).Count -gt 0 }
    if ((OurTitles).Count -gt 0) { Say "      $folder after $($t.ElapsedMilliseconds) ms: $((OurTitles) -join ' | ')"; $true } else { $false }
  }
  function Away {
    Ours | ForEach-Object { [Desk]::Close($_.Id) }; $null = Wait 10 { (OurTitles).Count -eq 0 }
    (New-Object -ComObject Shell.Application).Windows() | Where-Object { $_ } | ForEach-Object { try { $_.Quit() } catch {  } }
  }
  $main = Start-Process $skew -PassThru
  Check "Skew runs and folders are its own" (Verbs $true 25)
  Check "a folder opens in the new explorer" (Opens "$dir\work"); Start-Sleep 2; Shot "3-opened-by-skew"; Away
  Check "a whole drive too" (Opens "C:\"); Away

  Say "One waits without a window, so that a folder is there at once"
  Check "it waits" ($null -ne (Wait 20 { (Ours).Count -eq 1 -and (OurTitles).Count -eq 0 })); Start-Sleep 5
  $wait = (Ours)[0].Id
  foreach ($i in 1..5) { $null = Opens "$dir\work"; Away; Start-Sleep 1 }
  # (what handed a folder over stays 4 s, in case the program that asked names a file to select)
  $null = Wait 8 { (Ours).Count -le 1 }; $o = @(Ours)
  Check "the same one still waits, and nothing else ($(($o.Id) -join ', '), it was $wait)" ($o.Count -eq 1 -and $o[0].Id -eq $wait)
  $a = $o[0].TotalProcessorTime.TotalMilliseconds; Start-Sleep 25; $o[0].Refresh(); $idle = ($o[0].TotalProcessorTime.TotalMilliseconds - $a) / 250
  Say ("      waiting: {0} MB of its own, {1} MB in memory, idle {2:n2} %" -f [int]($o[0].PrivateMemorySize64 / 1MB), [int]($o[0].WorkingSet64 / 1MB), $idle)
  Check "it does next to nothing meanwhile" ($idle -lt 0.5)
  $null = Opens "$dir\work"; Away

  Say "What other programs open"
  Compress-Archive "$dir\work\one.txt", "$dir\work\two.txt" "$dir\work\got.zip" -Force
  tar -cf "$dir\work\got.tar" -C "$dir\work" one.txt two.txt
  foreach ($f in "got.zip", "got.tar") {
    Check "$f, as from the list of downloads" ((Opens "$dir\work\$f") -and (OurTitles) -match "got"); Start-Sleep 2; Shot "4-$f"
    Check "      and nothing in File Explorer" ([Desk]::Titles(0).Count -eq 0); Away
  }
  # The file that is selected is the one that a copy takes.
  function Selected($what, [scriptblock]$do) {
    Set-Clipboard "nothing"
    $t = [Diagnostics.Stopwatch]::StartNew(); & $do | Out-Null; $asked = $t.ElapsedMilliseconds
    $null = Wait 12 { (OurTitles).Count -gt 0 }
    Say "      ${what}: the other program goes on after $asked ms, a window after $($t.ElapsedMilliseconds) ms: $((OurTitles) -join ' | ')"
    Start-Sleep 3; Calm; Say "      in front: $([Desk]::InFront())"; Shot "5-$($what -replace '\W+', '-')"
    Check "$what opens in Skew Files only" ((OurTitles).Count -gt 0 -and [Desk]::Titles(0).Count -eq 0)
    Check "      and does not keep the other program waiting" ($asked -lt 5000)
    Ours | ForEach-Object { [Desk]::Front($_.Id) }; Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait("^c"); Start-Sleep 1
    $got = @([Windows.Forms.Clipboard]::GetFileDropList())
    Check "      with the file selected ($($got -join ', '))" ($got.Count -eq 1 -and $got[0] -like "*\two.txt"); Away
  }
  Selected "Show in folder" { [Desk]::Reveal("$dir\work\two.txt") }
  Selected "Show in folder again" { [Desk]::Reveal("$dir\work\two.txt") }
  # (the first window that File Explorer makes on a new machine can lose the file by itself, also without Skew: seen on windows-2025)
  Start-Process explorer.exe "/select,`"$dir\work\two.txt`""; $null = Wait 12 { (OurTitles).Count -gt 0 }; Start-Sleep 2; Away
  Selected "explorer /select" { Start-Process explorer.exe "/select,`"$dir\work\two.txt`"" }
  # Places without a path, asked for by name or through their icons.
  function Taken($what, $title, [scriptblock]$do) {
    $t = [Diagnostics.Stopwatch]::StartNew(); & $do | Out-Null
    $null = Wait 12 { (OurTitles).Count -gt 0 }; Say "      $what after $($t.ElapsedMilliseconds) ms: $((OurTitles) -join ' | ')"
    Start-Sleep 2; Shot "7-$($what -replace '\W+', '-')"
    Check "$what opens in Skew Files only" (((OurTitles) -join "|") -match $title -and [Desk]::Titles(0).Count -eq 0); Away
  }
  # (This PC is Home, which shows the drives)
  $app = New-Object -ComObject Shell.Application
  Taken "explorer.exe with a folder" "work" { Start-Process explorer.exe "`"$dir\work`"" }
  Taken "explorer.exe alone" "." { Start-Process explorer.exe }
  Taken "File Explorer in Start" "." { Start-Process "shell:AppsFolder\Microsoft.Windows.Explorer" }
  Taken "explorer.exe with This PC" "^Home - " { Start-Process explorer.exe "shell:MyComputerFolder" }
  Taken "the icon This PC" "^Home - " { $app.NameSpace(17).Self.InvokeVerb() }
  Taken "the icon Recycle Bin" "Recycle Bin" { $app.NameSpace(10).Self.InvokeVerb() }
  Taken "explorer.exe with the Recycle Bin" "Recycle Bin" { Start-Process explorer.exe "shell:RecycleBinFolder" }
  Taken "Downloads by name" "Downloads" { Start-Process "shell:Downloads" }
  Taken "Win+E" "." { [Desk]::WinE() }
  Start-Process control.exe; $null = Wait 12 { [Desk]::Titles(0).Count -gt 0 }; Start-Sleep 3; Shot "6-control-panel"
  Check "the Control Panel stays Explorer's" ([Desk]::Titles(0).Count -eq 1 -and (OurTitles).Count -eq 0); Away
  Say "      explorers: $((Ours).Count)"

  Rename-Item $Exe "away.exe"
  Start-Process "$dir\work"
  Check "without the explorer's file, the folder opens in File Explorer" ($null -ne (Wait 12 { @((New-Object -ComObject Shell.Application).Windows() | Where-Object { $_ -and $_.LocationURL -like "*/work" }).Count -gt 0 }))
  Away
  Start-Process "$dir\work\got.zip"
  Check "      and so does a ZIP" ($null -ne (Wait 12 { [Desk]::Titles(0).Count -eq 1 })); Start-Sleep 3
  Check "      once" ([Desk]::Titles(0).Count -eq 1); Away
  Rename-Item (Join-Path (Split-Path $Exe) "away.exe") "$name.exe"
  & $skew --quit | Out-Null
  Check "Skew ends, and folders are Explorer's again" ((Verbs $false 15) -and -not (Opens "$dir\work")); Away
  Check "      a ZIP too" (-not (Opens "$dir\work\got.zip")); Away
  Check "      no key of ours is left" (-not ("Directory", "Drive", "CompressedFolder", "ArchiveFolder", "CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "CLSID\{645FF040-5081-101B-9F08-00AA002F954E}" | Where-Object { Test-Path "$classes\$_\shell\skewfiles" }))
  Check "      and none waits any longer" ((Ours).Count -eq 0)
  if (-not $main.HasExited) { Stop-Process $main -Force }
}
if ($failed) { throw "failed: $($failed -join ', ')" }
