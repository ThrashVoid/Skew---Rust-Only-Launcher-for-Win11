# Clicks every switch in the settings with the real pointer, on and off again, and looks whether it moves and whether Start
# follows the switches that are about it.
#   pwsh scripts/switches-test.ps1 -Exe target\release\skew.exe -Out shots
# It changes the list of recent files of whoever runs it, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "switches-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-switches-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
$config = "$env:SKEW_HOME\profiles\main\config.toml"
Set-Content $config "[general]`nwelcomed = true`nupdates = false`n[look]`ndesign = `"classic`""

# A file, and after it more folders than Start used to look at.
$track = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"
Set-ItemProperty $track Start_TrackDocs 1 -Type DWord
$dir = Join-Path ([IO.Path]::GetTempPath()) "skew recent"
New-Item -ItemType Directory -Force $dir | Out-Null
[IO.File]::WriteAllText("$dir\a recent file.txt", "x")
# What Windows itself would write there, but at once and in this order.
$links = "$env:APPDATA\Microsoft\Windows\Recent"; $null = New-Item -ItemType Directory -Force $links
$wsh = New-Object -ComObject WScript.Shell; $now = Get-Date
function Note($name, $ago) { $l = $wsh.CreateShortcut("$links\$name.lnk"); $l.TargetPath = "$dir\$name"; $l.Save(); (Get-Item "$links\$name.lnk").LastWriteTime = $now.AddSeconds(-$ago) }
Note "a recent file.txt" 60
foreach ($i in 1..30) { $null = New-Item -ItemType Directory -Force "$dir\folder $i"; Note "folder $i" $i }

[Hand]::Real()
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 6
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
function Settings($page) {
  if (-not (There $dock "Appearance" 0)) { $null = Point $dock "Quick settings*" "Right"; $null = Point $dock "Settings" }
  $null = Point $dock $page
}
$toggle = [Windows.Automation.TogglePattern]::Pattern
# The switches that can be seen now: name, state, and the middle.
function Switches {
  foreach ($e in Things $dock) {
    try {
      if ($e.Current.ControlType -ne [Windows.Automation.ControlType]::CheckBox -or $e.Current.IsOffscreen) { continue }
      $r = $e.Current.BoundingRectangle
      if ($r.Height -lt 40) { continue } # cut off at an edge
      [pscustomobject]@{ Name = $e.Current.Name; On = "$($e.GetCurrentPattern($toggle).Current.ToggleState)" -eq "On"; X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2) }
    } catch { }
  }
}
function Is($name) { (Switches | Where-Object Name -eq $name | Select-Object -First 1).On }
function Flip($name) {
  # Some switches make the bars and the page anew, and for a moment there is nothing to be read.
  $s = $null; $t = [Diagnostics.Stopwatch]::StartNew()
  while (-not $s -and $t.Elapsed.TotalSeconds -lt 4) { $s = Switches | Where-Object Name -eq $name | Select-Object -First 1; if (-not $s) { Start-Sleep -Milliseconds 100 } }
  if (-not $s) { Say "      ${name} is not on the page any more"; return $false }
  $front = [Hand]::Front(); $under = [Hand]::Under($s.X, $s.Y)
  [Hand]::Click($s.X, $s.Y)
  $after = [Hand]::Front()
  if (Wait 4 { $now = Is $name; $null -ne $now -and $now -ne $s.On }) { return $true }
  Say "      ${name} at $($s.X), $($s.Y) did not change. Under the pointer $under; in front $front, then $after; now at $((Switches | Where-Object Name -eq $name | Select-Object -First 1).Y)"
  $false
}

Say "Start and search"
function Start-Has($name) {
  $null = Point $dock "Start"; $null = There $dock "Search apps, files and the web"; Start-Sleep 1
  $r = There $dock $name 3; $script:tiles = @(Things $dock).Count
  Shot "start-$script:shots"; $script:shots++; [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1; $r
}
$shots = 0
Check "a recent file is in Start, behind many folders" (Start-Has "a recent file.txt"); $few = $tiles
Settings "Start and search"; Shot "settings-search"
Check "Show recent files turns off" (Flip "Show recent files")
Check "and Start shows none" (-not (Start-Has "a recent file.txt"))
Settings "Start and search"
Check "Show recent files turns on" (Flip "Show recent files")
Check "and Start shows them" (Start-Has "a recent file.txt")
Settings "Start and search"
Check "Show all apps turns on" (Flip "Show all apps")
$null = Start-Has "Files"; $many = $tiles
Say "      things in Start: $few, with all apps $many"
Check "and Start has more apps" ($many -gt $few + 3)
Settings "Start and search"
Check "Apps below the pins turns off" (Flip "Apps below the pins")
$null = Start-Has "Files"
Check "and all apps are still there" ($tiles -gt $few + 3)
Settings "Start and search"
Check "it is kept" (Wait 5 { $c = Get-Content $config -Raw; $c -match "(?m)^everything = true" -and $c -match "(?m)^all_apps = false" })
Check "both turn back" ((Flip "Show all apps") -and (Flip "Apps below the pins"))
Set-ItemProperty $track Start_TrackDocs 0 -Type DWord
$null = Point $dock "General"; Settings "Start and search"
Check "it says when Windows keeps no list" (There $dock "*Windows keeps no list*"); Shot "settings-no-list"
Set-ItemProperty $track Start_TrackDocs 1 -Type DWord

Say "Looking for a setting"
# Whoever just types in the settings is looking for something, on all pages at once.
Settings "General"; [Windows.Forms.SendKeys]::SendWait("recent")
Check "a switch of another page is found" (Wait 5 { $null -ne (Is "Show recent files") }); Shot "settings-found"
Check "and nothing that has to do with something else" ($null -eq (Is "Week starts on Monday"))
Check "it works where it was found" ((Flip "Show recent files") -and (Flip "Show recent files"))
[Windows.Forms.SendKeys]::SendWait("{ESC}")
Check "Escape ends the search and not the settings" (Wait 5 { $null -ne (Is "Week starts on Monday") })
Settings "Appearance"; $null = Point $dock "See-through"
Check "a ready-made look is taken" (Wait 5 { (Get-Content $config -Raw) -match "(?m)^tint = 0\.45" }); Shot "settings-clear"
Settings "Bar"; $null = Point $dock "Left, Alignment"
Check "the dock goes to the left" (Wait 5 { (Get-Content $config -Raw) -match '(?m)^align = "left"' }); Start-Sleep 1; Shot "dock-left"
$null = Point $dock "Middle, Alignment"
Check "and back to the middle" (Wait 5 { (Get-Content $config -Raw) -match '(?m)^align = "middle"' })
Settings "Appearance"; $null = Point $dock "Glass"
Check "the usual look is back" (Wait 5 { (Get-Content $config -Raw) -notmatch "(?m)^tint = 0\.45" })

Say "Every switch"
# These do more than change Skew: Explorer would leave, or the taskbar of Windows come back over the dock.
$not = "Run without Explorer", "Replace the taskbar"
$pages = "General", "Windows", "Appearance", "Bar", "Home panel", "Start and search", "Notifications", "Shortcuts", "Laptop", "VoidPad", "AI limits", "Weather and accounts", "Privacy", "About"
foreach ($page in $pages) {
  Settings $page
  if (-not (There $dock $page 1)) { continue }
  $done = @(); $bad = @()
  foreach ($turn in 1..12) {
    $new = @(Switches | Where-Object { $_.Name -notin $done -and $_.Name -notin $not })
    foreach ($s in $new) {
      $done += $s.Name
      if (-not (Flip $s.Name)) { $bad += "$($s.Name) (stays $($s.On))"; continue }
      if (-not (Flip $s.Name)) { $bad += "$($s.Name) (does not go back)" }
    }
    $was = @(Switches | ForEach-Object { "$($_.Name) $($_.Y)" }) -join "|"
    $c = Where-Is $dock "Close" 1; if (-not $c) { Settings $page; continue }
    [Hand]::Wheel($c[0] - 200, $c[1] + 250, -2)
    # Until the page has come to rest: what is read on the way is somewhere else by the time of the click.
    $before = ""
    foreach ($i in 1..15) { Start-Sleep -Milliseconds 400; $now = @(Switches | ForEach-Object { "$($_.Name) $($_.Y)" }) -join "|"; if ($now -eq $before) { break }; $before = $now }
    if ($was -eq (@(Switches | ForEach-Object { "$($_.Name) $($_.Y)" }) -join "|") -and $turn -gt 3) { break }
  }
  Check "${page}: $($done.Count) switches $(if ($bad) { "- $($bad -join ', ')" })" (-not $bad)
}
Settings "About"; $licenses = Join-Path ([IO.Path]::GetTempPath()) "Skew licenses.txt"; Remove-Item $licenses -ErrorAction SilentlyContinue
$null = Point $dock "*icenses*"
Check "a click opens the licenses" (Wait 10 { Test-Path $licenses }); Start-Sleep 3
Shot "last"
Start-Process $Exe "--quit" -Wait
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
