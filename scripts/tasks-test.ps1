# Runs the task manager on a real desktop: how fast it comes up, whether its numbers are right, what it refuses to end.
# It tries to end the most important processes of Windows, so it is meant for a build machine.
#   pwsh scripts/tasks-test.ps1 -Exe target\fast\examples\tasks.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "tasks-test")
# Lower a number when it got better, and raise one only for a reason that is worth its price.
$limits = @{ open = 800; load = 3000; memory = 30; seen = 3; away = 0.3 }
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
# Windows 11 is only there on ARM, where every instruction is translated first.
$slow = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64" -or $env:PROCESSOR_ARCHITEW6432 -eq "ARM64") { 2 } else { 1 }
$cores = [Environment]::ProcessorCount

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr p);
  public static IntPtr Of(uint of) {
    IntPtr r = IntPtr.Zero;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid == of && IsWindowVisible(h)) r = h; return r == IntPtr.Zero; }, IntPtr.Zero);
    return r;
  }
  public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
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
function Until($what, $seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 5 }
  $null
}
function Clean { Get-Process tasks, Taskmgr -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 300 }
# Milliseconds until the window is there.
function Open {
  $script:p = Start-Process $Exe -PassThru
  Until { [Win]::Of($p.Id) -ne [IntPtr]::Zero } 30
}
function Load($p, $seconds) {
  $p.Refresh(); $a = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep $seconds; $p.Refresh()
  ($p.TotalProcessorTime.TotalMilliseconds - $a) / $seconds / 10
}
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# On a new machine Start opens by itself and keeps the keyboard, the setup page comes back, and Windows 11 on ARM offers
# to install Linux in a window that takes any key for a yes.
function Calm {
  Get-Process wsl -ErrorAction SilentlyContinue | ForEach-Object { Say "      closing wsl"; Stop-Process $_ -Force -ErrorAction SilentlyContinue; Start-Sleep 1 }
  foreach ($i in 1..5) {
    $n = (Get-Process -Id ([Win]::Front()) -ErrorAction SilentlyContinue).ProcessName
    if ($n -notmatch "StartMenu|SearchHost|WWAHost|CloudExperience|UserOOBE") { return }
    Say "      closing $n"
    if ($n -match "WWA|Cloud|OOBE") { Stop-Process -Name $n -Force -ErrorAction SilentlyContinue } else { [Windows.Forms.SendKeys]::SendWait("{ESC}") }
    Start-Sleep 2
  }
}

Say "Coming up"
Calm
$null = Open; Start-Sleep 2; Clean; Calm
$ms = Open
Check "open after $ms ms, at most $($limits.open * $slow)" ($null -ne $ms -and $ms -le $limits.open * $slow)
Start-Sleep 4
Check "it has the keyboard" ([Win]::Front() -eq $p.Id)
Shot "8-tasks"
$l = Load $p 10
Check ("in sight it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.seen * $slow)) ($l -le $limits.seen * $slow)
$p.Refresh(); $mb = $p.PrivateMemorySize64 / 1MB
Check ("it takes {0:n1} MB, at most {1}" -f $mb, ($limits.memory * $slow)) ($mb -le $limits.memory * $slow)
$h = [Win]::Of($p.Id); $null = [Win]::ShowWindow($h, 6); Start-Sleep 2
$l = Load $p 10
Check ("minimized it takes {0:n2} % of one core, at most {1}" -f $l, ($limits.away * $slow)) ($l -le $limits.away * $slow)
$q = Start-Process $Exe -PassThru
Check "a second one brings back the first and ends" ($q.WaitForExit(8000) -and [Win]::Front() -eq $p.Id)

Say "Finding and ending with the keys"
$ping = Start-Process ping "-n 90 127.0.0.1" -WindowStyle Hidden -PassThru
Start-Sleep 2
# Whatever came up in the meantime would get the keys.
Calm
if ([Win]::Front() -ne $p.Id) { $null = (Start-Process $Exe -PassThru).WaitForExit(8000) }
[Windows.Forms.SendKeys]::SendWait("^f"); [Windows.Forms.SendKeys]::SendWait("ping.exe"); Start-Sleep 1
[Windows.Forms.SendKeys]::SendWait("{DOWN}"); Start-Sleep -Milliseconds 500; Shot "8-tasks-found"
[Windows.Forms.SendKeys]::SendWait("{DEL}")
Check "it ends what was chosen" ($ping.WaitForExit(4000))
if (-not $ping.HasExited) { Say "      in front: $((Get-Process -Id ([Win]::Front()) -ErrorAction SilentlyContinue).ProcessName)"; Shot "8-tasks-not-ended" }
Clean

Say "The numbers"
function Private { $k = @{}; Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $k[[int]$_.IDProcess] = [double]$_.WorkingSetPrivate }; $k }
$burn = Start-Process pwsh "-NoProfile -Command `"while (1) {}`"" -WindowStyle Hidden -PassThru
Start-Sleep 5
$t = $burn.TotalProcessorTime.TotalSeconds; $w = [Diagnostics.Stopwatch]::StartNew()
$before = Private
Start-Process $Exe "--list `"$Out\list.txt`"" -Wait
$burn.Refresh(); $real = ($burn.TotalProcessorTime.TotalSeconds - $t) / $w.Elapsed.TotalSeconds / $cores
$list = Get-Content "$Out\list.txt" | ForEach-Object { $f = $_ -split "`t"; [pscustomobject]@{ Pid = [int]$f[0]; Born = $f[1]; Name = $f[2]; Cpu = [double]$f[3]; Memory = [double]$f[4] } }
$mine = ($list | Where-Object Pid -eq $burn.Id).Cpu
Check ("a busy program takes {0:p1}, Windows says {1:p1}" -f $mine, $real) ([Math]::Abs($mine - $real) -lt 0.03)
# Programs take and give back memory all the time, so Windows is asked before and after, and ours has to lie between.
$after = Private
$both = @($list | Where-Object { $_.Pid -gt 4 -and $before[$_.Pid] -gt 5MB -and $after[$_.Pid] -gt 5MB })
$near = @($both | Where-Object {
  $lo, $hi = $before[$_.Pid], $after[$_.Pid] | Sort-Object
  if ($_.Memory -gt $lo * 0.9 -and $_.Memory -lt $hi * 1.1) { $true } else {
    Say ("      {0}: {1:n1} MB, Windows says {2:n1} before and {3:n1} after" -f $_.Name, ($_.Memory / 1MB), ($before[$_.Pid] / 1MB), ($after[$_.Pid] / 1MB))
  }
})
Check "memory agrees with Windows for $($near.Count) of $($both.Count) programs" ($both.Count -gt 10 -and $near.Count / $both.Count -gt 0.85)
$here = @(Get-Process).Count
Check "it sees $($list.Count) processes, Windows $here" ([Math]::Abs($list.Count - $here) -le 6)
$burn.Kill()

Say "What must not be ended, asked with the rights of an administrator"
Say "      administrator: $(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators'))"
foreach ($n in "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "System") {
  $v = $list | Where-Object Name -eq $n | Select-Object -First 1
  $r = Start-Process $Exe "--end $($v.Pid):$($v.Born)" -Wait -PassThru
  Check "$n is refused and still there" ($v -and $r.ExitCode -eq 1 -and (Get-Process -Id $v.Pid -ErrorAction SilentlyContinue))
}

Say "When it does not answer"
$null = Open; Start-Sleep 2
$null = [Win]::NtSuspendProcess($p.Handle)
$null = Start-Process $Exe "--key" -PassThru
$ms = Until { $null -ne (Get-Process Taskmgr -ErrorAction SilentlyContinue) } 15
Check "the one of Windows comes up instead, after $ms ms" ($null -ne $ms)
Clean

Say "On a computer that is out of breath"
$many = 1..($cores * 4) | ForEach-Object { Start-Process pwsh "-NoProfile -Command `"while (1) {}`"" -WindowStyle Hidden -PassThru }
$disk = Start-Process pwsh "-NoProfile -Command `"`$b = [byte[]]::new(64MB); while (1) { [IO.File]::WriteAllBytes('$env:TEMP\load.bin', `$b) }`"" -WindowStyle Hidden -PassThru
Start-Sleep 12
# From the key to the window, as the dock does it.
$null = Start-Process $Exe "--key"
$ms = Until { Get-Process tasks -ErrorAction SilentlyContinue | Where-Object { [Win]::Of($_.Id) -ne [IntPtr]::Zero } } 30
Check "open after $ms ms, at most $($limits.load * $slow)" ($null -ne $ms -and $ms -le $limits.load * $slow)
Start-Sleep 6
Check "it was not given up" ($null -eq (Get-Process Taskmgr -ErrorAction SilentlyContinue))
Shot "8-tasks-load"
$many + $disk | ForEach-Object { try { $_.Kill() } catch {} }
Clean
Remove-Item "$env:TEMP\load.bin" -Force -ErrorAction SilentlyContinue

Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
