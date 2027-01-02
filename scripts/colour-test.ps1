# That all of Skew takes its colour from the wallpaper of Windows, at once when that is another one: the file others go by,
# the widgets and an open window. Then the widgets that are clicked, with the real pointer.
#   pwsh scripts/colour-test.ps1 -Exe target\release\skew.exe -Out shots
# It changes the wallpaper, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "colour-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Paper {
  [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool SetText(uint what, uint n, string v, uint how);
  public static void Set(string path) { SetText(20, 0, path, 3); }
  [StructLayout(LayoutKind.Sequential)] struct Spot { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Spot p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint how);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int how);
  // Minimize what lies there.
  public static void Aside(int x, int y) { ShowWindow(GetAncestor(WindowFromPoint(new Spot { X = x, Y = y }), 2), 6); }
}
"@
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-colour-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
$folder = "$env:SKEW_HOME\profiles\main"
New-Item -ItemType Directory -Force $folder | Out-Null
# Without glass, or the wallpaper itself would be seen through the window. Classic, as Graphite has no colour by design.
Set-Content "$folder\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndesign = `"classic`"`nglass = `"solid`"`ntheme = `"dark`""
$widgets = "search 0.5 0.1", "colours 0.0 0.5", "stopwatch 1.0 0.5", "rings 0.5 0.7" | ForEach-Object { $k, $x, $y = $_ -split " "; "[[widgets]]`nkind = '$k'`nx = $x`ny = $y`nplate = true" }
Set-Content "$folder\desktop.toml" "on = true`nwallpaper = ''`n$($widgets -join "`n")"
$papers = @{ blue = @(30, 70, 190); red = @(190, 40, 40); grey = @(120, 120, 120) }
foreach ($n in $papers.Keys) {
  $c = $papers[$n]; $i = New-Object Drawing.Bitmap 640, 480; $g = [Drawing.Graphics]::FromImage($i)
  $g.Clear([Drawing.Color]::FromArgb($c[0], $c[1], $c[2])); $g.Dispose(); $i.Save("$env:SKEW_HOME\$n.png"); $i.Dispose()
}
[Hand]::Real()
function Accent { $t = Get-Content "$env:SKEW_HOME\accent" -Raw -ErrorAction SilentlyContinue; if ($t) { $t.Trim() } else { "" } }
function Kind-Of($hex) {
  if ($hex -notmatch "^#[0-9a-f]{6}$") { return "none" }
  $c = [Drawing.ColorTranslator]::FromHtml($hex)
  if ([Math]::Max($c.R, [Math]::Max($c.G, $c.B)) - [Math]::Min($c.R, [Math]::Min($c.G, $c.B)) -lt 40) { "grey" } elseif ($c.B -gt $c.R + 40) { "blue" } elseif ($c.R -gt $c.B + 40) { "red" } else { "other" }
}
function Ask {
  $f = "$env:SKEW_HOME\desktop-report.txt"; Remove-Item $f -ErrorAction SilentlyContinue
  Start-Process $Exe "--desktop", "--report" -Wait
  $null = Wait 5 { Test-Path $f }; Start-Sleep -Milliseconds 40
  Get-Content $f -Raw -ErrorAction SilentlyContinue
}
function Of-Widgets { if ((Ask) -match "accent (#\w+)") { Kind-Of $Matches[1] } else { "none" } }
# The panel at the right of that window has switches and buttons, and no pictures. How much of it is strongly red and blue.
function Of-Window($h) {
  $k = [Hand]::Dpi($h) / 96; $p = [Hand]::Place($h); $w = [int](240 * $k); $t = [int]($p[3] - 90 * $k)
  $b = New-Object Drawing.Bitmap $w, $t; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen([int]($p[0] + $p[2] - 260 * $k), [int]($p[1] + 60 * $k), 0, 0, $b.Size); $g.Dispose()
  $red = 0; $blue = 0
  for ($y = 0; $y -lt $t; $y += 2) { for ($x = 0; $x -lt $w; $x += 2) { $c = $b.GetPixel($x, $y); if ($c.R -gt $c.B + 60) { $red++ } elseif ($c.B -gt $c.R + 60) { $blue++ } } }
  $b.Dispose(); if ($red -gt 40 -and $red -gt 8 * $blue) { "red" } elseif ($blue -gt 40 -and $blue -gt 8 * $red) { "blue" } elseif ($red + $blue -lt 20) { "grey" } else { "red $red, blue $blue" }
}

Say "The colour of the wallpaper"
[Paper]::Set("$env:SKEW_HOME\blue.png"); Start-Sleep 2
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 -and (Parts "--desktop").Count -gt 0 }; Start-Sleep 6
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
$studio = Start-Process $Exe "--wallpaper" -PassThru; $h = Window $studio.Id; Start-Sleep 3
Check "Skew shows a window" ($h -ne [IntPtr]::Zero)
foreach ($n in "blue", "red", "grey", "blue") {
  $t = [Diagnostics.Stopwatch]::StartNew()
  [Paper]::Set("$env:SKEW_HOME\$n.png")
  $null = Wait 10 { (Kind-Of (Accent)) -eq $n }; $ms = $t.ElapsedMilliseconds
  Check "${n}: the dock says $(Accent) after $ms ms" ((Kind-Of (Accent)) -eq $n)
  $null = Wait 6 { (Of-Window $h) -eq $n }
  Check "${n}: the open window is $(Of-Window $h)" ((Of-Window $h) -eq $n)
  $null = Wait 6 { (Of-Widgets) -eq $n }
  Check "${n}: the widgets are $(Of-Widgets)" ((Of-Widgets) -eq $n)
  Shot "1-$n"
}
$null = $studio.CloseMainWindow(); if (-not $studio.WaitForExit(5000)) { $studio.Kill() }

Say "Widgets that are clicked"
$r = Ask
# $x and $y: how far into it, 0 to 1.
function Press($kind, $x, $y) {
  if ($r -notmatch "widget Some\($kind\) at (-?\d+),(-?\d+) size (\d+)x(\d+)") { Say "      no $kind"; return }
  $at = ([int]$Matches[1] + [int]([int]$Matches[3] * $x)), ([int]$Matches[2] + [int]([int]$Matches[4] * $y))
  # The console of the machine lies over the desktop, and Explorer does not put it away while its taskbar is hidden.
  foreach ($i in 1..4) { if ([Hand]::Under($at[0], $at[1]) -match "SkewWidget") { break }; [Paper]::Aside($at[0], $at[1]); Start-Sleep 1 }
  Say "      on ${kind}: $([Hand]::Under($at[0], $at[1]))"
  [Hand]::Click($at[0], $at[1])
}
Set-Clipboard "before"
Press "Colours" 0.5 0.4; $null = Wait 3 { (Get-Clipboard -Raw) -match "^#[0-9a-f]{6}" }
Check "a click on a colour copies it: $(Get-Clipboard -Raw)" ((Get-Clipboard -Raw) -match "^#[0-9a-f]{6}")
# The left one of the two buttons at the right.
Press "Stopwatch" 0.67 0.5; Start-Sleep 3; Shot "2-stopwatch"
$a = if ((Ask) -match "watch (\d+)") { [int]$Matches[1] } else { -1 }
Check "the stopwatch runs after a click: $a s" ($a -ge 2)
Press "Stopwatch" 0.67 0.5; Start-Sleep 1
$a = if ((Ask) -match "watch (\d+)") { [int]$Matches[1] }; Start-Sleep 2; $b = if ((Ask) -match "watch (\d+)") { [int]$Matches[1] }
Check "another click stops it: $a s, then $b s" ($null -ne $a -and $a -eq $b)
Press "Search" 0.6 0.5
Check "the search widget opens Start" (There $dock "Search apps, files and the web")
Start-Sleep 1
Check "what is typed goes there: $([Hand]::Front())" ([Hand]::Front() -match "^$dock ")
[Windows.Forms.SendKeys]::SendWait("notepad"); Start-Sleep 2; Shot "3-search"
Check "and finds something" (There $dock "*Notepad*")
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1

Start-Process $Exe "--quit" -Wait
$null = Wait 10 { (Parts ".").Count -eq 0 }
Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
