# What a window and the dock take, by how many libraries they look at ahead.
param([string]$Bin)
$env:SKEW_TEST = "1"; $env:SKEW_HOME = "$env:TEMP\skew-memory"
$film = (Resolve-Path crates\video\tests\valley.mp4).Path; $picture = (Get-ChildItem docs\images\*.jpg)[0].FullName
foreach ($round in 1, 2) { foreach ($n in 0, 2, 9) { $env:SKEW_TOUCH = $n
  foreach ($w in @("video", $film), @("view", $picture), @("skew", $null)) {
    $p = if ($w[1]) { Start-Process "$Bin\$($w[0]).exe" "`"$($w[1])`"" -PassThru } else { Start-Process "$Bin\skew.exe" -PassThru }
    foreach ($s in 5, 15) {
      Start-Sleep $s; $p.Refresh()
      $own = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate / 1MB; $all = $p.WorkingSet64 / 1MB
      "MEMORY round $round, touched $n, {0,-5} after {1,2} s: working set {2:n1} MB, private {3:n1}, shared {4:n1}; private bytes {5:n1}" -f $w[0], $s, $all, $own, ($all - $own), ($p.PrivateMemorySize64 / 1MB)
    }
    $p.Kill(); $p.WaitForExit(); Get-Process skew -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
  } } }
