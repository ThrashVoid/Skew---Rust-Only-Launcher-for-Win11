# Plays a song and looks whether the dock shows it as it should: every way to the home panel leads to the same place, the
# panel grows out of the pill, and the progress is a wave that moves, and lies flat while the song is stopped.
#   pwsh scripts/music-test.ps1 -Exe target\release\skew.exe -Out shots
# Needs player.exe next to skew.exe (cargo build -p skew-platform --example player).
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "music-test", [int]$Scale = 125)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$null = [Hand]::Size(1920, 1080); Start-Sleep 2; $null = [Hand]::Scale($Scale); Start-Sleep 4
[Hand]::Animations()
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-music-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndesign = `"classic`"`ntheme = `"dark`""
# A cover like the one of a red record.
$cover = "$env:SKEW_HOME\cover.png"
$i = New-Object Drawing.Bitmap 300, 300; $g = [Drawing.Graphics]::FromImage($i); $g.Clear([Drawing.Color]::FromArgb(120, 14, 22)); $g.FillEllipse([Drawing.Brushes]::Crimson, 60, 60, 180, 180); $g.Dispose(); $i.Save($cover); $i.Dispose()
$player = Start-Process (Join-Path (Split-Path $Exe) "player.exe") "`"Red record`"", "Somebody", "400", "`"$cover`"" -PassThru -WindowStyle Hidden -RedirectStandardOutput "$env:TEMP\skew-player.txt" -RedirectStandardError "$env:TEMP\skew-player-error.txt"
Start-Sleep 3
Check "a player plays" (-not $player.HasExited)

[Hand]::Real()
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 8
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
Say "      on the dock: $(Names $dock)"
function Box($name) {
  foreach ($e in Things $dock) { try { $r = $e.Current.BoundingRectangle; if ($e.Current.Name -like $name -and $r.Width -gt 0) { return $r } } catch { } }
}
function Part($r, $name) {
  $i = New-Object Drawing.Bitmap ([int]$r.Width), ([int]$r.Height); $g = [Drawing.Graphics]::FromImage($i)
  $g.CopyFromScreen([int]$r.X, [int]$r.Y, 0, 0, $i.Size); $g.Dispose(); if ($name) { $i.Save("$Out\$name.png") }; $i
}
function Unlike($a, $b) { $n = 0; foreach ($x in 0..($a.Width - 1)) { foreach ($y in 0..($a.Height - 1)) { if ([math]::Abs($a.GetPixel($x, $y).GetBrightness() - $b.GetPixel($x, $y).GetBrightness()) -gt 0.06) { $n++ } } }; $n }

$clock = @(Things $dock | ForEach-Object { try { $_.Current.Name } catch { } } | Where-Object { $_ -match "\d:\d\d" })[0]
$song = @(Things $dock | ForEach-Object { try { $_.Current.Name } catch { } } | Where-Object { $_ -match "Red record" })[0]
Say "      the clock is '$clock', the song is '$song'"
Shot "1-dock"
$middle = (Box $song); $middle = $middle.X + $middle.Width / 2
$null = Point $dock $clock; Start-Sleep 2; [Hand]::Away(); Start-Sleep 1
$one = Box "Position"; Shot "2-by-the-clock"
Check "the clock opens it" ($null -ne $one)
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 2
$at = Where-Is $dock $song; [Hand]::Click($at[0], $at[1])
# On its way, as fast as pictures can be taken.
$screen = [Drawing.Rectangle]::new(460, 300, 1000, 780)
$way = foreach ($n in 1..10) { Part $screen }
Start-Sleep 2
$n = 0; foreach ($i in $way) { $n++; if ($n % 2) { $i.Save("$Out\3-way-$n.png") } }
$two = Box "Position"; [Hand]::Away(); Start-Sleep 1; Shot "4-by-the-song"
Check "both open it in the same place" ($one -and $two -and [math]::Abs($one.X - $two.X) -lt 2 -and [math]::Abs($one.Y - $two.Y) -lt 2)
$left = Box "Settings"; Say "      the song was around $middle, the slider lies at $($two.X) to $($two.X + $two.Width)"

$bar = [Drawing.Rectangle]::new([int]$two.X, [int]$two.Y - 4, [int]$two.Width, [int]$two.Height + 8)
$null = Point $dock "Position"; [Hand]::Away(); Start-Sleep 2
Check "a click on the line goes there" ((Get-Content "$env:TEMP\skew-player.txt" -Raw) -match "asked to go to 1[89]\d|asked to go to 20\d")
$a = Part $bar "5-wave"; Start-Sleep -Milliseconds 400; $b = Part $bar "5-wave-later"
$moved = Unlike $a $b; Say "      points that changed: $moved"
Check "the wave moves" ($moved -gt 60)
$null = Point $dock "Pause"; [Hand]::Away(); Start-Sleep 2
$a = Part $bar "6-flat"; Start-Sleep -Milliseconds 1200; $b = Part $bar
$moved = Unlike $a $b; Say "      points that changed while it is stopped: $moved"
Check "and rests when the song does" ($moved -eq 0)
$null = Point $dock "Play"; [Hand]::Away(); Start-Sleep 2
$a = Part $bar; Start-Sleep -Milliseconds 400; Check "and moves again" ((Unlike $a (Part $bar)) -gt 60)
Shot "7-again"
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
Start-Process $Exe "--quit" -Wait
Get-Content "$env:TEMP\skew-player.txt", "$env:TEMP\skew-player-error.txt" | ForEach-Object { Say "      the player: $_" }
Stop-Process -Id $player.Id -Force -ErrorAction SilentlyContinue
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
