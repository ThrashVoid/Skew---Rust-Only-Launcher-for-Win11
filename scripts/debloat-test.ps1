# Changes Windows with the debloat tools and takes everything back, on a real Windows. The values are read here with
# PowerShell, not by asking Skew. It is meant for a build machine: what it breaks stays broken.
#   pwsh scripts/debloat-test.ps1 -Exe target\fast\examples\debloat.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "debloat-test")
# Lower a number when it got better, and raise one only for a reason that is worth its price.
$limits = @{ open = 800; memory = 45; idle = 0.3 }
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
# Windows 11 is only there on ARM, where every instruction is translated first.
$slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public static IntPtr Of(uint of) {
    IntPtr r = IntPtr.Zero;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid == of && IsWindowVisible(h)) r = h; return r == IntPtr.Zero; }, IntPtr.Zero);
    return r;
  }
}
"@
$failed = @()
function Say($t) { Write-Host $t; Add-Content "$Out\report.txt" $t }
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name } }
function Shot($name) {
  try {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen
    $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
  } catch { Say "no picture of ${name}: $_" }
}
function Skew($options) { (Start-Process $Exe $options -Wait -PassThru).ExitCode }
function Root($hive) { if ($hive -eq "HKLM") { [Microsoft.Win32.Registry]::LocalMachine } else { [Microsoft.Win32.Registry]::CurrentUser } }
function Read1($hive, $path, $name) {
  $k = (Root $hive).OpenSubKey($path)
  if ($null -eq $k) { return "no key" }
  try {
    if ($name -notin $k.GetValueNames()) { return "no value" }
    $v = $k.GetValue($name, $null, "DoNotExpandEnvironmentNames")
    "$($k.GetValueKind($name)) $($v -join ',')"
  } finally { $k.Dispose() }
}
# Every value and whether each key on the way to it exists.
function Snapshot {
  $s = [ordered]@{}
  foreach ($v in $list) {
    $s["$($v.Hive)\$($v.Path)\\$($v.Name)"] = Read1 $v.Hive $v.Path $v.Name
    $p = $v.Path
    while ($p.Contains("\")) {
      $k = (Root $v.Hive).OpenSubKey($p); $s["$($v.Hive)\$p"] = $null -ne $k; if ($k) { $k.Dispose() }
      $p = $p.Substring(0, $p.LastIndexOf("\"))
    }
  }
  $s
}
function Differences($a, $b) { @($a.Keys | Where-Object { $a[$_] -ne $b[$_] } | ForEach-Object { "$_ : $($a[$_]) -> $($b[$_])" }) }
function Notes {
  $n = 0
  foreach ($r in "HKCU", "HKLM") {
    $k = (Root $r).OpenSubKey("Software\Skew\Undo"); if (-not $k) { continue }
    $n += $k.ValueCount; foreach ($s in $k.GetSubKeyNames()) { $n += $k.OpenSubKey($s).ValueCount }
  }
  $n
}
function Same($what) {
  $d = Differences $before (Snapshot)
  Check "$what everything is as it was, and no notes are left" ($d.Count -eq 0 -and (Notes) -eq 0)
  $d | Select-Object -First 10 | ForEach-Object { Say "      $_" }
}
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$null = Skew "--list `"$Out\list.txt`""
$list = @(Get-Content "$Out\list.txt" | ForEach-Object { $f = $_ -split "`t"; [pscustomobject]@{ Id = $f[0]; Hive = $f[1]; Path = $f[2]; Name = $f[3]; On = $f[4] } })
$ids = @($list.Id | Select-Object -Unique)
Say "$([Environment]::OSVersion.Version), $($ids.Count) changes with $($list.Count) values"
Check "there is something to change" ($ids.Count -gt 25)
$guard = "wuauserv", "WinDefend", "mpssvc", "wscsvc", "UsoSvc", "BITS", "CryptSvc"
function Safe { ($guard | ForEach-Object { "$_=$((Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\$_" -ErrorAction SilentlyContinue).Start)" }) -join " " }
$safe = Safe
$before = Snapshot

Say "All of it, and back"
Check "it says that it worked" ((Skew "--apply all") -eq 0)
$wrong = @($list | Where-Object {
  $r = Read1 $_.Hive $_.Path $_.Name
  $is = if ($r -in "no key", "no value") { [string][char]0x2014 } elseif ($r.StartsWith("DWord ")) { $r.Substring(6) } else { '"' + $r.Substring($r.IndexOf(" ") + 1) + '"' }
  $is -ne $_.On
})
Check "PowerShell finds all $($list.Count) values changed" ($wrong.Count -eq 0)
$wrong | ForEach-Object { Say "      $($_.Hive)\$($_.Path) $($_.Name): $(Read1 $_.Hive $_.Path $_.Name), not $($_.On)" }
Check "a note for each change" ((Notes) -eq $ids.Count)
Check "applying it again works" ((Skew "--apply all") -eq 0)
Check "updates, Defender and the firewall start as before: $safe" ((Safe) -eq $safe)
Check "undoing works" ((Skew "--undo all") -eq 0)
Same "after that"

Say "Taken away in the middle, again and again"
$stopped = 0
# Later each time, so that the end comes at another place.
foreach ($ms in (1..24 | ForEach-Object { $_ * 12 * $slow })) {
  $p = Start-Process $Exe "--apply all" -PassThru
  Start-Sleep -Milliseconds $ms
  # Its copy with more rights as well.
  $n = Notes
  Get-Process debloat -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $null = $p.WaitForExit(5000)
  if ($n -gt 0 -and $n -lt $ids.Count) { $stopped++ }
  if ($ms % 5 -eq 0) {
    # While undoing, too.
    $p = Start-Process $Exe "--undo all" -PassThru; Start-Sleep -Milliseconds (30 * $slow)
    Get-Process debloat -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    $null = $p.WaitForExit(5000)
  }
}
Say "      $stopped of 24 ends came halfway"
Check "some ends came halfway" ($stopped -ge 2)
$null = Skew "--undo all"
Same "after one undo"

Say "What somebody else changed in the meantime"
$null = Skew "--apply extensions,tips"
$cdm = "HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager"
Set-ItemProperty $cdm SoftLandingEnabled 7 -Type DWord
$null = Skew "--undo all"
Check "is left alone" ((Get-ItemProperty $cdm).SoftLandingEnabled -eq 7)
$was = $before["HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\\SoftLandingEnabled"]
if ($was -like "DWord *") { Set-ItemProperty $cdm SoftLandingEnabled ([int]$was.Substring(6)) -Type DWord } else { Remove-ItemProperty $cdm SoftLandingEnabled }
if ($was -eq "no key") { Remove-Item $cdm }
Same "after that"

Say "Names that are not on the list"
Check "are refused" ((Skew "--apply nonsense") -ne 0)
Same "after that"

Say "Removing an app"
$null = Skew "--packages `"$Out\packages.txt`""
$here = @(Get-Content "$Out\packages.txt" -ErrorAction SilentlyContinue | ForEach-Object { ($_ -split "`t")[0] })
Say "      offered here: $($here -join ', ')"
if ($here) {
  Check "all of them are known to Windows" (@($here | Where-Object { -not (Get-AppxPackage | Where-Object PackageFullName -eq $_) }).Count -eq 0)
  $all = @(Get-AppxPackage).Count
  $env:SKEW_TEST = 1; $r = Skew "--remove $($here[0])"; $env:SKEW_TEST = $null
  Check "$($here[0]) is gone, and only that" ($r -eq 0 -and -not (Get-AppxPackage | Where-Object PackageFullName -eq $here[0]) -and @(Get-AppxPackage).Count -eq $all - 1)
  Check "Skew remembers its name" ((Get-Item "HKCU:\Software\Skew\Removed").ValueCount -eq 1)
}

Say "The window"
$clock = [Diagnostics.Stopwatch]::StartNew()
$null = Start-Process $Exe -PassThru | ForEach-Object { $script:p = $_; $_.WaitForInputIdle(10000) }
while ([Win]::Of($p.Id) -eq [IntPtr]::Zero -and $clock.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
$first = [int]$clock.ElapsedMilliseconds
Start-Sleep 5; Shot "9-debloat"
$p.Refresh(); $mb = $p.PrivateMemorySize64 / 1MB
Check ("it takes {0:n1} MB, at most {1}" -f $mb, ($limits.memory * $slow)) ($mb -le $limits.memory * $slow)
$t = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep 10; $p.Refresh()
$l = ($p.TotalProcessorTime.TotalMilliseconds - $t) / 100
Check ("with nothing going on it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.idle * $slow)) ($l -le $limits.idle * $slow)
Same "only by looking,"
# Down, Space: something is chosen, and still nothing has changed.
[Windows.Forms.SendKeys]::SendWait("{DOWN}"); [Windows.Forms.SendKeys]::SendWait(" "); Start-Sleep 1; Shot "9-debloat-chosen"
Same "after choosing something,"
$p.Kill(); $p.WaitForExit()
$clock.Restart(); $p = Start-Process $Exe -PassThru
while ([Win]::Of($p.Id) -eq [IntPtr]::Zero -and $clock.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 5 }
$ms = [int]$clock.ElapsedMilliseconds
Check "open after $ms ms, at most $($limits.open * $slow) (the first time $first)" ($ms -le $limits.open * $slow)
$p.Kill()

Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
