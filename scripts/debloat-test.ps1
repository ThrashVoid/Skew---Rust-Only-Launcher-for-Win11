# Changes Windows with the debloat tools and takes everything back, on a real Windows. The values are read here with
# PowerShell, not by asking Skew. It is meant for a build machine: what it breaks stays broken.
#   pwsh scripts/debloat-test.ps1 -Exe target\fast\examples\debloat.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "debloat-test")
# Lower a number when it got better, and raise one only for a reason that is worth its price.
$limits = @{ open = 800; memory = 45; idle = 0.3 }
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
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
# BITS sets itself to 2 while it has downloads waiting and to 3 when it has none. Only 4, disabled, would be somebody's doing.
function Safe {
  ($guard | ForEach-Object {
    $start = (Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\$_" -ErrorAction SilentlyContinue).Start
    if ($_ -eq "BITS" -and $start -in 2, 3) { $start = "2 or 3" }
    "$_=$start"
  }) -join " "
}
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
$then = Safe
Check "updates, Defender and the firewall start as before: $safe, now $then" ($then -eq $safe)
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
# Not every machine has one of the apps, so one gets the name of Clipchamp and stands in for it. The real one must stay.
$fake = "$Out\app"; New-Item -ItemType Directory -Force $fake | Out-Null
$i = New-Object Drawing.Bitmap 150, 150; $i.Save("$fake\logo.png"); $i.Dispose()
Copy-Item "$env:WINDIR\System32\where.exe" "$fake\app.exe"
@'
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10" xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10" xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities">
  <Identity Name="Clipchamp.Clipchamp" Publisher="CN=Skew Test" Version="1.0.0.0" />
  <Properties><DisplayName>Stand-in</DisplayName><PublisherDisplayName>Skew Test</PublisherDisplayName><Logo>logo.png</Logo></Properties>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" /></Dependencies>
  <Resources><Resource Language="en-us" /></Resources>
  <Applications><Application Id="App" Executable="app.exe" EntryPoint="Windows.FullTrustApplication">
    <uap:VisualElements DisplayName="Stand-in" Description="Stand-in" BackgroundColor="transparent" Square150x150Logo="logo.png" Square44x44Logo="logo.png" />
  </Application></Applications>
  <Capabilities><rescap:Capability Name="runFullTrust" /></Capabilities>
</Package>
'@ | Set-Content "$fake\AppxManifest.xml" -Encoding utf8
$null = New-Item "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock" -Force
Set-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock" AllowDevelopmentWithoutDevLicense 1 -Type DWord
$there = "(Get-AppxPackage).PackageFullName | Sort-Object"
# The commands for packages live in Windows PowerShell.
function Packages { @(powershell -NoProfile -Command $there) }
powershell -NoProfile -Command "Add-AppxPackage -Register '$fake\AppxManifest.xml'"
$before2 = Packages
Say "      registered: $($before2 -like 'Clipchamp*')"
# Start takes a while to list what is new.
foreach ($i in 1..15) {
  Start-Sleep 2
  $null = Skew "--packages `"$Out\packages.txt`""
  $here = @(Get-Content "$Out\packages.txt" -ErrorAction SilentlyContinue | ForEach-Object { ($_ -split "`t")[0] })
  if ($here -like "Clipchamp*__kwhf7fw73kec8") { break }
}
Say "      after $($i * 2) s"
Say "      in Start: $((powershell -NoProfile -Command "(Get-StartApps | Where-Object AppID -like 'Clipchamp*').AppID"))"
Say "      offered here: $($here -join ', ')"
$one = $here | Where-Object { $_ -like "Clipchamp.Clipchamp_*__kwhf7fw73kec8" } | Select-Object -First 1
Check "the stand-in is offered" ($null -ne $one)
if ($one) {
  Check "without a test nothing is removed from outside" ((Skew "--remove $one") -ne 0 -and $one -in (Packages))
  $env:SKEW_TEST = 1; $r = Skew "--remove $one"; $env:SKEW_TEST = $null
  $after = Packages
  # Windows may install or update something of its own meanwhile, so the lists are compared by name.
  $names = { param($l) @($l | Where-Object { $_ -ne $one } | ForEach-Object { ($_ -split "_")[0] + "_" + ($_ -split "_")[-1] } | Sort-Object -Unique) }
  $lost = @((& $names $before2) | Where-Object { $_ -notin (& $names $after) })
  Say "      new meanwhile: $(@($after | Where-Object { $_ -notin $before2 }) -join ', ')"
  if ($one -in $after) {
    Start-Sleep 10
    Say "      still there; 10 s later: $($one -in (Packages))"
    powershell -NoProfile -Command "Get-AppxPackage 'Clipchamp.Clipchamp' | Format-List PackageFullName, Status, SignatureKind, IsDevelopmentMode, NonRemovable; Get-AppxLog | Select-Object -First 25 | Format-Table -Wrap TimeCreated, Id, Message | Out-String -Width 220" | Out-Host
  }
  Check "it is gone ($r)" ($r -eq 0 -and $one -notin $after)
  Check "and nothing else: $($lost -join ', ')" ($lost.Count -eq 0)
  Check "Skew remembers its name" ((Get-Item "HKCU:\Software\Skew\Removed").GetValueNames().Count -eq 1)
}
Remove-Item $fake -Recurse -Force -ErrorAction SilentlyContinue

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
