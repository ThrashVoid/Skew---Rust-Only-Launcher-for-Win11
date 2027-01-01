# Runs SkewPlay's own picture behind the icons, with the SkewPlay that is installed: that it comes while a song plays and
# goes with it, lets every click through to the desktop, rests when nobody can see it, and leaves nothing running.
# It restarts Explorer and covers the screen, so it is meant for a build machine. The helpers are those of wallpaper-test.ps1.
#   pwsh scripts/song-test.ps1 -Exe target\fast\examples\desktop.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "song-test")
$text = Get-Content "$PSScriptRoot\wallpaper-test.ps1" -Raw
$from = $text.IndexOf('$ErrorActionPreference'); $to = $text.IndexOf('$before = Points')
. ([scriptblock]::Create($text.Substring($from, $to - $from).Replace('$PSScriptRoot', $PSScriptRoot)))

$notes = "$env:LOCALAPPDATA\NIGTUBE-Rust"; New-Item -ItemType Directory -Force $notes | Out-Null
function Song($playing, $at = 0) {
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() / 1000 + $at
  $o = [ordered]@{ version = 1; id = "file:none.wav"; title = "The song"; artist = "Someone"; image = ""; playing = $playing; position = 10.0; at = $now; duration = 600.0; speed = 1.0; lyricsOffset = 0.0 }
  [IO.File]::WriteAllText("$notes\now.json", ($o | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
}
function Guest { if ((Ask).text -match "(?m)^guest (.*)") { $Matches[1].Trim() } }
function Up($seconds) { Until { (Guest) -match "alpha 255 seen true" } $seconds }
function Theirs { @(Get-Process SkewPlay -ErrorAction SilentlyContinue).Count }
$song = "song = true`n" + $few
Remove-Item "$notes\now.json" -ErrorAction SilentlyContinue

Say "Nothing plays"
Settings "scene:ridges" $song; Begin
$null = Until { (Ask).frames -gt 3 } 20; Start-Sleep 3
Check "the wallpaper is there" (Ask).stands
Check "SkewPlay is not started" ((Theirs) -eq 0)
$plain = Points; Shot "0-plain"

Say "A song plays"
Song $true
$ms = Up (40 * $slow); Say "      after $ms ms: $(Guest)"
Check "its picture comes" ($null -ne $ms)
$ms = Until { (Apart $plain (Points)) -gt 8 } (20 * $slow); Say "      on the screen after $ms ms more"
Start-Sleep 2; $r = Ask; Say ($r.text -split "`n" -match "^order|^guest|^stands|^wall" -join "`n"); Shot "1-song"
$with = Points; Check ("the screen shows it, {0:n0} apart from before" -f (Apart $plain $with)) ((Apart $plain $with) -gt 8)
Check "it is not just black" (($with | Measure-Object -Maximum).Maximum -gt 60)
Check "the order of the windows is right" $r.stands
Check "the wallpaper below stands still" ($r.pace -eq "Still")
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
[Sys]::Click([int]($b.Width * 0.5), [int]($b.Height * 0.55)); Check "a click goes to the desktop, not to it: $([Sys]::Under())" ([Sys]::Under() -eq "SysListView32")
Check "the click did not end it" ((Guest) -match "^pid")
$q = Get-Process SkewPlay -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $q) { if (Test-Path "$notes\crash.log") { Get-Content "$notes\crash.log" -Tail 30 | Write-Host }; Say "      $(Guest)"; throw "SkewPlay is not there" }
function Cost($seconds) { $q.Refresh(); $a = $q.TotalProcessorTime.TotalMilliseconds; Start-Sleep $seconds; $q.Refresh(); ($q.TotalProcessorTime.TotalMilliseconds - $a) / $seconds / 10 }
Say ("      SkewPlay's copy: {0:n0} MB, {1:n0} % of one core, all drawn by the processor here" -f ($q.PrivateMemorySize64 / 1MB), (Cost 5))

Say "When a window covers it"
$cover = Cover; $null = Until { (Ask).pace -eq "Still" -and (Guest) -match "seen false" } 20; Start-Sleep 2
$c = Cost 8; Check ("it rests: {0:n1} % of one core" -f $c) ($c -lt 4 * $slow)
$cover.Kill(); $ms = Up 15
Check "and is back at once, $ms ms" ($null -ne $ms)
$cover = Cover; $ms = Until { (Theirs) -eq 0 } 90
Check "after a minute it gives its memory back" ($null -ne $ms)
$cover.Kill(); $ms = Up (40 * $slow)
Check "and comes again, $ms ms" ($null -ne $ms); Shot "2-again"

Say "With a new Explorer"
Stop-Process -Name explorer -Force; Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
$null = Back 60; $ms = Up (60 * $slow); Say "      $(Guest)"
Check "it comes back, $ms ms" ($null -ne $ms)
Check "only one of it runs" ((Theirs) -eq 1); Shot "3-explorer"

Say "The song is over"
Song $true -1000; $ms = Until { (Theirs) -eq 0 } 30
Check "it ends, $ms ms" ($null -ne $ms)
$ms = Until { (Ask).pace -eq "Go" } 10; $a = (Ask).frames; Start-Sleep 1
Check "the wallpaper moves again" ((Ask).frames -gt $a); Shot "4-over"
Start-Sleep 5; Check "it is not started again" ((Theirs) -eq 0)

Say "Switched off, and at the end"
Song $true; $ms = Up (40 * $slow); Check "another song, $ms ms" ($null -ne $ms)
Settings "scene:ridges" $few; Change
Check "off means off" ($null -ne (Until { (Theirs) -eq 0 } 10))
Settings "scene:ridges" $song; Change; $null = Up (40 * $slow)
Check "on again" ((Theirs) -eq 1)
$p.Kill(); Check "it ends even when Skew is killed" ($null -ne (Until { (Theirs) -eq 0 } 10))
Say ""
if ($failed) { Say "$($failed.Count) failed: $($failed -join ', ')"; exit 1 }
Say "All fine."
