# Runs the video editor on a real desktop: opens a video, plays it, takes a part out with the keyboard and saves it.
#   pwsh scripts/video-test.ps1 -Exe target\fast\examples\video.exe -Cut target\fast\examples\cut.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Cut, [string]$Out = "video-test")
# Lower a number when it got better, and raise one only for a reason that is worth its price.
$limits = @{ open = 1200; memory = 160; idle = 0.5; answer = 200; save = 400; pack = 1500 }
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
. "$PSScriptRoot\threads.ps1"
$Exe = (Resolve-Path $Exe).Path; $Cut = (Resolve-Path $Cut).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  public static IntPtr Of(uint of) {
    IntPtr r = IntPtr.Zero;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid == of && IsWindowVisible(h)) r = h; return r == IntPtr.Zero; }, IntPtr.Zero);
    return r;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static string Title() { var s = new System.Text.StringBuilder(256); GetWindowText(GetForegroundWindow(), s, 256); return s.ToString(); }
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
  try {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen
    $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $i.Save("$Out\$name.png"); $g.Dispose()
    $i
  } catch { Say "no picture of ${name}: $_" }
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
# Windows 11 on ARM offers to install Linux in the middle of it, in a window that takes any key for a yes.
function Ours {
  $w = Get-Process wsl -ErrorAction SilentlyContinue
  if ($w) { Say "      closing wsl"; $w | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 1 }
  if ($script:p -and -not $script:p.HasExited -and [Win]::Front() -ne $script:p.Id -and [Win]::Title() -notin "Search", "Start") {
    $null = [Win]::SetForegroundWindow([Win]::Of($script:p.Id)); Start-Sleep -Milliseconds 500
  }
}
function Keys($k, $wait = 500) { Ours; [Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds $wait }
# Where the time goes when something is saved, in milliseconds of the day.
$env:SKEW_SAVES = "$Out\saves.txt"
function Now { [int64][DateTime]::UtcNow.TimeOfDay.TotalMilliseconds }
function Steps($from) {
  Start-Sleep -Milliseconds 300
  Say "        $from the key is sent; in front now: $([Win]::Title())"
  Get-Content $env:SKEW_SAVES -ErrorAction SilentlyContinue | ForEach-Object { Say "        $_" }
  Remove-Item $env:SKEW_SAVES -ErrorAction SilentlyContinue
}
# How many points differ between two pictures, in a hundred, looking at every fourth one.
function Differ($a, $b) {
  $n = 0; $all = 0
  for ($y = 0; $y -lt $a.Height; $y += 8) { for ($x = 0; $x -lt $a.Width; $x += 8) { $all++; if ($a.GetPixel($x, $y).ToArgb() -ne $b.GetPixel($x, $y).ToArgb()) { $n++ } } }
  100 * $n / $all
}
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# A name with everything that has a meaning somewhere.
$work = "$env:TEMP\skew video #1 100%"
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
$film = "$work\valley ü.mp4"
Copy-Item crates\video\tests\valley.mp4 $film
$sum = (Get-FileHash $film).Hash

Say "Coming up"
# The very first start ever, without a video: on ARM Windows translates the program and what it paints with. That is not about videos.
$p = Start-Process $Exe -PassThru
$null = Until { [Win]::Of($p.Id) -ne [IntPtr]::Zero } 30
[Asking]::Start([Win]::Of($p.Id)); Start-Sleep 3
Say "      the first start, without a video: the window answered at the latest after $([Asking]::Finish()) ms"
$p.Kill(); $p.WaitForExit()
$p = Start-Process $Exe "`"$film`"" -PassThru
$null = Until { [Win]::Of($p.Id) -ne [IntPtr]::Zero } 30
# The first video since the computer was started: Windows loads all it has for them, and the window must not wait for that.
[Asking]::Start([Win]::Of($p.Id)); Start-Sleep 3; $ms = [Asking]::Finish()
Check "the window always answered, at the latest after $ms ms, at most $($limits.answer * $slow) (asked $([Asking]::When) ms after the first time)" ($ms -le $limits.answer * $slow)
if ($ms -gt $limits.answer * $slow) { Slow }
$p.Kill(); $p.WaitForExit()
$p = Start-Process $Exe "`"$film`"" -PassThru
$ms = Until { [Win]::Of($p.Id) -ne [IntPtr]::Zero } 30
Check "open after $ms ms, at most $($limits.open * $slow)" ($null -ne $ms -and $ms -le $limits.open * $slow)
Start-Sleep 5
# On a new machine Start or the search opens by itself and keeps the keyboard.
foreach ($i in 1..5) { if ([Win]::Title() -notin "Search", "Start") { break }; Say "      closing $([Win]::Title())"; Keys "{ESC}" 2000 }
if ([Win]::Front() -ne $p.Id) { $null = [Win]::SetForegroundWindow([Win]::Of($p.Id)); Start-Sleep 1 }
Check "it has the keyboard" ([Win]::Front() -eq $p.Id)
$first = Shot "9-video"
# Windows counts in steps of 15.6 ms: in 8 seconds three of them were already 0.59 %. In 30 seconds the limit is ten.
$l = Load $p 30
Check ("at rest it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.idle * $slow)) ($l -le $limits.idle * $slow); $busy | ForEach-Object { Say "      at work: $_" }
$p.Refresh(); $mb = $p.PrivateMemorySize64 / 1MB
Check ("it takes {0:n1} MB, at most {1}" -f $mb, ($limits.memory * $slow)) ($mb -le $limits.memory * $slow)

Say "Playing"
Keys " " 1500
$a = Shot "9-video-playing"
$l = Load $p 4
Say ("      while it plays: {0:n1} % of one core, without a graphics card" -f $l)
$b = Shot "9-video-later"
$d = Differ $a $b
Check ("the picture moves: {0:n1} % of the screen is different" -f $d) ($d -gt 5)
Keys " "

Say "Cutting"
# Out of the middle: from 12.0 to 24.0, both key pictures.
Keys "{HOME}"
1..5 | ForEach-Object { Keys "^{RIGHT}" 250 }
Keys "s"
1..5 | ForEach-Object { Keys "^{RIGHT}" 250 }
Keys "s"
$null = Shot "9-video-pieces"
Keys "{UP}"; Keys "{DEL}"
$from = Now; Keys "^s" 200
$new = "$work\valley ü - cut.mp4"
$ms = Until { (Test-Path $new) -and (Get-Item $new).Length -gt 0 } 20
Check "saved after $ms ms" ($null -ne $ms); Steps $from
Start-Sleep 1
$null = Shot "9-video-saved"
Check "the original is as it was" ((Get-FileHash $film).Hash -eq $sum)
Check "nothing half done is left" (@(Get-ChildItem $work).Count -eq 2)
$was = & $Cut $film; $is = & $Cut $new
Say "      $($was[0])"; Say "      $($is[0])"
$gone = [double]($was[0] -split " ")[0] - [double]($is[0] -split " ")[0]
Check "it is $gone s shorter" ([Math]::Abs($gone - 12) -lt 0.2)
Keys "^s" 1500
Check "a second one gets a name of its own" (Test-Path "$work\valley ü - cut 2.mp4")

Say "At any picture"
# Seven pictures after a key picture. What lies between is packed while nobody waits for it, and the window goes on answering.
$h = [Win]::Of($p.Id)
Keys "{HOME}"; 1..3 | ForEach-Object { Keys "^{RIGHT}" 250 }; 1..7 | ForEach-Object { Keys "{RIGHT}" 60 }
[Asking]::Start($h); Keys "i" 3000; $ms = [Asking]::Finish()
Check "the window always answered while Windows packed, at the latest after $ms ms, at most $($limits.answer * $slow)" ($ms -le $limits.answer * $slow)
$null = Shot "9-video-exact"
[Asking]::Start($h)
1..40 | ForEach-Object { [Windows.Forms.SendKeys]::SendWait("{RIGHT}i"); Start-Sleep -Milliseconds 30 }
$ms = [Asking]::Finish()
Check "and while the mark moved on, at the latest after $ms ms, at most $($limits.answer * $slow)" ($ms -le $limits.answer * $slow)
Start-Sleep 3
function Save-Next($n, $before) {
  $f = "$work\valley ü - cut $n.mp4"
  Ours
  if ($before) { [Windows.Forms.SendKeys]::SendWait($before) }
  $from = Now; $t = [Diagnostics.Stopwatch]::StartNew()
  [Windows.Forms.SendKeys]::SendWait("^s")
  $there = Until { (Test-Path $f) -and (Get-Item $f).Length -gt 0 } 20
  $ms = [int]$t.ElapsedMilliseconds
  if ($null -eq $there) { $null = Shot "9-video-stuck"; Write-Host "      nothing came, and in front is: $([Win]::Title())" }
  Steps $from; $ms; Start-Sleep 1
}
$ms = Save-Next 3
Check "saved after $ms ms, at most $($limits.save * $slow)" ($ms -le $limits.save * $slow)
# The mark moved, and saved in the same moment: what nobody packed yet is packed now.
$ms = Save-Next 4 "{RIGHT}i"
Check "saved right after a mark moved: $ms ms, at most $($limits.pack * $slow)" ($ms -le $limits.pack * $slow)
$is = & $Cut "$work\valley ü - cut 3.mp4"; $on = & $Cut "$work\valley ü - cut 4.mp4"
Say "      $($is[0])"; Say "      $($on[0])"
$less = [double]($is[0] -split " ")[0] - [double]($on[0] -split " ")[0]
Check "one picture later is one picture shorter: $less s" ([Math]::Abs($less - 0.04) -lt 0.011)
$null = Shot "9-video-exact-saved"

Say "MKV"
$long = "$env:TEMP\skew-long"; Remove-Item $long -Recurse -Force -ErrorAction SilentlyContinue; New-Item -ItemType Directory $long | Out-Null
Copy-Item crates\video\tests\valley.mkv "$long\a.mkv"; & $Cut "$long\a.mp4" $film 12-24 | Out-Null
Push-Location $long
foreach ($e in "mp4", "mkv") { $all = 1..600 | ForEach-Object { "a.$e"; "0-" }; & $Cut "long.$e" @all | Select-Object -Last 1 | ForEach-Object { Say "      two hours of ${e}: $_" } }
Pop-Location
$took = @{}
foreach ($e in "mp4", "mkv") {
  $null = & $Cut "$long\long.$e"; Say "      $e, only read: $((& $Cut "$long\long.$e")[-1])"
  $q = Start-Process $Exe "`"$long\long.$e`"" -PassThru
  $ms = Until { [Win]::Of($q.Id) -ne [IntPtr]::Zero } 30
  [Asking]::Start([Win]::Of($q.Id)); $title = Until { $q.Refresh(); $q.MainWindowTitle -like "long*" } 30; Start-Sleep 4; $slowest = [Asking]::Finish()
  $took[$e] = $title
  Check "two hours of ${e}: a window after $ms ms, the film in it $title ms later, at most $($limits.open * $slow); it answered at the latest after $slowest ms" ($null -ne $title -and $title -le $limits.open * $slow -and $slowest -le $limits.answer * $slow)
  $null = [Win]::SetForegroundWindow([Win]::Of($q.Id)); Start-Sleep -Milliseconds 500
  $null = Shot "9-video-long-$e"
  # The end goes away, and what is left is saved.
  $was = $p; $p = $q
  Keys "{HOME}"; 1..4 | ForEach-Object { Keys "^{RIGHT}" 150 }; Keys "o" 1500
  $from = Now; $t = [Diagnostics.Stopwatch]::StartNew(); [Windows.Forms.SendKeys]::SendWait("^s"); $f = "$long\long - cut.$e"; $null = Until { (Test-Path $f) -and (Get-Item $f).Length -gt 0 } 20
  $ms = [int]$t.ElapsedMilliseconds
  Check "a part of the $e saved after $ms ms, at most $($limits.save * $slow)" ($ms -le $limits.save * $slow)
  Steps $from; $p = $was
  Say "      $((& $Cut "$long\long - cut.$e")[0])"
  $q.Kill(); $q.WaitForExit()
}
Remove-Item $long -Recurse -Force -ErrorAction SilentlyContinue
$null = [Win]::SetForegroundWindow([Win]::Of($p.Id)); Start-Sleep -Milliseconds 500

Say "The result, in the editor"
$q = Start-Process $Exe "`"$new`"" -PassThru; Start-Sleep 4
$null = Shot "9-video-result"
Check "it can be opened again" (-not $q.HasExited)
$q.Kill()
Check "the first one still runs" (-not $p.HasExited)
$p.Refresh(); $asked = $p.CloseMainWindow()
$shut = $p.WaitForExit(5000)
if (-not $shut) {
  $p.Refresh(); $null = Shot "9-video-stays"
  Say "      asked: $asked, it answers: $($p.Responding), its window: '$($p.MainWindowTitle)', threads: $(($p.Threads | ForEach-Object { "$($_.ThreadState)/$(if ($_.ThreadState -eq 'Wait') { $_.WaitReason })" } | Group-Object | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ', '), gone later: $($p.WaitForExit(15000))"
}
Check "it closes" $shut
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue

Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
