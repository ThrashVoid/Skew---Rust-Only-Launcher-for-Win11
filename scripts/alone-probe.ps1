# What Windows is like once Explorer has ended and Skew is alone: how much memory that saves, and what no longer works.
# It closes the desktop of Windows, so it is meant for a build machine.
#   pwsh scripts/alone-probe.ps1 -Exe target\release\skew.exe -Out alone
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "alone", [int]$Rounds = 1)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Pc {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  [DllImport("psapi.dll")] static extern bool GetPerformanceInfo(out Perf p, int size);
  [StructLayout(LayoutKind.Sequential)] struct Perf { public int cb; public UIntPtr commit, limit, peak, total, available, cache, kernel, paged, nonpaged, page; public int handles, processes, threads; }
  public static double[] Memory() { Perf p; GetPerformanceInfo(out p, Marshal.SizeOf(typeof(Perf))); double page = (double)p.page / 1048576; return new[] { (double)p.commit * page, (double)p.available * page, p.processes }; }
  public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
  public static string[] List() {
    var v = new List<string>();
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true; int c; DwmGetWindowAttribute(h, 14, out c, 4); uint pid; GetWindowThreadProcessId(h, out pid);
      var s = new StringBuilder(200); GetClassName(h, s, 200); var t = new StringBuilder(200); GetWindowText(h, t, 200);
      v.Add(pid + "|" + s + "|" + t + "|" + (c == 0 ? "" : "cloaked")); return true;
    }, IntPtr.Zero);
    return v.ToArray();
  }
  public static bool Has(uint of, string kind) {
    bool yes = false;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid != of) return true; var s = new StringBuilder(128); GetClassName(h, s, 128); if (s.ToString() == kind && (kind != "Shell_TrayWnd" || IsWindowVisible(h))) yes = true; return true; }, IntPtr.Zero);
    return yes;
  }
  // What "Exit Explorer" in the menu of the taskbar does.
  public static int Leave(uint of) {
    int n = 0; EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid != of) return true; var s = new StringBuilder(128); GetClassName(h, s, 128); if (s.ToString() == "Shell_TrayWnd") { PostMessage(h, 0x5B4, IntPtr.Zero, IntPtr.Zero); n++; } return true; }, IntPtr.Zero); return n;
  }
  public static void Press(params byte[] k) { foreach (var x in k) keybd_event(x, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); Array.Reverse(k); foreach (var x in k) keybd_event(x, 0, 2, UIntPtr.Zero); }
}
"@ -ReferencedAssemblies System.Collections, System.Threading.Thread, System.Threading, System.Runtime.InteropServices

$clock = [Diagnostics.Stopwatch]::StartNew()
function Say($t) { Write-Host ("{0,4:n0} s  {1}" -f $clock.Elapsed.TotalSeconds, $t) }
function Row($h) { Write-Host ("DATA " + ($h | ConvertTo-Json -Compress)) }
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); try { $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size) } catch { Say "no picture: $_" }
  $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
}
function Until($what, $seconds) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
function Explorers { @(Get-Process explorer -ErrorAction SilentlyContinue) }
function Bar { foreach ($e in Explorers) { if ([Pc]::Has($e.Id, "Shell_TrayWnd")) { return $true } }; $false }
function Calm { Get-Process wsl, WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }
$session = (Get-Process -Id $PID).SessionId
function Look($state, $round) {
  $m = [Pc]::Memory()
  Row ([ordered]@{ state = $state; round = $round; commit = [int]$m[0]; free = [int]$m[1]; processes = [int]$m[2] })
  $own = @{}; Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $own[[int]$_.IDProcess] = $_.WorkingSetPrivate / 1MB }
  Get-CimInstance Win32_Process | Where-Object SessionId -eq $session | Group-Object Name | ForEach-Object {
    [pscustomobject]@{ Name = $_.Name; N = $_.Count; Ram = [Math]::Round(($_.Group | ForEach-Object { $own[[int]$_.ProcessId] } | Measure-Object -Sum).Sum, 1); Commit = [Math]::Round(($_.Group | Measure-Object PrivatePageCount -Sum).Sum / 1MB, 1) }
  } | Sort-Object Ram -Descending | ForEach-Object { Write-Host ("      {0,-34} {1,2} {2,7} {3,7}" -f $_.Name, $_.N, $_.Ram, $_.Commit) }
}
function Windows($why) { Say "windows after: $why, shell window $([Pc]::GetShellWindow())"; [Pc]::List() | ForEach-Object { $p = $_ -split "\|", 2; $n = (Get-Process -Id $p[0] -ErrorAction SilentlyContinue).ProcessName; Write-Host "      $n | $($p[1])" } }
function Enter-Alone {
  foreach ($e in Explorers) { Say "asked explorer $($e.Id): $([Pc]::Leave($e.Id))" }
  $t = [Diagnostics.Stopwatch]::StartNew(); $gone = Until { (Explorers).Count -eq 0 } 10
  Say "explorer gone: $gone after $($t.ElapsedMilliseconds) ms"
  if (-not $gone) { Explorers | Stop-Process -Force }
  Start-Sleep 5; Say "explorer stays away: $((Explorers).Count -eq 0)"
}

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-alone"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
$os = Get-CimInstance Win32_OperatingSystem; Say "$($os.Caption) $($os.Version) $env:PROCESSOR_ARCHITECTURE"
Say ("shell: " + (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon").Shell)
foreach ($i in 1..4) {
  Calm; Start-Sleep 5
  if ((Bar) -and -not (Get-Process WWAHost -ErrorAction SilentlyContinue)) { break }
  Explorers | Stop-Process -Force; Start-Sleep 3
  if (-not (Explorers)) { Start-Process explorer.exe }; $null = Until { Bar } 20
}
if (-not (Bar)) { Say "no taskbar here"; exit 3 }


# Windows' own programs that need more than a window: what became of each, by its window.
function Try-Apps($state) {
  $tries = [ordered]@{
    settings = "ms-settings:display"; calculator = "calculator:"; photos = "ms-photos:"; store = "ms-windows-store:"; clock = "ms-clock:"; snip = "ms-screenclip:"
  }
  foreach ($n in $tries.Keys) {
    $t = [Diagnostics.Stopwatch]::StartNew(); $how = "started"
    $j = Start-Process cmd "/c start $($tries[$n])" -WindowStyle Hidden -PassThru; if (-not $j.WaitForExit(20000)) { $how = "no answer"; $j.Kill() }
    Start-Sleep 7; Shot "$state-$n"; Say "$state $n $how after $($t.ElapsedMilliseconds) ms"
    [Pc]::List() | Where-Object { $_ -notmatch "SkewShell|hosted-compute-agent|SystemProperties|PseudoConsole" } | ForEach-Object { $p = $_ -split "\|", 2; Write-Host "      $((Get-Process -Id $p[0] -ErrorAction SilentlyContinue).ProcessName) | $($p[1])" }
    [Windows.Forms.SendKeys]::SendWait("{ESC}")
    Get-Process SystemSettings, CalculatorApp, Calculator, Photos, WinStore.App, Time, SnippingTool, ScreenClippingHost, cmd -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep 1
  }
  [Pc]::Press(0x5B, 0xBE); Start-Sleep 5; Shot "$state-emoji"; [Windows.Forms.SendKeys]::SendWait("{ESC}")
}
function End-These($names) {
  Get-Process $names -ErrorAction SilentlyContinue | ForEach-Object { Say "ending $($_.ProcessName)"; Stop-Process $_ -Force -ErrorAction SilentlyContinue }
}
function Skew-Up { Start-Process $Exe; Start-Sleep 12 }
function Skew-Down { $null = (Start-Process $Exe "--quit" -PassThru).WaitForExit(20000) }
$widgets = "Widgets", "WidgetService", "WidgetBoard"
$start = "StartMenuExperienceHost", "SearchHost"

# The apps of Windows only work while its ShellAppRuntime runs, which loads Start, search and widgets again. So: only while it is needed?
$oobe = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE"
Get-ItemProperty $oobe -ErrorAction SilentlyContinue | Format-List | Out-String | Write-Host
Set-ItemProperty $oobe PrivacyConsentStatus 1 -ErrorAction SilentlyContinue; Set-ItemProperty $oobe LaunchUserOOBE 0 -ErrorAction SilentlyContinue
$ErrorActionPreference = "Continue"
$sar = "$env:SystemRoot\System32\ShellAppRuntime.exe"
$all = $start + $widgets + "ShellExperienceHost", "CrossDeviceResume"
function Go($uri) { Start-Process cmd "/c start $uri" -WindowStyle Hidden }
function Framed($title) { @([Pc]::List() | Where-Object { $_ -match "\|ApplicationFrameWindow\|$title\|$" }).Count -gt 0 }
function Shut-Apps { Get-Process SystemSettings, CalculatorApp, SnippingTool, ScreenClippingHost, cmd -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }
function Runtime-Down { Get-Process ShellAppRuntime -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1; End-These $all }
function Events($since) {
  foreach ($log in "Microsoft-Windows-TWinUI/Operational", "Microsoft-Windows-AppModel-Runtime/Admin", "Microsoft-Windows-Immersive-Shell/Operational", "Microsoft-Windows-Shell-Core/Operational", "Microsoft-Windows-Apps/Operational", "Microsoft-Windows-BackgroundTaskInfrastructure/Operational") {
    $v = @(try { Get-WinEvent -LogName $log -MaxEvents 60 -ErrorAction Stop | Where-Object TimeCreated -ge $since | Sort-Object TimeCreated } catch {})
    Say "$log $($v.Count)"
    $v | Select-Object -First 12 | ForEach-Object { $m = "$($_.Message)" -replace "\s+", " "; Write-Host "      +$([int]($_.TimeCreated - $since).TotalMilliseconds) ms $($_.Id) $($m.Substring(0, [Math]::Min(230, $m.Length)))" }
  }
}
Get-Command -Name Get-WinEvent | Out-Null
Say "logs: $((Get-WinEvent -ListLog *TWinUI*, *Immersive*, *AppModel*, *Shell-Core* -ErrorAction SilentlyContinue | ForEach-Object { "$($_.LogName)=$($_.IsEnabled)" }) -join '; ')"
Calm; Start-Sleep 20; Calm; Look "windows" 1
Skew-Up; Start-Sleep 20; Calm; Look "skew" 1
Say "F. Explorer stays, what nobody uses is asked to give its memory back"
Add-Type 'using System; using System.Runtime.InteropServices; public static class Trim { [DllImport("psapi.dll")] public static extern bool EmptyWorkingSet(IntPtr p); }'
$views = (Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'").ProcessId
Get-Process ($all + "explorer") -ErrorAction SilentlyContinue | ForEach-Object { $null = [Trim]::EmptyWorkingSet($_.Handle) }
foreach ($i in $views) { try { $null = [Trim]::EmptyWorkingSet((Get-Process -Id $i).Handle) } catch {} }
Start-Sleep 60; Look "trimmed" 1
Say "G. alone"
Enter-Alone; End-These $all; Start-Sleep 25; Look "bare" 1
$at = Get-Date; Go "ms-settings:display"; Start-Sleep 5
$t = [Diagnostics.Stopwatch]::StartNew(); $null = Start-Process $sar -PassThru
Say "asked before the runtime was there, then helped after 5 s: $(Until { Framed 'Settings' } 45) after $($t.ElapsedMilliseconds) ms"; Start-Sleep 3; Shot "helped"; Windows "helped"; Events $at
Start-Sleep 15; Look "runtime" 1
Shut-Apps; Start-Sleep 1; $t = [Diagnostics.Stopwatch]::StartNew(); Go "ms-settings:display"; Say "ended and asked again: $(Until { Framed 'Settings' } 30) after $($t.ElapsedMilliseconds) ms"
Say "H. down again"
Shut-Apps; Runtime-Down; Start-Sleep 30; Look "bare again" 1; Say "runtime came back by itself: $([bool](Get-Process ShellAppRuntime -ErrorAction SilentlyContinue)), explorers $((Explorers).Count)"
foreach ($i in 1..3) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $null = Start-Process $sar -PassThru; $ok = Until { [Pc]::GetShellWindow() -ne [IntPtr]::Zero } 15; $a = $t.ElapsedMilliseconds
  Go "calculator:"; $c = Until { Framed 'Calculator' } 30; Say "runtime $ok after $a ms, calculator $c after $($t.ElapsedMilliseconds) ms"; Start-Sleep 3; Shot "calculator-$i"
  Shut-Apps; Runtime-Down; Start-Sleep 5
}
Say "I. without the runtime: keys"
$at = Get-Date; [Pc]::Press(0x5B, 0x10, 0x53); Start-Sleep 6; Shot "bare-snip"; Windows "snip"; Events $at; [Windows.Forms.SendKeys]::SendWait("{ESC}"); Shut-Apps
Start-Process notepad; Start-Sleep 5; [Pc]::Press(0x5B, 0xBE); Start-Sleep 5; Shot "bare-emoji"; [Windows.Forms.SendKeys]::SendWait("{ESC}")
function Pids { @(Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.Name)" }) }
foreach ($what in "calculator:", "ms-settings:about") {
  $old = Pids; $at = Get-Date; Go $what
  foreach ($w in 2, 4, 14, 40) { Start-Sleep $w; $new = Pids; Say "$what, $w s more: $(($new | Where-Object { $_ -notin $old }) -join ', ')"; $old = $new }
  Events $at; Windows $what; Shut-Apps
}; Shot "nothelped"
Say "J. with it: keys"
$null = Start-Process $sar -PassThru; Start-Sleep 5; [Pc]::Press(0x5B, 0xBE); Start-Sleep 5; Shot "runtime-emoji"; [Windows.Forms.SendKeys]::SendWait("{ESC}")
[Pc]::Press(0x5B, 0x10, 0x53); Start-Sleep 6; Shot "runtime-snip"; [Windows.Forms.SendKeys]::SendWait("{ESC}"); Shut-Apps
Say "K. back"
Runtime-Down; Explorers | Stop-Process -Force; Start-Sleep 1; if (-not (Explorers)) { Start-Process explorer.exe }
Start-Sleep 8; Skew-Down; Say "taskbar back: $(Until { Bar } 30)"; Go "calculator:"; Say "calculator: $(Until { Framed 'Calculator' } 30)"; Shot "back"
