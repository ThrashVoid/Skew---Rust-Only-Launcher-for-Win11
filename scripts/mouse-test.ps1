# Uses Skew with nothing but the mouse, as people do: the dock, Start, its menus, and every window it opens.
# Other tests press buttons the way a screen reader does, which says nothing about whether a real click arrives.
#   pwsh scripts/mouse-test.ps1 -Exe target\release\skew.exe -Out shots -Scale 150
# -Scale is the size of everything on the screen in percent. It changes the screen, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "mouse-test", [int]$Scale = 100)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
if ($Scale -ne 100) {
  $no = [Hand]::Size(1920, 1080); Start-Sleep 2
  $why = [Hand]::Scale($Scale); Start-Sleep 4
  Say "      1920 x 1080: $(if ($no) { "no, $no" } else { "yes" }); $Scale %: $(if ($why) { $why } else { "yes" })"
}

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-mouse-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndark_icons = $(if ($Scale -eq 100) { "false" } else { "true" })"
$dir = Join-Path ([IO.Path]::GetTempPath()) "skew mouse"
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$dir\Inside" | Out-Null
[IO.File]::WriteAllText("$dir\one.txt", "first"); [IO.File]::WriteAllText("$dir\two.txt", "second")

# From here on in real pixels, also what Windows says about places.
[Hand]::Real()
Say "The dock"
[Hand]::Animations()
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 6
# With a space, because the folder may have such a name.
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
Say "      on it: $(Names $dock)"
Shot "1-dock"
function Look($at) {
  $n = [int](16 * $Scale / 100); $b = New-Object Drawing.Bitmap (2 * $n), (2 * $n); $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($at[0] - $n, $at[1] - $n, 0, 0, $b.Size); $g.Dispose(); $b
}
# How much of the mark on Start looks different a moment later, or than it did in the picture given.
function Turning($at, $was) {
  $n = [int](16 * $Scale / 100); $one = if ($was) { $was } else { Look $at; Start-Sleep -Milliseconds 110 }; $two = $one, (Look $at)
  $k = 0
  for ($y = 0; $y -lt 2 * $n; $y += 2) { for ($x = 0; $x -lt 2 * $n; $x += 2) { if ([Math]::Abs($two[0].GetPixel($x, $y).G - $two[1].GetPixel($x, $y).G) -gt 40) { $k++ } } }
  $two | ForEach-Object { $_.Dispose() }; $k / ($n * $n)
}
$at = Where-Is $dock "Start"
if ($at) {
  [Hand]::Away(); Start-Sleep 1; $was = Look $at
  [Hand]::Point($at[0], $at[1]); Start-Sleep -Milliseconds 600
  $on = Turning $at; [Hand]::Away(); Start-Sleep 2; $off = Turning $at
  Say ("      the mark: {0:p0} moves under the pointer, {1:p0} without it" -f $on, $off)
  Check "the mark swirls under the pointer, and rests without it" ($on -gt 0.03 -and $off -lt 0.01)
  $other = Turning $at $was
  Check ("the mark is afterwards what it was before: {0:p0} differs" -f $other) ($other -lt 0.03)
}
$null = Point $dock "Start"
Check "a click opens Start" (There $dock "Search apps, files and the web")
Shot "2-start"
# Where the pin of the file manager opens ours, a theme does not show it twice.
$null = Point $dock $(if (There $dock "Files" 2) { "Files" } else { "File Explorer" })
Check "a click in Start opens the file manager" ((Explorer) -ne [IntPtr]::Zero)
$h = Explorer 1
if ($h -ne [IntPtr]::Zero) {
  Start-Sleep 2
  Say "      scale of the window: $([Hand]::Dpi($h) / 96)"
  Caption $h 2
  Check "Minimize" (Wait 3 { [Hand]::IsIconic($h) })
  [Hand]::Away(); Start-Sleep 1
  Say "      on the dock: $(Names $dock)"
  if (-not [Hand]::IsIconic($h)) { [void][Hand]::ShowWindow($h, 6); Start-Sleep 1 }
  # At 150 % the last icon may just not fit beside the clock, depending on its digits. Then it is behind this button.
  if (-not (There $dock "*Skew*" 2)) { $null = Point $dock "More apps" }
  $null = Point $dock "*Skew*"
  Check "a click on the dock brings it back" (Wait 3 { -not [Hand]::IsIconic($h) })
  if ([Hand]::IsIconic($h)) { [void][Hand]::ShowWindow($h, 9) }
  Start-Sleep 1
  Caption $h 0
  Check "Close" (Wait 8 { (Explorer 0) -eq [IntPtr]::Zero })
}
$null = Point $dock "Start" "Right"
Check "the right button on Start opens its menu" (There $dock "Shut down")
$null = Point $dock "Start" # only closes the menu
Check "a click beside a menu closes it" (-not (There $dock "Shut down" 1))
$null = Point $dock "Quick settings*" "Right"
Check "the right button opens the menu of the dock" (There $dock "What is on the bar")
Shot "3-menu"
$null = Point $dock "Settings"
Check "a click in the menu opens Settings" (There $dock "Appearance")
$null = Point $dock "Shortcuts"
Check "a click goes to another page" (There $dock "Win + S, Search")
Shot "4-settings"
$null = Point $dock "Quick settings*"
Check "a click opens the quick settings" (There $dock "*olume*")
$null = Point $dock "Quick settings*"

Say "The file explorer"
Start-Process $Exe "--files", "`"$dir`""
$h = Explorer; Start-Sleep 3
Check "a folder opens in it" ([Hand]::Title($h) -like "skew mouse*")
Shot "5-files"
$was = [Hand]::Place($h)
Caption $h 1; $big = Wait 4 { [Hand]::IsZoomed($h) }; Start-Sleep 1; Shot "6-files-big"
Caption $h 1; $small = Wait 4 { -not [Hand]::IsZoomed($h) }; Start-Sleep 1
Check "Maximize $big, and back $small" ($big -and $small)
# Under the header of the list: Inside, one.txt, two.txt.
At $h 294 182 "Twice"
Check "two clicks open a folder" (Wait 5 { [Hand]::Title($h) -like "Inside*" })
At $h 24 64
Check "Back" (Wait 5 { [Hand]::Title($h) -like "skew mouse*" })
At $h 60 64
Check "Forward" (Wait 5 { [Hand]::Title($h) -like "Inside*" })
At $h 96 64
Check "Up" (Wait 5 { [Hand]::Title($h) -like "skew mouse*" })
At $h 294 212; [Windows.Forms.SendKeys]::SendWait("{F2}"); Start-Sleep 1
[Windows.Forms.SendKeys]::SendWait("^a"); [Windows.Forms.SendKeys]::SendWait("three.txt"); Start-Sleep -Milliseconds 400; Shot "7-files-name"
[Windows.Forms.SendKeys]::SendWait("{ENTER}")
Check "a file chosen with the mouse gets another name" (Wait 6 { (Test-Path "$dir\three.txt") -and -not (Test-Path "$dir\one.txt") })
Start-Sleep 1
At $h 294 242 "Right"; Shot "8-files-menu"; [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
# After its new name three.txt is the first file, two.txt the second.
$b = [Hand]::Inside($h); $k = [Hand]::Dpi($h) / 96
$ms = [Hand]::Pull([int]($b[0] + 294 * $k), [int]($b[1] + 242 * $k), [int]($b[0] + 294 * $k), [int]($b[1] + 182 * $k)); Start-Sleep 2; Shot "9-files-pulled"
Say "      it hung on the pointer after $ms ms"
Get-ChildItem @($env:LOCALAPPDATA, $env:APPDATA, $dir, $env:SKEW_HOME | Where-Object { $_ }) -Recurse -Filter skewfiles.log -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName -Unique | ForEach-Object { Get-Content $_ | Where-Object { $_ -match "drag" } | ForEach-Object { Say "      $_" } }
Check "pulled into a folder" (Wait 6 { Test-Path "$dir\Inside\two.txt" })
At $h 74 213
Check "a place at the side" (Wait 5 { [Hand]::Title($h) -like "Downloads*" })
Shot "10-files-side"
Caption $h 0
Check "Close" (Wait 8 { (Explorer 0) -eq [IntPtr]::Zero })

Say "The top of every window"
foreach ($part in "--tasks", "--view", "--video", "--debloat", "--wallpaper") {
  $p = Start-Process $Exe $part -PassThru; $id = $p.Id; $h = Window $id; Start-Sleep 3
  if ($h -eq [IntPtr]::Zero) { Check "$part shows a window" $false; continue }
  $null = Point $id "Maximize"; $big = Wait 3 { [Hand]::IsZoomed($h) }
  $null = Point $id "Maximize"; $small = Wait 3 { -not [Hand]::IsZoomed($h) }
  $was = [Hand]::Place($h); $top = [int]($was[1] + 26 * [Hand]::Dpi($h) / 96); $x = [int]($was[0] + 50 * [Hand]::Dpi($h) / 96)
  # By the title, as buttons and choices fill the rest in the themes. To the left, so that Close stays on a small screen.
  [Hand]::Drag($x, $top, $x - 30, $top + 30)
  $moved = Wait 3 { $now = [Hand]::Place($h); $now[0] -ne $was[0] -and $now[1] -ne $was[1] }
  $null = Point $id "Minimize"; $least = Wait 3 { [Hand]::IsIconic($h) }
  [void][Hand]::ShowWindow($h, 9); Start-Sleep 1
  $null = Point $id "Close"; $shut = $p.WaitForExit(8000)
  Check "${part}: maximize $big, back $small, moved $moved, minimize $least, close $shut" ($big -and $small -and $moved -and $least -and $shut)
  if (-not $p.HasExited) { $p.Kill() }
}

Say "The end"
$null = Point $dock "Quick settings*" "Right"
$null = Point $dock "Quit"
Check "Quit in the menu of the dock" (Wait 10 { -not (Get-Process -Id $dock -ErrorAction SilentlyContinue) })
Start-Process $Exe "--quit" -Wait
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
