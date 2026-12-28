# After a release: does a Skew that is installed get the file explorer that belongs to it, and does an older one update itself?
#   pwsh scripts/update-test.ps1 -Setup Skew-Setup.exe -Files skewfiles.exe -Version 0.1.3 -Out shots
# -Setup is the setup to begin with. Without -Older it is the one of -Version, and only the explorer is taken away.
# Meant for a build machine: it installs Skew and removes it with its settings.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Files, [Parameter(Mandatory)][string]$Version, [switch]$Older, [string]$Out = "update-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Setup = (Resolve-Path $Setup).Path; $want = (Get-FileHash (Resolve-Path $Files).Path).Hash
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$there = "$env:LOCALAPPDATA\Programs\Skew"; $exe = "$there\skew.exe"; $explorer = "$there\skewfiles.exe"; $data = "$env:LOCALAPPDATA\Skew"
New-Item -ItemType Directory -Force "$data\profiles\main" | Out-Null
Set-Content "$data\profiles\main\config.toml" "[general]`nwelcomed = true"
function Said { (& $exe --version | Out-String).Trim() }
function Dock { Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId }

[Hand]::Real()
Start-Process $Setup "/S" -Wait
Say "installed: $(Said)"
if (-not $Older) { Remove-Item $explorer }
Check "there is no file explorer yet" ((Test-Path $exe) -and -not (Test-Path $explorer))
Start-Process $exe
Check "it runs" (Wait 40 { (Parts "--watch").Count -gt 0 }); Start-Sleep 8

if ($Older) {
  $dock = Dock
  $null = Point $dock "Quick settings*" "Right"; $null = Point $dock "Settings"; $null = Point $dock "About"; Shot "1-about"
  $null = Point $dock "Look for a new one*"
  $found = Wait 40 { There $dock "See what is new*" 1 }
  Check "it finds the new version" $found; Shot "2-found"
  $null = Point $dock "See what is new*"; Start-Sleep 1; Shot "3-news"
  Check "it is told to update" (Point $dock "Update now*")
  Check "the program is the new one" (Wait 120 { try { (Said) -eq "Skew $Version" } catch { $false } })
  Check "and it runs" (Wait 40 { $d = Dock; $d -and $d -ne $dock }); Start-Sleep 5; Shot "4-updated"
}
# It waits for a quiet moment first.
Check "the file explorer comes by itself" (Wait 240 { Test-Path $explorer })
Check "      and is the right one" ((Get-FileHash $explorer).Hash -eq $want)
Start-Process $exe "--files"
Check "Skew opens it" (Wait 30 { @(Get-Process skewfiles -ErrorAction SilentlyContinue).Count -gt 0 }); Start-Sleep 5; Shot "5-explorer"
Start-Process $exe "--uninstall", "--quiet", "--purge" -Wait
Check "it can be removed" (Wait 90 { -not (Test-Path $explorer) -and -not (Test-Path $exe) })
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
