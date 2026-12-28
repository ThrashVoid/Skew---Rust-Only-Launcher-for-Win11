# Does an installed Skew update itself with the setup of a newer version, and bring the file explorer along?
#   pwsh scripts/update-test.ps1 -Setup Skew-Setup.exe -Files skewfiles.exe -Version 0.1.3 -Out shots [-Real]
# The older one is the same program with a lower number written into it. Without -Real this computer plays GitHub, so that it
# can be tried before anything is published. The first download arrives broken then, and must change nothing.
# Meant for a build machine: it installs Skew, removes it with its settings, and trusts a certificate of its own.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Files, [Parameter(Mandatory)][string]$Version, [switch]$Real, [string]$Out = "update-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Setup = (Resolve-Path $Setup).Path; $want = (Get-FileHash (Resolve-Path $Files).Path).Hash
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$there = "$env:LOCALAPPDATA\Programs\Skew"; $exe = "$there\skew.exe"; $explorer = "$there\skewfiles.exe"; $data = "$env:LOCALAPPDATA\Skew"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Skew"
New-Item -ItemType Directory -Force "$data\profiles\main" | Out-Null
Set-Content "$data\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
function Said { (& $exe --version | Out-String).Trim() }
function Dock { Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId }
function Hash($f) { if (Test-Path $f) { (Get-FileHash $f).Hash } }

[Hand]::Real()
Start-Process $Setup "/S" -Wait
Check "installed: $(Said)" ((Said) -eq "Skew $Version")
$new = Hash $exe; $size = (Get-Item $explorer).Length
# Every digit a 0: it stays as long as it was.
$old = $Version -replace "\d", "0"
$latin = [Text.Encoding]::GetEncoding(28591)
[IO.File]::WriteAllBytes($exe, $latin.GetBytes($latin.GetString([IO.File]::ReadAllBytes($exe)).Replace($Version, $old)))
$to = [IO.File]::Open($explorer, "Append"); $to.WriteByte(0); $to.Close()
Check "now it is an older one: $(Said)" ((Said) -eq "Skew $old" -and (Hash $explorer) -ne $want)

$github = $null; $hosts = "$env:SystemRoot\System32\drivers\etc\hosts"; $before = [IO.File]::ReadAllText($hosts)
try {
  if (-not $Real) {
    $github = Start-Process pwsh "-NoProfile", "-File", "`"$PSScriptRoot\play-github.ps1`"", "-Setup", "`"$Setup`"", "-Version", $Version, "-Log", "`"$Out\github.txt`"" -PassThru -WindowStyle Hidden
    $null = Wait 60 { (Test-Path "$Out\github.txt") -and (Get-Content "$Out\github.txt" -Raw) -match "ready" }
    [IO.File]::WriteAllText($hosts, "$before`r`n127.0.0.1 api.github.com`r`n127.0.0.1 github.com`r`n")
    ipconfig /flushdns | Out-Null
    Check "this computer plays GitHub" ((Invoke-RestMethod "https://api.github.com/repos/ThrashVoid/Skew---Rust-Only-Launcher-for-Win11/releases/latest").tag_name -eq "v$Version")
  }
  Start-Process $exe
  Check "it runs" (Wait 40 { (Parts "--watch").Count -gt 0 }); Start-Sleep 8
  Start-Process $exe "--files"
  Check "and so does its file explorer" (Wait 30 { @(Get-Process skewfiles -ErrorAction SilentlyContinue).Count -gt 0 }); Start-Sleep 3
  Get-Process skewfiles | ForEach-Object { $null = $_.CloseMainWindow() }

  $dock = Dock
  $null = Point $dock "Quick settings*" "Right"; $null = Point $dock "Settings"; $null = Point $dock "About"; Shot "1-about"
  $null = Point $dock "Look for a new one*"
  Check "it finds the new version" (Wait 40 { There $dock "See what is new*" 1 }); Shot "2-found"
  $null = Point $dock "See what is new*"; Start-Sleep 1; Shot "3-news"
  Check "it is told to update" (Point $dock "Update now*")
  if (-not $Real) {
    Check "what arrives broken is not taken" (Wait 120 { There $dock "Try again*" 1 }); Shot "4-broken"
    Check "      and changes nothing" ((Said) -eq "Skew $old" -and (Dock) -eq $dock -and -not (Test-Path "$there\skew.update"))
    Check "it is told to try again" (Point $dock "Try again*")
  }
  # Reading a file keeps Skew from replacing it, so nothing is read before it has happened.
  Check "another one runs" (Wait 180 { $d = Dock; $d -and $d -ne $dock }); Start-Sleep 5; Shot "5-updated"
  Check "and it is the new one" ((Hash $exe) -eq $new)
  Check "the file explorer is the new one a little later" ((Wait 330 { (Get-Item $explorer -ErrorAction SilentlyContinue).Length -eq $size }) -and (Hash $explorer) -eq $want)
  if (Test-Path "$data\update.txt") { Say "      what stood in the way: $(Get-Content "$data\update.txt" -Raw)" }
  if ((Hash $explorer) -ne $want) { Get-ChildItem $there -Recurse | ForEach-Object { Say "      $($_.FullName) $($_.Length)" }; Get-Process skewfiles, skew -ErrorAction SilentlyContinue | ForEach-Object { Say "      runs: $($_.Path) since $($_.StartTime.ToString('T'))" } }
  Check "nothing is left of the update" (Wait 20 { @(Get-ChildItem $there).Count -eq 3 })
  Say "      there: $((Get-ChildItem $there).Name -join ', ')"
  Check "Windows knows the new version" (Wait 10 { (Get-ItemProperty $key).DisplayVersion -eq $Version })
  Start-Process $exe "--files"
  Check "Skew opens the file explorer" (Wait 30 { @(Get-Process skewfiles -ErrorAction SilentlyContinue).Count -gt 0 }); Start-Sleep 5; Shot "6-explorer"
  Start-Process $exe "--uninstall", "--quiet", "--purge" -Wait
  Check "it can be removed" (Wait 90 { -not (Test-Path $there) })
} finally {
  [IO.File]::WriteAllText($hosts, $before)
  if ($github) { Stop-Process -Id $github.Id -Force -ErrorAction SilentlyContinue }
}
if (Test-Path "$Out\github.txt") { Get-Content "$Out\github.txt" | ForEach-Object { Say "      $_" } }
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
