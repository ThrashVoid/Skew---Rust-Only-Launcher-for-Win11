# What Windows is like once Explorer has ended and Skew is alone: how much memory that saves, and what no longer works.
# It closes the desktop of Windows, so it is meant for a build machine.
#   pwsh scripts/alone-probe.ps1 -Exe target\release\skew.exe -Out alone
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "alone", [int]$Rounds = 2)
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

foreach ($round in 1..$Rounds) {
  Calm; Start-Sleep 20; Calm; Say "windows"; Look "windows" $round
  Start-Process $Exe; $null = Until { -not (Bar) } 20; Start-Sleep 20; Calm; Say "skew"; Look "skew" $round
  Enter-Alone; Start-Sleep 15; Say "alone"; Look "alone" $round; Shot "alone-$round"; Windows "leaving"
  $rest = "StartMenuExperienceHost", "SearchHost", "ShellExperienceHost", "ShellHost", "Widgets", "WidgetService", "WidgetBoard", "TextInputHost", "CrossDeviceResume", "SearchApp"
  Get-Process $rest -ErrorAction SilentlyContinue | ForEach-Object { Say "ending $($_.ProcessName)"; Stop-Process $_ -Force -ErrorAction SilentlyContinue }
  Start-Sleep 20; Say "alone, and the rest ended"; Look "bare" $round
  if ($round -eq $Rounds) {
    $tries = [ordered]@{
      settings = { Start-Process "ms-settings:display" }; calculator = { Start-Process "calculator:" }; notepad = { Start-Process notepad }
      run = { Start-Process rundll32 "shell32.dll,#61" }; snip = { [Pc]::Press(0x5B, 0x10, 0x53) }; emoji = { [Pc]::Press(0x5B, 0xBE) }
      openfile = { Start-Process pwsh '-sta -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms; (New-Object Windows.Forms.OpenFileDialog).ShowDialog()"' -WindowStyle Hidden }
      toast = { powershell -NoProfile -Command '[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]; $x=[Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent(1); $x.GetElementsByTagName("text")[0].AppendChild($x.CreateTextNode("Hello from a test"))>$null; [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe").Show([Windows.UI.Notifications.ToastNotification]::new($x))' }
      start = { [Pc]::Press(0x5B) }; alttab = { [Pc]::Press(0x12, 0x09) }
      folder = { Start-Process explorer.exe "C:\Windows" }
    }
    foreach ($n in $tries.Keys) {
      try { & $tries[$n] } catch { Say "$n failed: $_" }
      Start-Sleep 6; Shot "try-$n"; Windows $n
      Say "explorers $((Explorers).Count), taskbar $(Bar)"
      if ($n -ne "start") { [Windows.Forms.SendKeys]::SendWait("{ESC}") }
      Get-Process SystemSettings, CalculatorApp, Calculator, notepad, SnippingTool, ScreenClippingHost, rundll32 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
      Start-Sleep 1
    }
    Say "after everything"; Look "tried" $round
  }
  $t = [Diagnostics.Stopwatch]::StartNew()
  Explorers | Stop-Process -Force; Start-Sleep 1; if (-not (Explorers)) { Start-Process explorer.exe }
  $null = Until { (Explorers).Count -and (Get-Process StartMenuExperienceHost -ErrorAction SilentlyContinue) } 30
  Say "explorer is back after $($t.ElapsedMilliseconds) ms"; Start-Sleep 5
  $null = (Start-Process $Exe "--quit" -PassThru).WaitForExit(20000)
  Say "taskbar back: $(Until { Bar } 30)"; Shot "back-$round"
}
