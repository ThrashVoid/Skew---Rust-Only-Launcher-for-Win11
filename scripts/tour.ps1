# Takes a picture of everything Skew can show, at 125 percent, for whoever looks for what is out of line or not sharp.
#   pwsh scripts/tour.ps1 -Exe target\release\skew.exe -Out shots
# It changes the size of the screen, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "tour", [int]$Scale = 125)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$null = [Hand]::Size(1920, 1080); Start-Sleep 2; $null = [Hand]::Scale($Scale); Start-Sleep 4
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-tour"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
$config = "$env:SKEW_HOME\profiles\main\config.toml"
Set-Content $config "[general]`nwelcomed = true`nupdates = false"
$dir = Join-Path ([IO.Path]::GetTempPath()) "skew tour"
New-Item -ItemType Directory -Force "$dir\Letters", "$dir\Music" | Out-Null
foreach ($n in "budget.xlsx", "notes from Tuesday.txt", "report.pdf") { [IO.File]::WriteAllText("$dir\$n", "x" * 3000) }
$i = New-Object Drawing.Bitmap 1200, 800; $g = [Drawing.Graphics]::FromImage($i); $g.Clear([Drawing.Color]::SteelBlue); $g.Dispose(); $i.Save("$dir\blue.png"); $i.Dispose()

[Hand]::Real()
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 6
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
$script:n = 10
function Look($name) { Start-Sleep -Milliseconds 700; Shot "$($script:n++)-$name" }
Look "dock"
Say "      on it: $(Names $dock)"
$null = Point $dock "Start"; Look "start"
[Windows.Forms.SendKeys]::SendWait("not"); Look "search"
[Windows.Forms.SendKeys]::SendWait("{ESC}{ESC}"); Start-Sleep 1
$null = Point $dock "Quick settings*"; Look "quick"
foreach ($t in "Sound", "Wi-Fi", "Bluetooth", "Power") { if (There $dock $t 0) { $null = Point $dock $t; Look "quick-$t" } }
$null = Point $dock "Quick settings*"
$null = Point $dock "Start" "Right"; Look "menu"; [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
$null = Point $dock "Quick settings*" "Right"; $null = Point $dock "Settings"; Look "settings-General"
foreach ($t in "Appearance", "Bar", "Home panel", "Start and search", "Notifications", "Shortcuts", "VoidPad", "AI limits", "Weather and accounts", "Privacy", "About") { $null = Point $dock $t; [Hand]::Away(); Look "settings-$t" }
$null = Point $dock "Close"
foreach ($t in "Home*", "Skew*") { if (There $dock $t 0) { $null = Point $dock $t; Look "pill"; [Windows.Forms.SendKeys]::SendWait("{ESC}"); break } }

function App($name, $words, $then) {
  $p = Start-Process $Exe $words -PassThru; $h = Window $p.Id; Start-Sleep 3; [Hand]::Away(); Look $name
  foreach ($t in $then) { $null = Point $p.Id $t; [Hand]::Away(); Look "$name-$t" }
  if (-not $p.HasExited) { $p.Kill() }
}
Start-Process $Exe "--files", "`"$dir`""; $h = Explorer; Start-Sleep 3; [Hand]::Away(); Look "files"
At $h 294 242; [Hand]::Away(); Look "files-chosen"; $null = [Hand]::Caption($h, 20); Start-Sleep 1
App "tasks" @("--tasks") @("Background")
App "view" @("--view", "`"$dir\blue.png`"") @()
App "video" @("--video") @()
App "debloat" @("--debloat") @("Remove apps", "Undo")
App "wallpaper" @("--wallpaper") @("Widgets")
Start-Process $Exe "--quit" -Wait

# And those that cannot be opened here, painted from an example.
foreach ($v in "home", "quick", "wifi", "bluetooth", "sound", "weather", "clips", "switcher", "market", "update", "welcome", "lyrics", "menu") {
  & $Exe --render $v "$Out\80-$v.png" dark scale=1.25 2>&1 | Write-Host
}
Say "all good"
