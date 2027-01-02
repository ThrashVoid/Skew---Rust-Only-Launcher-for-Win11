# Runs the wallpaper and the widgets on a real desktop: that they lie behind the icons, stop when nobody can see them,
# cost little, and leave the wallpaper of Windows as it was, however they end.
# It restarts Explorer and covers the screen, so it is meant for a build machine.
#   pwsh scripts/wallpaper-test.ps1 -Exe target\fast\examples\desktop.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "wallpaper-test")
# Lower a number when it got better, and raise one only for a reason that is worth its price.
# awake and asleep: MB that belong to it alone. away: % of one core while it cannot be seen. back: ms until it moves again. again: the same with a new Explorer.
$limits = @{ asleep = 45; away = 0.3; many = 0.5; back = 2500; again = 6000; end = 3000 }
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
# Windows 11 is only there on ARM, where every instruction is translated first.
$slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }
$media = (Resolve-Path "$PSScriptRoot\..\crates\desktop\examples\media").Path

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$failed = @()
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Sys {
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint what, uint n, IntPtr v, uint how);
  [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SetText(uint what, uint n, string v, uint how);
  // The one Windows brings along can be another one after every start of Explorer.
  public static void Wallpaper(string path) { SetText(20, 0, path, 3); }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  // Windows Server shows no animations unless it is asked to, and then a wallpaper has to stand still.
  public static void Animations(bool on) { SystemParametersInfo(0x1043, 0, (IntPtr)(on ? 1 : 0), 2); }
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static void Close(string title) { IntPtr h = FindWindow(null, title); if (h != IntPtr.Zero) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint how);
  // What a new Explorer does while it is not done yet: its own wallpaper comes to lie over ours, right behind the icons.
  public static bool Bury() {
    IntPtr top = FindWindow("Progman", null), icons = FindWindowEx(top, IntPtr.Zero, "SHELLDLL_DefView", null), own = FindWindowEx(top, IntPtr.Zero, "WorkerW", null);
    return icons != IntPtr.Zero && own != IntPtr.Zero && SetWindowPos(own, icons, 0, 0, 0, 0, 0x13);
  }
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr extra);
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(80); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  public struct Spot { public int x, y; }
  [DllImport("user32.dll")] static extern bool GetCursorPos(out Spot p);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Spot p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder t, int n);
  public static string Under() { Spot p; GetCursorPos(out p); var t = new System.Text.StringBuilder(200); GetClassName(WindowFromPoint(p), t, 200); return t.ToString(); }
  public static bool Icons() { return FindWindowEx(FindWindow("Progman", null), IntPtr.Zero, "SHELLDLL_DefView", null) != IntPtr.Zero; }
}
"@
function Say($t) { Write-Host $t; Add-Content "$Out\report.txt" $t }
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name } }
function Grab {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size); $g.Dispose()
  $i
}
function Shot($name) { try { $i = Grab; $i.Save("$Out\$name.png"); $i.Dispose() } catch { Say "no picture of ${name}: $_" } }
# Colours all over the upper part of the screen, where no taskbar is.
function Points {
  $i = Grab
  $v = foreach ($y in 1..12) { foreach ($x in 1..20) { $c = $i.GetPixel([int]($x * $i.Width / 21), [int]($y * $i.Height * 0.85 / 13)); $c.R; $c.G; $c.B } }
  $i.Dispose(); $v
}
function Apart($a, $b) { $s = 0; for ($i = 0; $i -lt $a.Count; $i++) { $s += [Math]::Abs($a[$i] - $b[$i]) }; $s / $a.Count }
function Until($what, $seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 30 }
  $null
}
# How long until our wallpaper is behind the icons. A new Explorer on Windows 11 may bring the page with the first
# questions back, which covers everything: it is closed, and the time counts from when the desktop can be seen.
function Back($seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $pages = 0; $script:asked = 0
  while ($t.Elapsed.TotalSeconds -lt $seconds) {
    $script:asked++; $a = Ask
    if ($a.text -match "window Shell_OOBEProxy" -and $pages -lt 12) { $pages++; $null = Clear-Desk; $t.Restart(); continue }
    if ($a.stands) { if ($pages) { Say "      closed the page with questions $pages times" }; return [int]$t.ElapsedMilliseconds }
    Start-Sleep -Milliseconds 30
  }
  Say $a.text; $null
}
function Load($seconds) {
  $p.Refresh(); $a = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep $seconds; $p.Refresh()
  ($p.TotalProcessorTime.TotalMilliseconds - $a) / $seconds / 10
}
function Memory { $p.Refresh(); $p.PrivateMemorySize64 / 1MB }

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-wallpaper-test"
$env:SKEW_SOFT = "1"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
$folder = "$env:SKEW_HOME\profiles\main"
New-Item -ItemType Directory -Force $folder | Out-Null
$few = '[[widgets]]
kind = "clock"
x = 0.5
y = 0.1
'
$many = $few + '[[widgets]]
kind = "calendar"
x = 1.0
y = 0.6
plate = true
[[widgets]]
kind = "music"
x = 0.5
y = 0.6
plate = true
[[widgets]]
kind = "system"
x = 0.5
y = 1.0
plate = true
'
function Settings($wallpaper, $widgets = $few, $on = "true") { Set-Content "$folder\desktop.toml" "on = $on`nwallpaper = '$wallpaper'`n$widgets" }
function Change { Start-Process $Exe "--reload" -Wait }
# What it says about itself.
function Ask {
  Remove-Item "$env:SKEW_HOME\desktop-report.txt" -ErrorAction SilentlyContinue
  Start-Process $Exe "--report" -Wait
  if ($null -eq (Until { Test-Path "$env:SKEW_HOME\desktop-report.txt" } 5)) { return @{ text = "no answer"; frames = -1 } }
  Start-Sleep -Milliseconds 30
  $t = Get-Content "$env:SKEW_HOME\desktop-report.txt" -Raw
  $r = @{ text = $t; frames = -1; pace = ""; asleep = $false; error = ""; raised = $t -match "raised true"; stands = $t -match "stands true" }
  if ($t -match "pace (\w+) frames (\d+) asleep (\w+) what .* error (.*)") { $r.pace = $Matches[1]; $r.frames = [int]$Matches[2]; $r.asleep = $Matches[3] -eq "true"; $r.error = $Matches[4].Trim() }
  $r
}
function Begin($with = "") { $script:p = if ($with) { Start-Process $Exe "--desktop $with" -PassThru } else { Start-Process $Exe "--desktop" -PassThru } }
# Something that fills the whole screen, in a process of its own.
function Cover {
  $code = 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.WindowState = 2; $f.BackColor = [Drawing.Color]::Gray; $f.TopMost = $true; [Windows.Forms.Application]::Run($f)'
  Start-Process pwsh -ArgumentList "-NoProfile", "-Command", $code -NoNewWindow -PassThru
}
# Only the desktop itself should be in sight. New machines ask questions, open Start and say things about their disks.
function Clear-Desk {
  Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  [Sys]::Close("System Properties"); Start-Sleep 1; [Sys]::Close("Performance Options")
  Start-Sleep 1
  [Windows.Forms.SendKeys]::SendWait("{ESC}")
  (New-Object -ComObject Shell.Application).MinimizeAll()
  Start-Sleep 1
}
[Sys]::Animations($true)
$i = New-Object Drawing.Bitmap 640, 480; $g = [Drawing.Graphics]::FromImage($i); $g.Clear([Drawing.Color]::FromArgb(190, 200, 210)); $g.Dispose(); $i.Save("$env:SKEW_HOME\windows.png"); $i.Dispose()
[Sys]::Wallpaper("$env:SKEW_HOME\windows.png")
foreach ($i in 1..3) { Clear-Desk }
$shell = New-Object -ComObject Shell.Application
$before = Points; Shot "0-before"

Say "Behind the icons"
Settings "scene:ridges" $many
Begin
$ms = Until { (Ask).frames -gt 3 } 20
Check "it moves after $ms ms" ($null -ne $ms)
Start-Sleep 2; $r = Ask; Say $r.text
Check "it lies where it should, behind the icons" $r.stands
Check "without an error" ($r.error -eq "none")
Shot "9-wallpaper-ridges"
$now = Points; Check ("the screen shows it, {0:n0} apart from before" -f (Apart $before $now)) ((Apart $before $now) -gt 12)
Check "there is a small picture for the dock" (Test-Path "$folder\desktop-still.png")
$a = (Ask).frames; $l = Load 5; $n = (Ask).frames - $a
Say ("      awake: {0:n1} MB, {1:n1} % of one core, about {2:n0} frames a second, all drawn by the processor here" -f (Memory), $l, ($n / 5))
$q = Start-Process $Exe "--desktop" -PassThru
Check "a second one ends at once" ($q.WaitForExit(5000) -and -not $p.HasExited)
# The first question to the network makes Windows load a lot, which must not be seen in what moves. The first number
# is for a widget that asks nobody.
$gaps = foreach ($k in "quote", "rates") {
  Settings "scene:ridges" ($few + "[[widgets]]`nkind = '$k'`nx = 1.0`ny = 1.0`nplate = true`n"); Change; Start-Sleep 4
  if ((Ask).text -match "gap ([\d.]+)") { $Matches[1] }; Start-Sleep 7
}
Say "      at most $($gaps[0]) ms between two frames, and $($gaps[1]) ms with the first question to the network"
Settings "scene:ridges" $many; Change; Start-Sleep 2

Say "When a window covers it"
$cover = Cover
$ms = Until { (Ask).pace -eq "Still" } 20
Check "it stands still, $ms ms after the window was asked for" ($null -ne $ms)
if ($null -eq $ms) { Say (Ask).text }
$a = (Ask).frames; Start-Sleep 2
Check "not a single frame is drawn" ((Ask).frames -eq $a)
$ms = Until { (Ask).asleep } 15
Check "after a while it sleeps" ($null -ne $ms)
Start-Sleep 6
# Windows counts in steps of 15.6 ms: in 10 seconds two of them were already 0.31 %. In 30 seconds the limit is five.
$l = Load 30; $mb = Memory
Check ("asleep it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.away * $slow)) ($l -le $limits.away * $slow)
Check ("asleep it takes {0:n1} MB, at most {1}" -f $mb, ($limits.asleep * $slow)) ($mb -le $limits.asleep * $slow)
$a = (Ask).frames; $cover.Kill()
$ms = Until { (Ask).frames -gt $a } 15
Check "it moves again after $ms ms, at most $($limits.back * $slow)" ($null -ne $ms -and $ms -le $limits.back * $slow)
if ($null -eq $ms) { Say (Ask).text }
Check "nothing went wrong meanwhile" ((Ask).error -eq "none")

Say "When Windows shows the desktop"
$cover = Cover; $null = Until { (Ask).pace -eq "Still" } 20
# It is a switch, and which way it stands after windows were minimized one by one differs between machines.
$shell.ToggleDesktop()
if ($null -eq (Until { (Ask).raised } 4)) { Say "      once more"; $shell.ToggleDesktop(); $null = Until { (Ask).raised } 6 }
$r = Ask
Check "the widgets come to the front with it" $r.raised
Check "it is in sight and moves" ($r.pace -eq "Go")
if ($r.pace -ne "Go" -or -not $r.raised) { Say $r.text }
Shot "9-wallpaper-shown"
$shell.ToggleDesktop()
$ms = Until { $r = Ask; $r.pace -eq "Still" -and -not $r.raised } 12
Check "back again it stands still behind the window" ($null -ne $ms)
if ($null -eq $ms) { Say (Ask).text }
$cover.Kill(); Start-Sleep 2; Clear-Desk

Say "On battery"
$p.Kill(); $p.WaitForExit()
$env:SKEW_BATTERY = "60"
Begin; $ms = Until { $x = Ask; $x.asleep -and $x.pace -eq "Still" } 30; Start-Sleep 1
Check "it sleeps without anything in front of it" ($null -ne $ms)
$d = Apart $before (Points); $e = Apart $now (Points)
Check ("its picture stays: {0:n0} apart from Windows, {1:n0} from when it moved" -f $d, $e) ($d -gt 12 -and $e -lt $d / 2)
Shot "9-wallpaper-battery"
$p.Kill(); $p.WaitForExit(); $env:SKEW_BATTERY = $null
Begin; $null = Until { (Ask).frames -gt 3 } 20

Say "Files"
Clear-Desk
foreach ($f in "clip.mp4", "clip.gif") {
  Settings "$media\$f"; Change; Start-Sleep 3
  # Windows on ARM has to translate all it has for videos first, which now and then takes longer.
  $first = (Ask).frames; $null = Until { $x = Ask; $x.frames -gt $first -or $x.error -ne "none" } 15
  $a = Ask; Start-Sleep 2; $b = Ask
  # Windows Server comes without the parts that play videos.
  $server = (Get-CimInstance Win32_OperatingSystem).ProductType -ne 1
  if ($f -like "*.mp4" -and $server -and $b.error -ne "none") { Say "      no videos here: $($b.error)"; continue }
  Check "$f plays, $(($b.frames - $a.frames) / 2) frames a second, error $($b.error)" ($b.error -eq "none" -and $b.frames -gt $a.frames + 4)
  if ($b.pace -ne "Go") { Say $b.text }
  Shot "9-wallpaper-$($f.Replace('.', '-'))"
}
$i = Grab; $i.Dispose()
$i = New-Object Drawing.Bitmap 400, 300; $g = [Drawing.Graphics]::FromImage($i); $g.Clear([Drawing.Color]::FromArgb(20, 160, 90)); $g.Dispose(); $i.Save("$env:SKEW_HOME\green.png"); $i.Dispose()
Settings "$env:SKEW_HOME\green.png" ""; Change; Start-Sleep 3
$i = Grab; $c = $i.GetPixel([int]($i.Width * 0.5), [int]($i.Height * 0.4)); $i.Dispose()
Check "a picture has its own colours: $($c.R) $($c.G) $($c.B), error $((Ask).error)" ([Math]::Abs($c.R - 20) + [Math]::Abs($c.G - 160) + [Math]::Abs($c.B - 90) -lt 12)
Settings "$env:SKEW_HOME\is-not-there.mp4" ""; Change; Start-Sleep 3
Check "one that is gone leaves the picture of Windows: $((Ask).error)" ((Ask).error -ne "none" -and (Apart $before (Points)) -lt 4)

# Red at the left, blue at the right. Turned to the right once, red is above.
$i = New-Object Drawing.Bitmap 600, 400; $g = [Drawing.Graphics]::FromImage($i); $g.Clear([Drawing.Color]::FromArgb(200, 40, 40)); $g.FillRectangle([Drawing.Brushes]::Blue, 300, 0, 300, 400); $g.Dispose(); $i.Save("$env:SKEW_HOME\two.png"); $i.Dispose()
$sides = foreach ($n in 0..3) {
  Settings "$env:SKEW_HOME\two.png" "fit = 'stretch'`n[play]`nturn = $n`nsharpness = 0.6"; Change; Start-Sleep 3
  $i = Grab; $of = { param($x, $y) $c = $i.GetPixel([int]($i.Width * $x), [int]($i.Height * $y)); if ($c.R -gt $c.B) { "r" } else { "b" } }
  "$(& $of 0.35 0.3)$(& $of 0.65 0.3)$(& $of 0.35 0.7)$(& $of 0.65 0.7)"; $i.Dispose()
}
Check "a picture turns: $sides" ("$sides" -eq "rbrb rrbb brbr bbrr")
if (-not $server) {
  Settings "$media\clip.mp4" "[play]`nturn = 1`nsharpness = -0.5"; Change; Start-Sleep 5
  $a = Ask; Start-Sleep 2; $b = Ask
  Check "a video plays turned, error $($b.error)" ($b.error -eq "none" -and $b.frames -gt $a.frames + 4)
  Shot "9-wallpaper-turned"
}

Say "Apps it makes room for"
Settings "scene:ridges" "[[rests]]`nexe = 'NOTEPAD.EXE'`nname = 'Notepad'"; Change; $null = Until { (Ask).pace -eq "Go" } 20
Check "it moves while the app is not open" ((Ask).pace -eq "Go")
$n = Start-Process "$env:SystemRoot\System32\notepad.exe" -PassThru
$ms = Until { (Ask).pace -eq "Still" } 15
Check "it stands still when the app opens, after $ms ms" ($null -ne $ms)
if ($null -eq $ms) { Say (Ask).text }
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
$ms = Until { (Ask).pace -eq "Go" } 15
Check "and goes on when it is closed, after $ms ms" ($null -ne $ms)

Say "Sound"
$q = Start-Process $Exe "--listen `"$media\clip.mp4`" `"$env:SKEW_HOME\heard.txt`"" -PassThru
if (-not $q.WaitForExit(20000)) { $q.Kill() }
$heard = Get-Content "$env:SKEW_HOME\heard.txt" -Raw -ErrorAction SilentlyContinue
if (-not $heard -and $server) { Say "      no sound in videos here" }
else { Check "the sound of a video can be read, jumps and goes round: $heard" ($heard -match "length (2\.9|3\.0)\d after 1\.[45]\d loud 0\.\d*[1-9]\d* round [012]\.") }
Settings "$media\clip.mp4" "[sound]`nvolume = 0.5"; Change; Start-Sleep 5
$r = Ask; $line = ($r.text -split "`n" | Where-Object { $_ -like "sound *" }) -join ""
Say "      with an output, or without one on a machine that has none: $line"
Check "looking for an output does not stop the pictures" ($server -or ($r.error -eq "none" -and $line -notlike "sound off*"))
Settings "scene:ridges" ""; Change; Start-Sleep 2
Check "no sound without a video" ((Ask).text -match "sound off")

Say "Taking turns"
Settings "scene:ridges" "[turns]`nevery = 1440`nitems = ['scene:snow', '$env:SKEW_HOME\is-not-there.mp4', 'scene:ink']"; Change; Start-Sleep 2
$a = Ask; Start-Process $Exe "--next" -Wait; Start-Sleep 2; $b = Ask; Start-Process $Exe "--next" -Wait; Start-Sleep 2; $c = Ask
$names = $a, $b, $c | ForEach-Object { if ($_.text -match "shows (\S+)") { $Matches[1] } }
Check "they follow each other and leave out what is gone: $names" ($names[0] -eq $names[2] -and $names[0] -ne $names[1] -and $names -contains "scene:snow" -and $names -contains "scene:ink")
Check "the screen follows" ($b.text -match [regex]::Escape($names[1].Substring(6)) -and $b.error -eq "none")

Say "Every widget"
Clear-Desk
$n = 0
$all = ("clock dial dots calendar weather music todo year battery system hands tall binary week gone sky hours record levels volume mixer outputs focus until note habit rings cores network disks programs agenda screen photo code flip world lyrics folder machine words clips switches quote apps rates day search colours moon charge stopwatch display round date air" -split " " | ForEach-Object {
  "[[widgets]]`nkind = '$_'`nx = $(($n % 7) / 6)`ny = $([Math]::Floor($n / 7) / 7)`nscale = 0.5`nplate = true`ntext = '$(switch ($_) { photo { "$env:SKEW_HOME\green.png" } folder { "$env:SystemRoot\Media" } world { "Tokyo, New York, Atlantis" } apps { "Microsoft Edge, is not there" } rates { "EUR, USD, INR" } default { "Read" } })'`nuntil = '2030-01-01'"; $n++ }) -join "`n"
Settings "scene:folds" $all; Change
$null = Until { ([regex]::Matches((Ask).text, "widget Some")).Count -eq 56 } 15
Start-Sleep 7; $r = Ask
$drawn = ([regex]::Matches($r.text, "widget Some.* old false")).Count
Check "all 56 are there and drawn: $drawn" ($drawn -eq 56)
$l = Load 10; Say ("      with all of them: {0:n1} MB, and {1:n1} % of one core together with the wallpaper" -f (Memory), $l)
Set-Clipboard "copied for the test"; Start-Sleep 1; Shot "9-wallpaper-widgets"
Check "an app is found by its name" ((Ask).text -match "apps 1\b")
Say "      exchange rates from the network: $(if ((Ask).text -match "rates (\d+)") { $Matches[1] }) of 2"
Check "what is copied shows up" ((Ask).text -match "copied [1-4]")
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
if ($r.text -match "widget Some\(Switches\) at (-?\d+),(-?\d+) size (\d+)x(\d+)") {
  $x = [int]$Matches[1] + [int]([int]$Matches[3] * 0.25); $y = [int]$Matches[2] + [int]([int]$Matches[4] * 0.72)
  $was = Get-ItemPropertyValue $key AppsUseLightTheme
  [Sys]::Click($x, $y); $ms = Until { (Get-ItemPropertyValue $key AppsUseLightTheme) -ne $was } 5
  Check "a click on the switch turns to dark or light" ($null -ne $ms)
  Start-Sleep 2; [Sys]::Click($x, $y); $ms = Until { (Get-ItemPropertyValue $key AppsUseLightTheme) -eq $was } 5
  Check "and back again" ($null -ne $ms); Start-Sleep 2
}
if ($r.text -match "widget Some\(Quote\) at (-?\d+),(-?\d+) size (\d+)x(\d+)") {
  [Sys]::Click([int]$Matches[1] + [int]([int]$Matches[3] * 0.5), [int]$Matches[2] + [int]([int]$Matches[4] * 0.5)); Start-Sleep 1
  Check "a click on the quote brings another one" ((Ask).text -match "another 1\b")
}
if ($r.text -match "widget Some\(Habit\) at (-?\d+),(-?\d+) size (\d+)x(\d+)") {
  # Today is the last of seven.
  [Sys]::Click([int]$Matches[1] + [int]([int]$Matches[3] * 0.88), [int]$Matches[2] + [int]([int]$Matches[4] * 0.52))
  $ms = Until { Test-Path "$folder\habits.json" } 5
  Check "a click on a habit marks the day" ($null -ne $ms -and (Get-Content "$folder\habits.json" -Raw) -match "Read")
}
if ($r.text -match "widget Some\(Focus\) at (-?\d+),(-?\d+) size (\d+)x(\d+)") {
  [Sys]::Click([int]$Matches[1] + [int]([int]$Matches[3] * 0.41), [int]$Matches[2] + [int]([int]$Matches[4] * 0.68)); Start-Sleep 3
  Shot "9-wallpaper-focus"
  $r = Ask; $runs = $r.text -match "focus 14[89]\d true"
  Check "the focus timer runs after a click" $runs
  if (-not $runs) { Say ("      it says: " + (($r.text -split "`n" | Where-Object { $_ -match "^(focus|pace|stands|raised)" }) -join "; ") + "; under the pointer: " + [Sys]::Under()) }
}
$cover = Cover; $null = Until { (Ask).pace -eq "Still" } 20; Start-Sleep 12
$l = Load 10
Check ("covered, all of them take {0:n2} % of one core, at most {1}" -f $l, ($limits.many * $slow)) ($l -le $limits.many * $slow)
$cover.Kill(); Start-Sleep 2; Clear-Desk

Say "Skins"
Copy-Item "$PSScriptRoot\..\crates\desktop\examples\skins" "$env:SKEW_HOME\skins" -Recurse
$without = Memory
Settings "scene:folds" ($few + "[[skins]]`nfile = 'Tryout\Tryout.ini'`nx = 0.1`ny = 0.4`n[[skins]]`nfile = 'Gone\Gone.ini'`n"); Change; Start-Sleep 4
$r = Ask
$there = $r.text -match "skin Tryout\\Tryout.ini at (-?\d+),(-?\d+) size (\d+)x(\d+) drawn (\d+) missing 0"
$at = $Matches # the next -match writes over it
Check "a skin is on the desktop" $there
Check "one that is not there is reported" ($r.text -match "no skin Gone")
if ($there) {
  $x = [int]$at[1]; $y = [int]$at[2]; $w = [int]$at[3]; $h = [int]$at[4]; $n = [int]$at[5]
  Start-Sleep 3
  Check "it goes on" ((Ask).text -match "drawn (\d+) missing" -and [int]$Matches[1] -gt $n)
  Say ("      with it {0:n1} MB, without {1:n1}" -f (Memory), $without)
  Shot "9-wallpaper-skin"
  [Sys]::Click($x + [int]($w * 95 / 340), $y + [int]($h * 218 / 260)); Start-Sleep 2
  Say "      clicked in $x,$y ${w}x$h on $([Sys]::Under())"
  Shot "9-wallpaper-skin-pressed"
  $r = Ask; $r.text -split "`n" -match "^skin|^refused" | ForEach-Object { Say "      $_" }
  Check "a click does what the skin says, but starts no program" ($r.text -match "refused .*notepad.exe" -and -not (Get-Process notepad -ErrorAction SilentlyContinue))
  $cover = Cover; $null = Until { (Ask).pace -eq "Still" } 20; Start-Sleep 2
  $null = (Ask).text -match "drawn (\d+) missing"; $n = [int]$Matches[1]; Start-Sleep 4
  $null = (Ask).text -match "drawn (\d+) missing"; Check "nobody sees it, so it rests" ([int]$Matches[1] -eq $n)
  $cover.Kill(); Start-Sleep 2; Clear-Desk
}
$pack = "$env:TEMP\skew-pack"; $null = New-Item "$pack\Skins\Packed" -ItemType Directory -Force
Set-Content "$pack\RMSKIN.ini" "[rmskin]`nName=Packed`nAuthor=Test`nLoadType=Skin`nLoad=Packed\Packed.ini"
Set-Content "$pack\Skins\Packed\Packed.ini" "[Rainmeter]`nUpdate=1000`n[A]`nMeter=Image`nSolidColor=200,80,120`nW=80`nH=80"
Set-Content "$pack\Skins\Packed\tool.exe" "no program"
Compress-Archive "$pack\*" "$pack.zip" -Force; Move-Item "$pack.zip" "$pack.rmskin" -Force
$window = Start-Process $Exe "--wallpaper","skins","$pack.rmskin" -PassThru
Check "a package is unpacked and its skin shown" (Until { (Ask).text -match "skin Packed\\Packed.ini at .* size 80x80|skin Packed\\Packed.ini at .* drawn" } 15)
Check "without the program in it" ((Test-Path "$env:SKEW_HOME\skins\Packed\Packed.ini") -and -not (Test-Path "$env:SKEW_HOME\skins\Packed\tool.exe"))
Start-Sleep 3; Shot "9-wallpaper-skins-window"
$null = $window.CloseMainWindow(); if (-not $window.WaitForExit(5000)) { $window.Kill() }
Settings "scene:folds"; Change; Start-Sleep 2
Check "without skins there are none" ((Ask).text -notmatch "(?m)^skin ")

Say "Explorer ends"
Settings "scene:snow"; Change; Start-Sleep 2
Get-Process explorer | Stop-Process -Force
Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
$null = Until { [Sys]::Icons() } 60
$ms = Back 40
Check "it is back $ms ms after the new one has its icons, at most $($limits.again * $slow)" ($null -ne $ms -and $ms -le $limits.again * $slow)
if ([Sys]::Bury()) {
  $was = (Ask).stands
  $ms = Back 20
  Check "when Explorer puts its own wallpaper in front, ours is back after $ms ms" ($null -ne $ms -and $ms -le 5000)
  Say "      it was behind it: $($was -eq $false), asked $asked times"
}
foreach ($i in 1..3) { Clear-Desk }
$a = (Ask).frames; Start-Sleep 1; Check "and moves" ((Ask).frames -gt $a)
Shot "9-wallpaper-snow"; Say (Ask).text

Say "However it ends"
$p.Kill(); $p.WaitForExit(); Start-Sleep 2
$d = Apart $before (Points); Check ("killed, the wallpaper of Windows is there, {0:n1} apart" -f $d) ($d -lt 4)
$dock = Start-Process ping "-n 90 127.0.0.1" -WindowStyle Hidden -PassThru
Begin $dock.Id; $null = Until { (Ask).frames -gt 3 } 20
$dock.Kill()
Check "it ends together with the dock" ($p.WaitForExit($limits.end))
Begin; $null = Until { (Ask).frames -gt 3 } 20
Settings "scene:snow" $few "false"; Change
Check "it ends when it is turned off" ($p.WaitForExit($limits.end))
Start-Sleep 1
$d = Apart $before (Points); Check ("the wallpaper of Windows is there, {0:n1} apart" -f $d) ($d -lt 4)

Say "Where it is chosen"
Settings "scene:folds" $many
$w = Start-Process $Exe "--wallpaper" -PassThru
$ms = Until { $w.Refresh(); $w.MainWindowHandle -ne 0 } 20
Check "open after $ms ms" ($null -ne $ms)
Start-Sleep 8; Shot "9-wallpaper-choose"
$w.Refresh(); Say ("      it takes {0:n1} MB while it is open" -f ($w.PrivateMemorySize64 / 1MB))
$null = $w.CloseMainWindow()
Check "it closes" ($w.WaitForExit(5000))

Get-Process desktop -ErrorAction SilentlyContinue | Where-Object Path -eq $Exe | Stop-Process -Force
Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
