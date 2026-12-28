# Runs the viewer on a real desktop: looks through a folder of pictures, zooms, deletes and takes it back, and plays a film.
#   pwsh scripts/view-test.ps1 -Exe target\fast\examples\view.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "view-test")
# Lower a number when it got better, and raise one only for a reason that is worth its price.
$limits = @{ open = 1200; memory = 160; idle = 0.5; answer = 200 }
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
. "$PSScriptRoot\threads.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win {
  public struct R { public int Left, Top, Right, Bottom; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, int data, IntPtr more);
  public static IntPtr Of(uint of) {
    IntPtr r = IntPtr.Zero;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid == of && IsWindowVisible(h)) r = h; return r == IntPtr.Zero; }, IntPtr.Zero);
    return r;
  }
  public static R Place(uint of) { R r; GetWindowRect(Of(of), out r); return r; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static string TitleOf(IntPtr h) { var s = new System.Text.StringBuilder(256); GetWindowText(h, s, 256); return s.ToString(); }
  public static string Title() { return TitleOf(GetForegroundWindow()); }
  public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
}
"@
Add-Type @"
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
// Asks a window again and again whether it is there, and keeps the longest time it took to answer.
public static class Asking {
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint how, uint ms, out IntPtr r);
  static volatile bool on; static long worst; static Thread t; public static int When; public static long Began;
  public static void Start(IntPtr h) {
    on = true; worst = 0; When = 0; Began = Environment.TickCount64;
    t = new Thread(() => { var all = Stopwatch.StartNew(); while (on) { var s = Stopwatch.StartNew(); IntPtr r; SendMessageTimeoutW(h, 0, IntPtr.Zero, IntPtr.Zero, 0, 30000, out r); if (s.ElapsedMilliseconds > worst) { worst = s.ElapsedMilliseconds; When = (int)(all.ElapsedMilliseconds - worst); } Thread.Sleep(3); } });
    t.IsBackground = true; t.Start();
  }
  public static object Finish() { on = false; t.Join(); return (int)worst; }
}
"@
$failed = @()
function Say($t) { Write-Host $t; Add-Content "$Out\report.txt" $t }
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name } }
# What the program itself says took long since it was asked first; both clocks count since Windows was started.
$env:SKEW_SLOW = "$Out\slow.txt"
function Slow {
  foreach ($l in @(Get-Content $env:SKEW_SLOW -ErrorAction SilentlyContinue)) {
    $at, $took, $what = $l -split " ", 3
    if ([long]$at + [long]$took -ge [Asking]::Began) { Say "      $([long]$at - [Asking]::Began) ms: $what, $took ms" }
  }
}
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  if ($name) { $i.Save("$Out\$name.png") }
  $g.Dispose()
  $i
}
function Until($what, $seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 5 }
  $null
}
function Load($p, $seconds) {
  $p.Refresh(); $was = [Threads]::Used($p.Id); $a = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep $seconds; $p.Refresh()
  $l = ($p.TotalProcessorTime.TotalMilliseconds - $a) / $seconds / 10
  $script:busy = [Threads]::Since($p.Id, $was)
  $l
}
function Ours {
  $w = Get-Process wsl -ErrorAction SilentlyContinue
  if ($w) { Say "      closing wsl"; $w | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 1 }
  if ($script:p -and -not $script:p.HasExited -and [Win]::Front() -ne $script:p.Id) {
    if ([Win]::Title() -in "Search", "Start") { [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1 }
    $null = [Win]::SetForegroundWindow([Win]::Of($script:p.Id)); Start-Sleep -Milliseconds 500
  }
}
function Keys($k, $wait = 700) { Ours; [Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds $wait }
function Shows($name, $seconds = 5) { $null -ne (Until { [Win]::TitleOf([Win]::Of($script:p.Id)).StartsWith($name) } $seconds) }
# How many points of the window differ between two pictures of the screen, in a hundred, looking at some of them.
function Differ($a, $b) {
  $r = [Win]::Place($script:p.Id); $n = 0; $all = 0
  for ($y = [Math]::Max(0, $r.Top + 60); $y -lt [Math]::Min($a.Height, $r.Bottom - 130); $y += 6) { for ($x = [Math]::Max(0, $r.Left + 10); $x -lt [Math]::Min($a.Width, $r.Right - 10); $x += 6) { $all++; if ($a.GetPixel($x, $y).ToArgb() -ne $b.GetPixel($x, $y).ToArgb()) { $n++ } } }
  100 * $n / [Math]::Max(1, $all)
}
function Open($file) {
  $script:p = Start-Process $Exe "`"$file`"" -PassThru
  $ms = Until { [Win]::Of($script:p.Id) -ne [IntPtr]::Zero } 30
  Start-Sleep 2; Ours
  $ms
}
function Close {
  $h = [Win]::Of($script:p.Id); $null = $script:p.CloseMainWindow()
  $ms = Until { [Win]::Of($script:p.Id) -ne $h } 10
  Check "its window goes after $ms ms, at most $(2 * $limits.answer * $slow)" ($null -ne $ms -and $ms -le 2 * $limits.answer * $slow)
  Check "it closes" ($script:p.WaitForExit(5000)); 
  if (-not $script:p.HasExited) { $script:p.Kill() }
}
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# A name with everything that has a meaning somewhere.
$work = "$env:TEMP\skew view #1 100%"
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
function Paint($name, $w, $h, $from, $to, $kind) {
  $i = New-Object Drawing.Bitmap $w, $h
  $g = [Drawing.Graphics]::FromImage($i); $g.SmoothingMode = "AntiAlias"
  $all = New-Object Drawing.Rectangle 0, 0, $w, $h
  $g.FillRectangle((New-Object Drawing.Drawing2D.LinearGradientBrush $all, ([Drawing.Color]$from), ([Drawing.Color]$to), 60), $all)
  $line = New-Object Drawing.Pen ([Drawing.Color]::FromArgb(90, 255, 255, 255)), 3
  for ($n = 1; $n -lt 40; $n++) { $g.DrawEllipse($line, $w * 0.7 - $n * $w / 40, $h * 0.35 - $n * $w / 40, $n * $w / 20, $n * $w / 20) }
  $g.DrawString("$w x $h", (New-Object Drawing.Font "Segoe UI", ($h / 40)), [Drawing.Brushes]::White, $w * 0.05, $h * 0.85)
  $i.Save("$work\$name", [Drawing.Imaging.ImageFormat]::$kind); $g.Dispose(); $i.Dispose()
}
Paint "holiday 1.png" 1600 900 "MidnightBlue" "Coral" "Png"
Paint "holiday 2 ü.jpg" 4000 3000 "DarkSlateBlue" "Orange" "Jpeg"
Paint "holiday 10.jpg" 3000 4000 "Teal" "Gold" "Jpeg"
Copy-Item crates\view\tests\held.jpg "$work\held.jpg"
Copy-Item crates\view\tests\moving.gif "$work\moving.gif"
Copy-Item crates\video\tests\valley.mp4 "$work\valley ü.mp4"
Set-Content "$work\valley ü.srt" "1`n00:00:00,000 --> 00:00:59,000`nThe valley, early in the morning.`nNobody is up yet." -Encoding utf8
Set-Content "$work\zero.jpg" "not a picture"
$null = [Win]::SetCursorPos(5, 5)

Say "A picture"
$null = Open "$work\holiday 2 ü.jpg"
$p.Kill(); $p.WaitForExit()
$ms = Open "$work\holiday 2 ü.jpg"
Check "open after $ms ms, at most $($limits.open * $slow)" ($null -ne $ms -and $ms -le $limits.open * $slow)
Check "it has the keyboard" ([Win]::Front() -eq $p.Id)
Check "its name is in the title" (Shows "holiday 2 ü.jpg")
# The pointer wakes the buttons, wherever the window is.
$r = [Win]::Place($p.Id)
$null = [Win]::SetCursorPos(($r.Left + $r.Right) / 2, ($r.Top + $r.Bottom) / 2); Start-Sleep -Milliseconds 300
$null = [Win]::SetCursorPos(($r.Left + $r.Right) / 2 + 20, ($r.Top + $r.Bottom) / 2); Start-Sleep -Milliseconds 500
$whole = Shot "9-view"
Start-Sleep 4
$null = Shot "9-view-rest"
$l = Load $p 30
Check ("at rest it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.idle * $slow)) ($l -le $limits.idle * $slow); if ($l -gt $limits.idle * $slow) { $busy | ForEach-Object { Say "      $_" } }
# After half a minute something of a new machine may have taken the keyboard, and the first key with it.
foreach ($i in 1..3) {
  Keys "=" ; Keys "=" 1500
  $d = Differ $whole (Shot "9-view-zoom")
  if ($d -gt 20) { break }
  Say "      try ${i}: the keyboard is with '$([Win]::Title())'"
}
Check ("zooming changes the picture: {0:n1} % is different" -f $d) ($d -gt 20)
Keys "1" 1500
$null = Shot "9-view-real"
Keys "0" 1500
$d = Differ $whole (Shot)
Check ("then all of it is there again: {0:n1} % is different" -f $d) ($d -lt 3)
Keys "r" 1500
$null = Shot "9-view-turned"

Say "Through the folder"
Keys "{RIGHT}"; Check "10 comes after 2" (Shows "holiday 10.jpg")
Keys "{LEFT}"; Keys "{LEFT}"; Check "and 1 before it" (Shows "holiday 1.png")
Keys "{LEFT}" 1000; Check "then the first of all, the right way up" (Shows "held.jpg")
$null = Shot "9-view-held"
Keys "{RIGHT}"
[Asking]::Began = [Environment]::TickCount64
Keys "{DEL}" 100
Check "deleting takes it away after $(Until { -not (Test-Path "$work\holiday 1.png") } 10) ms" (-not (Test-Path "$work\holiday 1.png"))
if (Test-Path "$work\holiday 1.png") { Say "      gone after $(Until { -not (Test-Path "$work\holiday 1.png") } 30) ms more"; Start-Sleep 1; Slow }
Check "the next one is shown" (Shows "holiday 2 ü.jpg")
Start-Sleep 1
$null = Shot "9-view-deleted"
Keys "^z" 100
Check "and it can be taken back" ($null -ne (Until { Test-Path "$work\holiday 1.png" } 10))
Check "it is shown again" (Shows "holiday 1.png")

Say "Full screen"
$was = [Win]::Place($p.Id)
Keys "f" 1500
$r = [Win]::Place($p.Id); $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
Check "it covers the screen" ($r.Left -le 0 -and $r.Top -le 0 -and $r.Right -ge $s.Width -and $r.Bottom -ge $s.Height)
Start-Sleep 3
$null = Shot "9-view-full"
Keys "{ESC}" 1000
$r = [Win]::Place($p.Id)
Check "and comes back to where it was" ("$($r.Left) $($r.Top) $($r.Right) $($r.Bottom)" -eq "$($was.Left) $($was.Top) $($was.Right) $($was.Bottom)")
$p.Refresh(); $mb = $p.PrivateMemorySize64 / 1MB
Check ("after all of that it takes {0:n1} MB, at most {1}" -f $mb, ($limits.memory * $slow)) ($mb -le $limits.memory * $slow)
Close

Say "One that moves"
$null = Open "$work\moving.gif"
$a = Shot; Start-Sleep -Milliseconds 150; $b = Shot; Start-Sleep -Milliseconds 170; $c = Shot "9-view-moving"
$d = (Differ $a $b) + (Differ $b $c)
# It is a small one in a large window.
Check ("it moves: {0:n2} % is different" -f $d) ($d -gt 0.1)
$l = Load $p 4
Say ("      while it does: {0:n1} % of one core, without a graphics card" -f $l)
$null = [Win]::ShowWindow([Win]::Of($p.Id), 6); Start-Sleep 1
$l = Load $p 10
Check ("minimized it costs {0:n2} %, at most {1}" -f $l, (2 * $limits.idle * $slow)) ($l -le 2 * $limits.idle * $slow)
$null = [Win]::ShowWindow([Win]::Of($p.Id), 9); Start-Sleep 1
Close

Say "Not a picture"
$null = Open "$work\zero.jpg"
$null = Shot "9-view-bad"
Check "it says so and lives on" (-not $p.HasExited)
# The first film since the computer was started: Windows loads all it has for them, and the window must not wait for that.
[Asking]::Start([Win]::Of($p.Id))
Keys "{LEFT}" 1500
Check "the film comes before it" (Shows "valley ü.mp4")
$ms = [Asking]::Finish()
Check "the window always answered, at the latest after $ms ms, at most $($limits.answer * $slow) (asked $([Asking]::When) ms after the first time)" ($ms -le $limits.answer * $slow)
if ($ms -gt $limits.answer * $slow) { Slow }
Close

Say "A film"
$null = Open "$work\valley ü.mp4"
$a = Shot
# Windows on ARM takes its time to translate all it has for videos, the first time.
$t = [Diagnostics.Stopwatch]::StartNew()
do { Start-Sleep 1; $b = Shot "9-view-film"; $d = Differ $a $b } while ($d -lt 5 -and $t.Elapsed.TotalSeconds -lt 20)
Say ("      the film was there after {0:n1} s" -f $t.Elapsed.TotalSeconds)
$a = $b; Start-Sleep 2; $d = Differ $a (Shot)
Check ("it plays by itself: {0:n1} % of it is different" -f $d) ($d -gt 5)
Start-Sleep 2
$null = Shot "9-view-film-rest"
$l = Load $p 4
Say ("      while it plays: {0:n1} % of one core, without a graphics card" -f $l)
Keys " " 1500
$a = Shot; Start-Sleep 1; $b = Shot
$d = Differ $a $b
Check ("the space bar stops it: {0:n1} % is different" -f $d) ($d -lt 1)
$r = [Win]::Place($p.Id)
$null = [Win]::SetCursorPos(($r.Left + $r.Right) / 2 + 90, $r.Bottom - 90); Start-Sleep -Milliseconds 300
# The line of time, wherever exactly it is.
foreach ($up in 60..120) { if ($up % 4 -eq 0) { $null = [Win]::SetCursorPos(($r.Left + $r.Right) / 2 + 90, $r.Bottom - $up); Start-Sleep -Milliseconds 40 } }
foreach ($up in 104, 100, 96) { $null = [Win]::SetCursorPos(($r.Left + $r.Right) / 2 + 91, $r.Bottom - $up); Start-Sleep -Milliseconds 100 }
Start-Sleep 2
$null = Shot "9-view-peek"
$null = [Win]::SetCursorPos(5, 5); Start-Sleep 1
$l = Load $p 20
Check ("while it stands still it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.idle * $slow)) ($l -le $limits.idle * $slow); if ($l -gt $limits.idle * $slow) { $busy | ForEach-Object { Say "      $_" } }
Keys "{RIGHT}" 1500
Check "five seconds on" ((Differ $b (Shot)) -gt 5)
Keys "f" 1000; Keys " " 4000
$null = Shot "9-view-film-full"
Keys "{ESC}" 1000
$p.Refresh(); $mb = $p.PrivateMemorySize64 / 1MB
Check ("it takes {0:n1} MB, at most {1}" -f $mb, ($limits.memory * $slow)) ($mb -le $limits.memory * $slow)
Keys "{DEL}" 100
Check "a film that plays can be deleted" ($null -ne (Until { -not (Test-Path "$work\valley ü.mp4") } 10))
Close

Say "Nothing"
$p = Start-Process $Exe -PassThru; $null = Until { [Win]::Of($p.Id) -ne [IntPtr]::Zero } 30; Start-Sleep 2
$null = Shot "9-view-empty"
Close
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
