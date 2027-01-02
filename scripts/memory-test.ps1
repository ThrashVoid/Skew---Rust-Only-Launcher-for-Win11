# Compares what Skew says about memory with what the Task Manager of Windows says at the same moment: how much is in use on
# the dock, in its panel and in Skew's own task manager, and how much each program takes.
#   pwsh scripts/memory-test.ps1 -Exe target\release\skew.exe -Out shots
# It opens and closes the Task Manager, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "memory-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-memory-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndesign = `"classic`""
$null = [Hand]::Size(1920, 1080); Start-Sleep 2

function Texts($id) { @(Things $id | ForEach-Object { try { $_.Current.Name } catch { } } | Where-Object { $_ }) }
function Number($s) { [double]::Parse($s, [Globalization.CultureInfo]::InvariantCulture) }
# "9.1 GB" or "812 MB", in GB.
function InUse($texts, $like) {
  foreach ($t in $texts) { if ($t -match $like -and $t -match "(\d+(\.\d+)?) (GB|MB)") { return (Number $Matches[1]) / $(if ($Matches[3] -eq "MB") { 1024 } else { 1 }) } }
}

# The Task Manager of Windows has to be there before Skew, whose switch would open its own.
Start-Process taskmgr.exe; Start-Sleep 6
$tm = (Get-Process Taskmgr | Select-Object -First 1).Id
if (There $tm "Performance" 5) { $null = Point $tm "Performance"; Start-Sleep 2; $null = Point $tm "Memory*"; Start-Sleep 3 }
[Hand]::Real()
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 8
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
$mine = Start-Process $Exe "--tasks" -PassThru; Start-Sleep 8
Say "      on the dock: $(Names $dock)"
Say "      in the task manager: $(Names $mine.Id)"

# A program that asks for a lot and uses little, and one that uses it.
$eater = Start-Process pwsh "-NoProfile", "-Command", "`$b = New-Object byte[] 1500MB; for (`$i = 0; `$i -lt `$b.Length; `$i += 4096) { `$b[`$i] = 1 }; Start-Sleep 600" -PassThru -WindowStyle Hidden
foreach ($round in 1..4) {
  # While something big starts or ends, Windows' own two numbers differ too, and nothing can be compared.
  foreach ($try in 1..6) {
    Start-Sleep 5
    $windows = @(Texts $tm | Where-Object { $_ -match "^(\d+\.\d+)/(\d+\.\d+) GB" })[0]
    $seen = if ($windows -match "^(\d+\.\d+)/") { Number $Matches[1] }
    $os = Get-CimInstance Win32_PerfRawData_PerfOS_Memory; $whole = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    $counted = ($whole - $os.AvailableBytes) / 1GB
    $d = InUse (Texts $dock) "^Memory|%, "; $t = InUse (Texts $mine.Id) "^Memory, "
    if (-not $seen -or [math]::Abs($counted - $seen) -le 0.21) { break }
    Say "      memory is moving: Windows shows $windows and counts $([math]::Round($counted, 2))"
  }
  Say ("      Windows: {0}, counted {1:0.00}; the dock: {2}; the task manager: {3}" -f $windows, $counted, $d, $t)
  if (-not $seen) { $seen = $counted }
  # Both write one digit after the point and look at moments of their own.
  Check "the dock agrees with Windows ($round)" ($d -and [math]::Abs($d - $seen) -le 0.21)
  Check "the task manager agrees with Windows ($round)" ($t -and [math]::Abs($t - $seen) -le 0.21)
}
Shot "1-both"

# Program by program, against the counter that the Task Manager of Windows shows as well.
Start-Process $Exe "--tasks", "--list", "`"$env:TEMP\skew-list.txt`"" -Wait
$theirs = @{}; foreach ($p in Get-CimInstance Win32_PerfRawData_PerfProc_Process) { $theirs[[int]$p.IDProcess] = $p.WorkingSetPrivate / 1MB }
$off = 0; $n = 0; $sum = 0; $most = 0
foreach ($l in Get-Content "$env:TEMP\skew-list.txt") {
  $f = $l -split "`t"; $id = [int]$f[0]; if ($id -le 4 -or -not $theirs.ContainsKey($id)) { continue }
  $a = [double]$f[4] / 1MB; $n++; $d = [math]::Abs($a - $theirs[$id]); $sum += $d; $most = [math]::Max($most, $d)
  if ($d -gt 25 -and $d -gt 0.15 * $theirs[$id]) { $off++; Say ("      {0}: Skew {1:0} MB, Windows {2:0} MB" -f $f[2], $a, $theirs[$id]) }
}
Say ("      {0} programs, together {1:0} MB apart, at most {2:0} MB" -f $n, $sum, $most)
# Programs keep working while they are measured, so one or two may differ.
Check "each program agrees with Windows" ($n -gt 40 -and $off -le 2)

$null = Point $dock "Memory*"; Start-Sleep 5
Say "      in the panel: $(Names $dock)"
Shot "2-panel"
Stop-Process -Id $eater.Id, $mine.Id, $tm -Force -ErrorAction SilentlyContinue
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
Start-Process $Exe "--quit" -Wait
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
