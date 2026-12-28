# Compares how much memory Skew says is in use with what the Task Manager of Windows says at the same moment.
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
$null = [Hand]::Size(1920, 1080); Start-Sleep 2
[Hand]::Real()

# The numbers of Windows, in GB as everybody counts them here: 1024 MB each.
function Numbers {
  $os = Get-CimInstance Win32_PerfRawData_PerfOS_Memory; $c = Get-CimInstance Win32_ComputerSystem
  $g = { param($b) [math]::Round($b / 1GB, 2) }
  $squeezed = (Get-Process "Memory Compression" -ErrorAction SilentlyContinue).WorkingSet64
  [pscustomobject]@{ Total = & $g $c.TotalPhysicalMemory; Available = & $g $os.AvailableBytes; Modified = & $g $os.ModifiedPageListBytes; Free = & $g $os.FreeAndZeroPageListBytes; Compressed = & $g $squeezed
    Used = & $g ($c.TotalPhysicalMemory - $os.AvailableBytes); UsedNotModified = & $g ($c.TotalPhysicalMemory - $os.AvailableBytes - $os.ModifiedPageListBytes) }
}
function Texts($id) { @(Things $id | ForEach-Object { try { $_.Current.Name } catch { } } | Where-Object { $_ }) }

# Something written to a file that is still open lies in memory for a while and belongs to nobody. It is what tells the
# two ways to count apart.
$f = Join-Path ([IO.Path]::GetTempPath()) "skew-memory.bin"
Say "Windows: $(Numbers | ConvertTo-Json -Compress)"
Start-Process taskmgr.exe; Start-Sleep 6
$tm = (Get-Process Taskmgr | Select-Object -First 1).Id
if (There $tm "Performance" 5) { $null = Point $tm "Performance"; Start-Sleep 2; $null = Point $tm "Memory*"; Start-Sleep 3 }
$mine = Start-Process $Exe "--tasks" -PassThru; Start-Sleep 6
foreach ($round in 1..6) {
  if ($round -eq 3) {
    $s = [IO.File]::Open($f, "Create", "ReadWrite", "ReadWrite"); $b = New-Object byte[] 64MB; (New-Object Random).NextBytes($b)
    $map = [IO.MemoryMappedFiles.MemoryMappedFile]::CreateFromFile($s, $null, 1200MB, "ReadWrite", "None", $false)
    $v = $map.CreateViewStream(); foreach ($i in 1..18) { $v.Write($b, 0, $b.Length) }; $v.Dispose()
  }
  $n = Numbers; $theirs = Texts $tm; $ours = Texts $mine.Id
  $line = @($theirs | Where-Object { $_ -match "\d[.,]\d+ ?/ ?\d+[.,]\d+ GB" })
  Say "Windows: $($n | ConvertTo-Json -Compress)"
  if ($round -eq 1) { Say "      Task Manager says: $(($theirs | Where-Object { $_ -match 'GB|%' } | Select-Object -Unique -First 40) -join ' | ')"; Say "      Skew says: $(($ours | Where-Object { $_ -match 'GB|%' } | Select-Object -Unique -First 30) -join ' | ')" }
  else { Say "      Task Manager: $($line -join ' | ')"; Say "      Skew: $(($ours | Where-Object { $_ -match 'GB' } | Select-Object -Unique -First 6) -join ' | ')" }
  Start-Sleep 2
}
Shot "both"
if ($map) { $map.Dispose(); $s.Dispose() }
Remove-Item $f -ErrorAction SilentlyContinue
Stop-Process -Id $tm, $mine.Id -Force -ErrorAction SilentlyContinue
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
