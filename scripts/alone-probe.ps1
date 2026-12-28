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
# Would a program that starts with Windows be started a second time?
Set-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" SkewProbe "cmd /c echo run>>$Out\run.txt"

# Widgets count for nobody: they can be turned off in the settings of Windows as well.
Calm; Start-Sleep 20; Calm; End-These $widgets; Start-Sleep 15
Look "windows" 1
Skew-Up; Start-Sleep 20; Look "skew" 1
Say "A. Explorer stays, its Start and search are ended"
End-These $start; Start-Sleep 40; Look "lean" 1
Try-Apps "lean"
Say "B. Explorer left, ShellAppRuntime beside a Skew that was there before"
Enter-Alone; End-These ($start + $widgets)
$sar = "$env:SystemRoot\System32\ShellAppRuntime.exe"; Say "ShellAppRuntime is there: $(Test-Path $sar)"
Start-Sleep 10; Look "bare" 1
if (Test-Path $sar) {
  $p = Start-Process $sar -PassThru; Say "shell window within 10 s: $(Until { [Pc]::GetShellWindow() -ne [IntPtr]::Zero } 10)"
  Start-Sleep 20; Say "still runs: $(-not $p.HasExited)"; Look "runtime" 1; Windows "runtime"
  Try-Apps "after"
  Say "C. the same, with a Skew started after it"
  Skew-Down; Start-Sleep 3; Say "explorers after quit: $((Explorers).Count)"; Skew-Up; Try-Apps "before"
  Say "D. without its Start and search"
  End-These $start; Start-Sleep 30; Look "runtime, no start" 1; Try-Apps "nostart"
  Start-Process explorer.exe "C:\Windows"; Start-Sleep 8; Shot "folder"; Windows "folder"; Say "explorers $((Explorers).Count), taskbar $(Bar)"
  Say "programs that start with Windows were started again: $(Test-Path "$Out\run.txt")"
}
Say "E. back"
Get-Process ShellAppRuntime -ErrorAction SilentlyContinue | Stop-Process -Force; Explorers | Stop-Process -Force; Start-Sleep 2
if (-not (Explorers)) { Start-Process explorer.exe }; Start-Sleep 10
Skew-Down; Say "taskbar back: $(Until { Bar } 30)"; Try-Apps "back"
Say "programs that start with Windows were started again: $(Test-Path "$Out\run.txt")"
