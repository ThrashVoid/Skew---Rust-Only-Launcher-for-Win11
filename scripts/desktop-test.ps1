# Runs Skew on a real desktop and checks the promises that matter most:
# the Windows taskbar always comes back, and uninstalling leaves nothing behind.
# It hides the taskbar of whoever runs it, so it is meant for a build machine.
#   pwsh scripts/desktop-test.ps1 -Exe target\release\skew.exe -Out shots
# -Part runs only that part: basics, blocks, shortcuts, lyrics, kill, laptop or install.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "desktop-test", [string]$Part = "")
# What Skew may take. Lower a number when Skew got better, and raise one only for a reason that is worth its price.
# These machines paint everything on the processor, so a normal computer is faster than this.
$limits = [ordered]@{
  "start"        = 1500  # ms until the dock is there
  "drawn.most"   = 50    # ms from the request to a painted panel, 95 of 100 times
  "shown.most"   = 80    # ms until Windows has it as well
  "shown.hover"  = 100   # ms from the pointer at the edge to the hidden dock on its way, 30 of them on purpose
  "shown.hover.rested" = 130 # the same after a long rest, with nothing kept ready
  "blocked"      = 150   # ms, the longest time a click would have to wait
  "idle"         = 0.3   # % of one core with nothing going on
  "memory.start" = 30    # MB that belong to Skew alone
  "memory"       = 45    # MB after every panel was opened many times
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
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  // The taskbars of one process: "seen" or "hidden" for each.
  public static string[] Bars(uint of) {
    var v = new List<string>();
    EnumWindows((h, l) => {
      var s = new StringBuilder(64); GetClassName(h, s, 64); uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == of && (s.ToString() == "Shell_TrayWnd" || s.ToString() == "Shell_SecondaryTrayWnd")) v.Add(IsWindowVisible(h) ? "seen" : "hidden");
      return true;
    }, IntPtr.Zero);
    return v.ToArray();
  }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Front() {
    var h = GetForegroundWindow(); var c = new StringBuilder(128); var t = new StringBuilder(128);
    GetClassName(h, c, 128); GetWindowText(h, t, 128);
    return c + " \"" + t + "\"";
  }
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  // Down in this order, and up the other way round.
  public static void Press(params byte[] keys) {
    foreach (var k in keys) { keybd_event(k, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(30); }
    Array.Reverse(keys);
    foreach (var k in keys) { keybd_event(k, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(30); }
  }
  public static string[] All(uint of) {
    var v = new List<string>();
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid); if (pid != of || !IsWindowVisible(h)) return true;
      var c = new StringBuilder(128); GetClassName(h, c, 128); var t = new StringBuilder(128); GetWindowText(h, t, 128); v.Add(h + " " + c + " '" + t + "'"); return true;
    }, IntPtr.Zero);
    return v.ToArray();
  }
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // The explorer's tip under the pointer is a window too, without a name, and Windows took that one for the main window.
  public static void Close(uint of) {
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid); var t = new StringBuilder(128); GetWindowText(h, t, 128);
      if (pid == of && IsWindowVisible(h) && t.Length > 0) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero);
      return true;
    }, IntPtr.Zero);
  }
  public static int Windows(uint of) {
    int n = 0;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid == of && IsWindowVisible(h)) n++; return true; }, IntPtr.Zero);
    return n;
  }
}
"@

$failed = @()
$report = [ordered]@{}
$clock = [Diagnostics.Stopwatch]::StartNew()
function Say($t) {
  $t = "{0,4:n0} s  {1}" -f $clock.Elapsed.TotalSeconds, $t
  Write-Host $t
  Add-Content "$Out\report.txt" $t
}
function Check($name, $ok) {
  Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name)
  if (-not $ok) { $script:failed += $name }
}
function Bars { @(Get-Process explorer -ErrorAction SilentlyContinue | ForEach-Object { [Desk]::Bars($_.Id) }) }
function Taskbar { $b = Bars; if ($b.Count -eq 0) { "none" } elseif ($b -contains "seen") { "seen" } else { "hidden" } }
# Milliseconds until the taskbar is in this state, or $null.
function Until($state, $seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) {
    if ((Taskbar) -eq $state) { return [int]$t.ElapsedMilliseconds }
    Start-Sleep -Milliseconds 20
  }
  $null
}
function Shot($name) {
  try {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen
    $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
  } catch { Say "no picture of ${name}: $_" }
}
# How much of the strip where our bar stands, over the taskbar, looks different in two pictures. From 0 to 1.
function Changed($a, $b) {
  if (-not ((Test-Path "$Out\$a.png") -and (Test-Path "$Out\$b.png"))) { return 0 }
  $p = New-Object Drawing.Bitmap "$Out\$a.png"; $q = New-Object Drawing.Bitmap "$Out\$b.png"
  $n = 0; $all = 0
  for ($y = $p.Height - 48; $y -lt $p.Height - 12; $y += 4) {
    for ($x = 0; $x -lt $p.Width; $x += 4) {
      $c = $p.GetPixel($x, $y); $d = $q.GetPixel($x, $y); $all++
      if ([Math]::Abs($c.R - $d.R) + [Math]::Abs($c.G - $d.G) + [Math]::Abs($c.B - $d.B) -gt 24) { $n++ }
    }
  }
  $p.Dispose(); $q.Dispose()
  $n / $all
}
function Copies { @(Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'") }
function Main { Copies | Where-Object { $_.CommandLine -notmatch "--(guard|watch|tasks|files|apps|video|view|debloat|desktop|wallpaper|ground)" } | Select-Object -First 1 }
function Guard { Copies | Where-Object { $_.CommandLine -match "--watch" } | Select-Object -First 1 }
# Whether it ends within five seconds of being closed. If not, say what its threads do, and end it.
# The file explorer is a program of its own, which Skew starts. The process of its first window.
function Explorer($folder) {
  if ($folder) { Start-Process $Exe "--files", $folder } else { Start-Process $Exe "--files" }
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt 20) { $p = Get-Process skewfiles -ErrorAction SilentlyContinue | Where-Object { [Desk]::Windows($_.Id) } | Select-Object -First 1; if ($p) { return $p }; Start-Sleep -Milliseconds 20 }
}
function Closed($what, $p) {
  Check $what ($p.WaitForExit(5000))
  if ($p.HasExited) { return }
  $p.Refresh(); Shot "stays-$($p.Id)"
  Say "      its windows: $([Desk]::All($p.Id) -join ' | '); asked: $($p.MainWindowHandle)"
  Say "      it answers: $($p.Responding), windows: $([Desk]::Windows($p.Id)), threads: $(($p.Threads | ForEach-Object { "$($_.ThreadState)/$(if ($_.ThreadState -eq 'Wait') { $_.WaitReason })" } | Group-Object | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ', ')"
  $p.Kill()
  Say "      killed: $($p.WaitForExit(5000))"
}
# Run it with these options and wait for it to end, but never for ever.
function Run($options, $file = $Exe) {
  $p = Start-Process $file $options -PassThru
  if (-not $p.WaitForExit(20000)) {
    $script:stuck++
    Shot "stuck-$stuck"
    Check "$options ends within 20 s" $false
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  }
}
$stuck = 0
function Clean {
  Run "--quit"
  Get-Process skew -ErrorAction SilentlyContinue | Stop-Process -Force
  Run "--restore"
  if ($null -eq (Until "seen" 10)) { Say "the taskbar did not come back while cleaning up" }
}

$os = Get-CimInstance Win32_OperatingSystem
Say "$($os.Caption) $($os.Version) $env:PROCESSOR_ARCHITECTURE, screen $([Windows.Forms.SystemInformation]::VirtualScreen.Size), session $((Get-Process -Id $PID).SessionId)"
if ((Taskbar) -eq "none") {
  Start-Process explorer.exe
  Start-Sleep 10
}
# A new machine may still ask its first questions, on a page that covers everything. Without it gone nothing can be seen or measured.
function Pages { @(Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost*, wsl -ErrorAction SilentlyContinue) }
# Explorer may build its taskbar anew once that page is gone, so it has to stay for a while.
function Lasting($seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $since = 0
  while ($t.Elapsed.TotalSeconds -lt $seconds) {
    if ((Taskbar) -ne "seen") { $since = $t.Elapsed.TotalSeconds }
    if ($t.Elapsed.TotalSeconds - $since -gt 6) { return $true }
    Start-Sleep -Milliseconds 200
  }
  $false
}
# A new Explorer brings the page back once, so this takes more than one round.
foreach ($round in 1..5) {
  Pages | ForEach-Object {
    Say "closing $($_.ProcessName)"
    Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
  }
  $there = Lasting 15
  if ($there -and -not (Get-Process WWAHost -ErrorAction SilentlyContinue)) { break }
  if (-not $there) {
    Say "no taskbar yet ($(Taskbar)), starting Explorer again"
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep 3
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
    Lasting 30 | Out-Null
  }
}
Say "in front: $([Desk]::Front())"
# A new Explorer may open the Start of Windows by itself, and Skew steps aside for that.
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
Say "taskbar before: $(Taskbar)"
Shot "0-before"
if ((Taskbar) -ne "seen") { Say "There is no Windows taskbar here, so nothing can be tested."; exit 3 }

# A data folder of its own, with the welcome already seen.
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-desktop-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
# Folders open in Skew from the first start on. Here that waits for the part that tries it.
Set-Content "$env:SKEW_HOME\folders.once" ""
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"

function Measured {
  Say "How fast it is and what it costs"
  $p = Start-Process $Exe "--measure", "`"$Out\numbers.txt`"" -PassThru
  # Up to 100 s more when Windows changes its apps during the rest, which then begins anew.
  Check "the measuring ends" ($p.WaitForExit(220000))
  $n = @{}
  if (Test-Path "$Out\numbers.txt") {
    Get-Content "$Out\numbers.txt" | ForEach-Object { Say "      $_"; if ($_ -notmatch "^#") { $k, $v = $_ -split " "; $n[$k] = [double]$v } }
  }
  # Windows 11 is only there on ARM, where every instruction of Skew is translated first.
  $slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }
  foreach ($k in $limits.Keys) {
    $most = $limits[$k] * $slow
    Check "$k is $($n[$k]), at most $most" ($n.ContainsKey($k) -and $n[$k] -le $most)
  }
  Clean
  # Once more for the pictures: taking them would have spoiled the times.
  Start-Process $Exe "--measure", "`"$Out\again.txt`""
  Start-Sleep 5
  foreach ($i in 1..5) { Start-Sleep -Milliseconds 420; Shot "6-panel-$i" }
  Clean
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$ui = [Windows.Automation.AutomationElement]
# Something Skew shows, found by its name as a screen reader does it.
function Named($name, $seconds = 5) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  $id = [int](Main).ProcessId
  $ours = New-Object Windows.Automation.PropertyCondition ($ui::ProcessIdProperty), $id
  $so = New-Object Windows.Automation.PropertyCondition ($ui::NameProperty), $name
  do {
    foreach ($w in $ui::RootElement.FindAll("Children", $ours)) {
      try { $e = $w.FindFirst("Descendants", $so); if ($e) { return $e } } catch { }
    }
    Start-Sleep -Milliseconds 100
  } while ($t.Elapsed.TotalSeconds -lt $seconds)
  $null
}
function Click($name) {
  $e = Named $name
  if ($e) { $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() } else { Say "      nothing here is called $name" }
  Start-Sleep -Milliseconds 600
}
$win = 0x5B; $esc = 0x1B

if ($Part -in "", "shortcuts") {
Say "Shortcuts that can be changed"
$settings = "$env:SKEW_HOME\profiles\main\config.toml"
Add-Content $settings "[shortcuts]`ntodo = `"win+t`"`nsettings = `"win+comma`""
Start-Process $Exe -RedirectStandardError "$Out\said.txt"
Check "it comes up" ($null -ne (Until "hidden" 30))
Start-Sleep 4
[Desk]::Press($win, 0x54); Start-Sleep 1
Check "Win+T opens the to-do list" ($null -ne (Named "Add a to-do"))
Shot "s-todo"
[Desk]::Press($esc); Start-Sleep 1
[Desk]::Press($win, 0xBC); Start-Sleep 1
Check "Win+comma opens Settings" ($null -ne (Named "Appearance"))
Click "Shortcuts"
Shot "s-page"
Click "Win + S, Search"
Check "it waits for the new keys" ($null -ne (Named "Press the new keys, Search"))
Shot "s-waits"
Start-Sleep 11
Check "it does not wait for ever" ($null -ne (Named "Win + S, Search"))
Click "Win + S, Search"
[Desk]::Press($win, 0x4A); Start-Sleep 1
Check "Win+J is taken" ($null -ne (Named "Win + J, Search"))
Shot "s-taken"
Start-Sleep 2
Check "it is kept in the settings" ((Get-Content $settings -Raw) -match 'search = "win\+j"')
[Desk]::Press($esc); Start-Sleep 1
Check "Settings close" ($null -eq (Named "Appearance" 1))
[Desk]::Press($win, 0x4A); Start-Sleep 1
Check "Win+J opens the search" ($null -ne (Named "Search apps, files and the web"))
Shot "s-search"
[Desk]::Press($esc); Start-Sleep 1
Get-Content "$Out\said.txt" -ErrorAction SilentlyContinue | ForEach-Object { Say "      Skew said: $_" }
Clean
}

if ($Part -in "", "lyrics") {
Say "The words of a song"
# What SkewPlay leaves for others. Nothing is asked online here.
$theirs = Join-Path $env:LOCALAPPDATA "NIGTUBE-Rust"
$fresh = -not (Test-Path $theirs)
if ($fresh) {
  New-Item -ItemType Directory $theirs | Out-Null
  $lines = 0..44 | ForEach-Object { @{ time = $_ * 2; text = "Line number $_" } }
  @{ lines = @($lines) } | ConvertTo-Json -Depth 4 | Set-Content "$theirs\song.json"
  @{ version = 1; title = "Skew test song"; lyricsOffset = 0; lyrics = "$theirs\song.json" } | ConvertTo-Json | Set-Content "$theirs\now.json"
  # Tells Windows about a song, as every player does.
  $player = Start-Process (Join-Path (Split-Path $Exe) "player.exe") "`"Skew test song`"", "Nobody", "90" -PassThru -WindowStyle Hidden -RedirectStandardOutput "$env:TEMP\skew-player.txt" -RedirectStandardError "$env:TEMP\skew-player-error.txt"
  Start-Sleep 3
  Check "a player plays" (-not $player.HasExited)
  Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndesign = `"classic`"`n[shortcuts]`nhome = `"win+c`""
  Start-Process $Exe
  Check "it comes up" ($null -ne (Until "hidden" 30))
  Start-Sleep 4
  [Desk]::Press($win, 0x43); Start-Sleep 1
  Check "the home panel shows a line" ($null -ne (Named "Lyrics"))
  Shot "l-home"
  Click "Lyrics"
  Check "the panel has the last line that fits" ($null -ne (Named "Line number 20" 40))
  Shot "l-panel"
  Click "Line number 20"
  Shot "l-there"
  Check "a click goes there" ($null -ne (Named "Line number 21") -and $null -eq (Named "Line number 2" 1))
  [Desk]::Press($esc)
  Clean
  Get-Content "$env:TEMP\skew-player.txt", "$env:TEMP\skew-player-error.txt" | ForEach-Object { Say "      the player: $_" }
  Stop-Process -Id $player.Id -Force -ErrorAction SilentlyContinue
  Remove-Item $theirs -Recurse -Force
} else { Say "      SkewPlay is on this computer, and its files are left alone" }
Remove-Item "$env:TEMP\skew-player.txt", "$env:TEMP\skew-player-error.txt" -Force -ErrorAction SilentlyContinue
}

if ($Part -in "", "blocks") {
$settings = "$env:SKEW_HOME\profiles\main\config.toml"
$before = Get-Content $settings -Raw
Set-Content $settings "$before`n[look]`ndesign = `"classic`"`nskin = `"pixel`""
Say "The blocky look"
# First of all, while Windows has nothing of it in memory yet: as after turning the computer on. It has to keep to the
# same limits as glass.
Measured
Start-Process $Exe
Check "it comes up" ($null -ne (Until "hidden" 20))
Start-Sleep 5
Shot "a-dock"
foreach ($w in "tasks", "files", "debloat") {
  $t = [Diagnostics.Stopwatch]::StartNew()
  $p = if ($w -eq "files") { Explorer } else { Start-Process $Exe "--$w" -PassThru }
  while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
  Check "$w opens" ([Desk]::Windows($p.Id) -gt 0)
  Start-Sleep 3
  Shot "a-$w"
  [Desk]::Close($p.Id)
  Closed "$w closes" $p
}
Clean
Set-Content $settings $before
}

if ($Part -in "", "basics") {
Say "--try changes nothing"
Start-Process $Exe --try
Start-Sleep 6
Shot "1-try"
Check "it runs" ($null -ne (Main))
Check "the taskbar stays" ((Taskbar) -eq "seen")
$share = Changed "0-before" "1-try"
Check ("the bar can be seen ({0:p0} of its strip changed)" -f $share) ($share -gt 0.05)
Clean

Say "Replacing the taskbar"
Start-Process $Exe
$ms = Until "hidden" 20
Check "the taskbar is hidden" ($null -ne $ms)
Say "      after $ms ms"
Start-Sleep 5
Shot "2-running"
$m = Main
Check "it runs" ($null -ne $m)
Check "the guard runs" ($null -ne (Guard))
if ($m) {
  $p = Get-Process -Id $m.ProcessId
  Say "      private memory $([int]($p.PrivateMemorySize64 / 1MB)) MB, windows $([Desk]::Windows($p.Id))"
  Start-Sleep 15
  $p.Refresh(); $a = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 20; $p.Refresh()
  Say ("      processor at rest {0:n2} % of one core" -f (($p.TotalProcessorTime.TotalMilliseconds - $a) / 200))
}

Say "What Start lists"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$shell = New-Object -ComObject WScript.Shell
# What lies in Windows' own folders counts as a tool of Windows, so the new program lies elsewhere.
$probe = "$env:LOCALAPPDATA\Skewprobe"
New-Item -ItemType Directory -Force $probe | Out-Null
Copy-Item "$env:SystemRoot\System32\charmap.exe" "$probe\skewprobe.exe" -Force
$made = @{ "Skewprobe" = "$probe\skewprobe.exe"; "Uninstall Skewprobe" = "$env:SystemRoot\System32\cleanmgr.exe"; "Skewprobe lost" = "$env:SystemDrive\nowhere\lost.exe" }
foreach ($name in $made.Keys) { $l = $shell.CreateShortcut("$menu\$name.lnk"); $l.TargetPath = $made[$name]; $l.Save() }
$list = @()
foreach ($i in 1..10) {
  Start-Sleep 2
  Run @("--apps", "`"$Out\apps.txt`"")
  $list = @(Get-Content "$Out\apps.txt" -Encoding utf8 -ErrorAction SilentlyContinue | ForEach-Object { $k, $icon, $name, $id, $target = $_ -split "`t"; [pscustomobject]@{ Kind = $k; Icon = $icon; Name = $name; Id = $id; Target = $target } })
  if (@($list | Where-Object Name -match "Skewprobe").Count -eq 3) { break }
}
$list | ForEach-Object { Say "      $($_.Kind), $($_.Icon): $($_.Name)   [$($_.Id)]" }
$kind = { param($n) ($list | Where-Object Name -eq $n | Select-Object -First 1).Kind }
Check "apps are listed" (@($list | Where-Object Kind -eq "app").Count -gt 3)
Check "a new program is one of them" ((& $kind "Skewprobe") -eq "app")
Check "its uninstaller is not" ((& $kind "Uninstall Skewprobe") -eq "extra")
Check "a shortcut to nowhere is not" ((& $kind "Skewprobe lost") -eq "extra")
Check "each has a name" (@($list | Where-Object { -not "$($_.Name)".Trim() }).Count -eq 0)
$bare = @($list | Where-Object { $_.Kind -eq "app" -and $_.Icon -ne "icon" })
Check "each app has an icon ($($bare.Name -join ', '))" ($bare.Count -eq 0)
$made.Keys | ForEach-Object { Remove-Item "$menu\$_.lnk" -Force }
Remove-Item $probe -Recurse -Force -ErrorAction SilentlyContinue

Say "Its own video editor"
$p = Start-Process $Exe "--video", "`"$(Join-Path $PSScriptRoot ..\crates\video\tests\valley.mp4)`"" -PassThru
$t = [Diagnostics.Stopwatch]::StartNew()
while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
Check "it opens a video" ([Desk]::Windows($p.Id) -gt 0)
Say "      after $($t.ElapsedMilliseconds) ms"
Start-Sleep 3
Shot "9-video"
$null = $p.CloseMainWindow()
Closed "it closes" $p

Say "Its own viewer"
foreach ($file in "..\crates\view\tests\held.jpg", "..\crates\video\tests\valley.mp4") {
  $p = Start-Process $Exe "--view", "`"$(Join-Path $PSScriptRoot $file)`"" -PassThru
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
  Check "it opens $(Split-Path $file -Leaf)" ([Desk]::Windows($p.Id) -gt 0)
  Say "      after $($t.ElapsedMilliseconds) ms"
  Start-Sleep 3
  Shot "9-view-$((Split-Path $file -Leaf) -replace '\..*')"
  $null = $p.CloseMainWindow()
  Closed "it closes" $p
}

Say "Its own debloat tools"
$p = Start-Process $Exe "--debloat" -PassThru
$t = [Diagnostics.Stopwatch]::StartNew()
while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
Check "they open" ([Desk]::Windows($p.Id) -gt 0)
Say "      after $($t.ElapsedMilliseconds) ms"
Start-Sleep 3
Shot "9-debloat"
$null = $p.CloseMainWindow()
Closed "they close" $p

Say "Its own wallpaper"
$p = Start-Process $Exe "--wallpaper" -PassThru
$t = [Diagnostics.Stopwatch]::StartNew()
while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
Check "its window opens" ([Desk]::Windows($p.Id) -gt 0)
Say "      after $($t.ElapsedMilliseconds) ms"
Start-Sleep 3
Shot "9-wallpaper"
$null = $p.CloseMainWindow()
Closed "it closes" $p

Say "Its own file manager"
$t = [Diagnostics.Stopwatch]::StartNew()
$p = Explorer "`"$env:SystemRoot`""
while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
Check "it opens a folder" ([Desk]::Windows($p.Id) -gt 0)
Say "      after $($t.ElapsedMilliseconds) ms"
Start-Sleep 2
Shot "9-files"
[Desk]::Close($p.Id)
Closed "it closes" $p
Check "Skew is still there" ($null -ne (Main))

Say "Its own task manager"
$tasks = { Copies | Where-Object { $_.CommandLine -match "--tasks" } | Select-Object -First 1 }
$t = [Diagnostics.Stopwatch]::StartNew()
[Windows.Forms.SendKeys]::SendWait("^+{ESC}")
while (-not ((& $tasks) -and [Desk]::Windows((& $tasks).ProcessId)) -and $t.Elapsed.TotalSeconds -lt 10) { Start-Sleep -Milliseconds 20 }
Check "Ctrl+Shift+Esc opens it" ($null -ne (& $tasks) -and [Desk]::Windows((& $tasks).ProcessId) -gt 0)
Say "      after $($t.ElapsedMilliseconds) ms, with the time it takes to look"
Start-Sleep 3
Check "the one of Windows stays away" ($null -eq (Get-Process Taskmgr -ErrorAction SilentlyContinue))
Say "      in front: $([Desk]::Front())"
Shot "8-tasks"
[Windows.Forms.SendKeys]::SendWait("^+{ESC}")
Start-Sleep 2
Check "a second press brings no second one" (@(Copies | Where-Object { $_.CommandLine -match "--tasks" }).Count -eq 1)
Check "Skew is still there" ($null -ne (Main))
Clean
Measured

$gallery = Join-Path (Split-Path $Exe) "gallery.exe"
if (Test-Path $gallery) {
  Say "The window for the bigger parts"
  $t = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process $gallery -PassThru
  while ([Desk]::Windows($p.Id) -eq 0 -and $t.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
  Check "a window comes up" ([Desk]::Windows($p.Id) -gt 0)
  Say "      after $($t.ElapsedMilliseconds) ms"
  Start-Sleep 2
  foreach ($k in 1..3) { [Windows.Forms.SendKeys]::SendWait("{DOWN 5}"); Start-Sleep -Milliseconds 300 }
  Shot "7-window"
  # As a screen reader does it: find the button by its name and press it.
  try {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $p.Refresh()
    $w = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    $named = { param($t) $w.FindFirst("Descendants", (New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $t)) }
    $press = { param($t) (& $named $t).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 500 }
    Check "a screen reader finds the rows" ($null -ne (& $named "Row 18"))
    & $press "Reset"
    Shot "7-window-asks"
    Check "it can answer the sheet, and only that" (($null -ne (& $named "Keep")) -and ($null -eq (& $named "Row 18")))
    & $press "Keep"
    Check "the sheet goes" (($null -eq (& $named "Keep")) -and ($null -ne (& $named "Row 18")))
  } catch { Check "a screen reader can use the window: $_" $false }
  $p.Refresh(); $a = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $p.Refresh()
  Say ("      private memory {0} MB, at rest {1:n2} % of one core" -f [int]($p.PrivateMemorySize64 / 1MB), (($p.TotalProcessorTime.TotalMilliseconds - $a) / 100))
  $null = $p.CloseMainWindow()
  Closed "it closes" $p
}

Say "A normal end"
Start-Process $Exe
Until "hidden" 20 | Out-Null
Start-Sleep 3
Run "--quit"
$ms = Until "seen" 15
Check "the taskbar is back after --quit" ($null -ne $ms)
Say "      after $ms ms"
Start-Sleep 3
$left = Copies
Check "no process is left $($left.CommandLine -join ", ")" ($left.Count -eq 0)
Clean

Say "Folders open in Skew only while it runs"
$classes = "HKCU:\Software\Classes"
function Verb { (Get-Item "$classes\Directory\shell" -ErrorAction SilentlyContinue)?.GetValue("") }
function Verbs($is, $seconds) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (((Verb) -eq "skewfiles") -eq $is) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
# Where a folder really opens: ours is a process of its own, and one of it may wait without a window.
function InSkew {
  # One that came late, from the folder before, would count for this one.
  $late = @(Get-Process skewfiles -ErrorAction SilentlyContinue | Where-Object { [Desk]::Windows($_.Id) })
  if ($late) { Say "      $($late.Count) explorer still there from before"; $late | Stop-Process -Force -ErrorAction SilentlyContinue }
  # What opens a folder is read by Windows a moment after it is told of the change.
  Start-Sleep 1
  Start-Process "$env:SystemRoot\Media"; $ours = $false
  foreach ($i in 1..40) { if (Get-Process skewfiles -ErrorAction SilentlyContinue | Where-Object { [Desk]::Windows($_.Id) }) { $ours = $true; break }; Start-Sleep -Milliseconds 100 }
  Start-Sleep 1
  Get-Process skewfiles -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  # A window that is just closing is still in the list, as nothing, or goes before it is asked.
  try { (New-Object -ComObject Shell.Application).Windows() | Where-Object { $_ } | ForEach-Object { try { $_.Quit() } catch { Say "      a window was gone already" } } }
  catch { Say "      the list of windows was gone: $_" }
  $ours
}
Set-Content "$env:SKEW_HOME\folders.on" ""
foreach ($end in "--quit", "killed", "restored") {
  Start-Process $Exe
  $null = Until "hidden" 20
  Check "with the switch on, a folder opens in Skew" ((Verbs $true 10) -and (InSkew))
  if ($end -eq "--quit") { Run "--quit" }
  elseif ($end -eq "killed") { Stop-Process -Id (Main).ProcessId -Force }
  else { Run "--restore" }
  Check "$end, it opens in Explorer again" ((Verbs $false 15) -and -not (InSkew))
  Check "      and no key of ours is left" (-not (Test-Path "$classes\Directory\shell\skewfiles") -and -not (Test-Path "$classes\Drive\shell\skewfiles"))
  Check "      the switch is $(if ($end -eq "restored") { "off" } else { "still on" })" ((Test-Path "$env:SKEW_HOME\folders.on") -eq ($end -ne "restored"))
  Start-Sleep 3
}
Clean
# Somebody throws the file away by hand, without turning anything off first.
$away = Join-Path ([IO.Path]::GetTempPath()) "skew thrown away"
New-Item -ItemType Directory -Force $away | Out-Null
Copy-Item $Exe "$away\skew.exe"
Copy-Item (Join-Path (Split-Path $Exe) "skewfiles.exe") $away
Set-Content "$env:SKEW_HOME\folders.on" ""
Start-Process "$away\skew.exe"
$null = Until "hidden" 20
Check "a copy elsewhere opens folders" ((Verbs $true 10) -and (InSkew))
# Windows on ARM may still be translating the new file, and then holds it for a moment.
foreach ($i in 1..20) { try { Rename-Item "$away\skew.exe" "gone.exe" -ErrorAction Stop; break } catch { if ($i -eq 20) { throw }; Start-Sleep -Milliseconds 500 } }
Check "its file is moved away while it runs, and folders open in Explorer" ((Verbs $false 15) -and -not (InSkew))
Rename-Item "$away\gone.exe" "skew.exe"
Check "      it is back, and so is Skew" ((Verbs $true 15) -and (InSkew))
Stop-Process -Id (Main).ProcessId -Force
$t = [Diagnostics.Stopwatch]::StartNew()
while ($t.Elapsed.TotalSeconds -lt 30 -and (Test-Path $away)) { Start-Sleep -Milliseconds 300; Remove-Item $away -Recurse -Force -ErrorAction SilentlyContinue }
Check "ended in Task Manager and deleted, after $([int]$t.Elapsed.TotalSeconds) s" (-not (Test-Path $away))
Check "      folders open in Explorer" (((Verb) -ne "skewfiles") -and -not (InSkew))
Check "      and no key of ours is left" (-not (Test-Path "$classes\Directory\shell\skewfiles") -and -not (Test-Path "$classes\Drive\shell\skewfiles"))
Clean
# As 0.1.0 could leave it: the entries are there, and nothing remembers them.
New-Item "$classes\Directory\shell\skewfiles\command" -Force | Out-Null
Set-Item "$classes\Directory\shell\skewfiles\command" "`"$Exe`" --files `"%1`""
Set-Item "$classes\Directory\shell" "skewfiles"
Check "entries that nobody remembers" ((Verb) -eq "skewfiles")
Start-Process $Exe
$null = Verbs $false 20
# Which way folders open is the first entry to go, the rest follows.
foreach ($i in 1..20) { if (-not (Test-Path "$classes\Directory\shell\skewfiles")) { break }; Start-Sleep -Milliseconds 100 }
Check "are gone after the next start" (((Verb) -ne "skewfiles") -and -not (Test-Path "$classes\Directory\shell\skewfiles") -and -not (InSkew))
Run "--quit"
Clean

}
if ($Part -in "", "kill") {
Say "Killed at any moment"
foreach ($wait in 0, 50, 100, 200, 300, 400, 600, 800, 1200, 2000, 4000) {
  $p = Start-Process $Exe -PassThru
  Start-Sleep -Milliseconds $wait
  $was = Taskbar
  taskkill /F /T /PID $p.Id 2>&1 | Out-Null
  # It may still be on its way out of sight, so wait for a moment before looking.
  Start-Sleep -Milliseconds 700
  $ms = Until "seen" 20
  Start-Sleep 3
  Check "killed with its tree after $wait ms (taskbar was $was)" (($null -ne $ms) -and (Taskbar) -eq "seen")
  Check "      nothing is left to restore" (-not (Test-Path "$env:SKEW_HOME\taskbar.txt"))
  Clean
}

Say "Both processes killed"
Start-Process $Exe
if ($null -eq (Until "hidden" 20)) { Check "the taskbar is hidden" $false }
Start-Sleep 3
Copies | Sort-Object { $_.CommandLine -notmatch "--watch" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep 2
# Explorer may show a taskbar that hides itself at any time, so what counts is whether the note is still there.
Check "nobody was left to clean up" ((Copies).Count -eq 0 -and (Test-Path "$env:SKEW_HOME\taskbar.txt"))
Say "      taskbar now: $(Taskbar)"
Run "--restore"
Check "--restore brings it back" (($null -ne (Until "seen" 10)) -and -not (Test-Path "$env:SKEW_HOME\taskbar.txt"))
Clean

}
if ($Part -in "", "basics") {
Say "The wallpaper comes and goes with Skew"
$behind = { @(Copies | Where-Object { $_.CommandLine -match "--desktop" }) }
$desk = "$env:SKEW_HOME\profiles\main\desktop.toml"
Set-Content $desk "on = true`nwallpaper = 'scene:ridges'"
Start-Process $Exe
Until "hidden" 20 | Out-Null
$t = [Diagnostics.Stopwatch]::StartNew()
while ((& $behind).Count -eq 0 -and $t.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 200 }
Check "it is there" ((& $behind).Count -eq 1)
Start-Sleep 5
Shot "3-wallpaper"
$m = Main
if ($m) { Stop-Process -Id $m.ProcessId -Force }
$t.Restart()
while ((& $behind).Count -gt 0 -and $t.Elapsed.TotalSeconds -lt 10) { Start-Sleep -Milliseconds 200 }
Check "it ends when Skew is killed" ((& $behind).Count -eq 0)
Remove-Item $desk
Clean

Say "Explorer restarts"
Start-Process $Exe
Until "hidden" 20 | Out-Null
Start-Sleep 3
Get-Process explorer | Stop-Process -Force
Start-Sleep 4
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Start-Sleep 10
Shot "3-explorer-restarted"
Check "it still runs" ($null -ne (Main))
Check "the new taskbar is hidden too" ((Taskbar) -eq "hidden")
$m = Main
if ($m) { Stop-Process -Id $m.ProcessId -Force }
Check "and comes back when Skew is killed" ($null -ne (Until "seen" 20))
Clean

}
if ($Part -in "", "laptop") {
Say "Laptop mode"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Power {
  [DllImport("powrprof.dll")] static extern uint PowerGetUserConfiguredDCPowerMode(out Guid g);
  [DllImport("powrprof.dll")] static extern uint PowerSetUserConfiguredDCPowerMode(ref Guid g);
  // Both answer with "" when this Windows does not have power modes.
  public static string Get() { try { Guid g; return PowerGetUserConfiguredDCPowerMode(out g) == 0 ? g.ToString() : ""; } catch (EntryPointNotFoundException) { return ""; } }
  public static bool Set(string s) { try { var g = new Guid(s); return PowerSetUserConfiguredDCPowerMode(ref g) == 0; } catch (EntryPointNotFoundException) { return false; } }
}
"@
$saving = "961cc777-2547-4f9d-8174-7d86181b8a7a"
$fast = "ded574b5-45a0-4f42-8737-46345c09c238"
$note = "$env:SKEW_HOME\power.txt"
# Milliseconds until Windows is in this mode, or $null.
function Mode($is, $seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) {
    if ([Power]::Get() -eq $is) { return [int]$t.ElapsedMilliseconds }
    Start-Sleep -Milliseconds 50
  }
  $null
}
$first = [Power]::Get()
# Not the usual one, to see that it is really this one that comes back.
$can = $first -ne "" -and [Power]::Set($fast) -and [Power]::Get() -eq $fast
Say "      this Windows has power modes: $can (it was '$first')"
$env:SKEW_BATTERY = "50"
if ($can) {
  foreach ($end in "--quit", "killed", "both killed") {
    Start-Process $Exe
    Check "energy is saved on battery" ($null -ne (Mode $saving 20))
    Check "      what was there is written down" (Test-Path $note)
    Until "hidden" 20 | Out-Null
    Start-Sleep 2
    if ($end -eq "--quit") { Shot "8-laptop"; Run "--quit" }
    elseif ($end -eq "killed") { Stop-Process -Id (Main).ProcessId -Force }
    else {
      Copies | Sort-Object { $_.CommandLine -notmatch "--watch" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
      Start-Sleep 1
      Check "      nobody was left to clean up" (((Copies).Count -eq 0) -and [Power]::Get() -eq $saving)
      Run "--restore"
    }
    Check "${end}: the mode from before is back" ($null -ne (Mode $fast 15))
    Start-Sleep 1
    Check "      nothing is left to restore" (-not (Test-Path $note))
    Clean
  }
  Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[laptop]`nwhen = `"never`""
  Start-Process $Exe
  Until "hidden" 20 | Out-Null
  Start-Sleep 4
  Check "switched off, it changes nothing" (([Power]::Get() -eq $fast) -and -not (Test-Path $note))
  Clean
  Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
  $null = [Power]::Set($first)
} else {
  Start-Process $Exe
  Until "hidden" 20 | Out-Null
  Start-Sleep 4
  Check "it runs without power modes" ($null -ne (Main))
  Clean
}
Remove-Item Env:SKEW_BATTERY

Say "VoidPad"
$app = "$env:APPDATA\VoidPad"
$config = "$env:SKEW_HOME\profiles\main\config.toml"
if (Test-Path $app) { Say "      skipped: the VoidPad app has settings here" }
else {
  mkdir $app | Out-Null
  Set-Content "$app\settings.ini" "enabled=1`nhold_key=ralt`nsensitivity=9`ntap=next"
  Set-Content $config "[general]`nwelcomed = true`nupdates = false"
  Start-Process $Exe
  Until "hidden" 20 | Out-Null
  $has = { param($what) (Get-Content $config -Raw) -match "(?ms)^\[voidpad\].*^$what" }
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt 20 -and -not (& $has 'looked = true')) { Start-Sleep -Milliseconds 300 }
  Check "it takes over the settings of the app" ((& $has 'listen = "on"') -and (& $has 'key = "right-alt"') -and (& $has 'sensitivity = 9') -and (& $has 'tap = "next"'))
  Clean
  # What was chosen in Skew afterwards stays.
  Set-Content $config "[general]`nwelcomed = true`nupdates = false`n[voidpad]`nlooked = true`nsensitivity = 3"
  Start-Process $Exe
  Until "hidden" 20 | Out-Null
  Start-Sleep 5
  Check "      but only once" (& $has 'sensitivity = 3')
  Check "it listens without trouble" ($null -ne (Main))
  Clean
  Remove-Item $app -Recurse
  Set-Content $config "[general]`nwelcomed = true`nupdates = false"
}

}
if ($Part -in "", "install") {
Say "Installing and removing"
Remove-Item Env:SKEW_HOME
$traces = {
  @("$env:LOCALAPPDATA\Skew", "$env:LOCALAPPDATA\Programs\Skew", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Skew.lnk",
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Skew") | Where-Object { Test-Path $_ }
  foreach ($k in "Run", "Explorer\StartupApproved\Run") {
    if ((Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\$k" -ErrorAction SilentlyContinue).PSObject.Properties.Name -contains "Skew") { $k }
  }
}
Check "nothing is there before" (@(& $traces).Count -eq 0)
Run "--install"
Start-Sleep 6
Shot "4-first-start"
Check "installed" (Test-Path "$env:LOCALAPPDATA\Programs\Skew\skew.exe")
Run "--uninstall --quiet --purge" "$env:LOCALAPPDATA\Programs\Skew\skew.exe"
Start-Sleep 8
$left = @(& $traces)
Check "removed without a trace $left" ($left.Count -eq 0)
Check "the taskbar is there" ((Taskbar) -eq "seen")
$left = Copies
Check "no process is left $($left.CommandLine -join ", ")" ($left.Count -eq 0)
Shot "5-after"
}

Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
