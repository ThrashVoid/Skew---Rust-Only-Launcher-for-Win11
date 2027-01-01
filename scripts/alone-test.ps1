# Runs Skew without Explorer on a real desktop: what that saves, that everything goes on working, and above all that Explorer comes
# back however Skew ends. It closes the desktop of whoever runs it, so it is meant for a build machine.
#   pwsh scripts/alone-test.ps1 -Exe target\release\skew.exe -Out alone -Part memory
# The parts are memory, use, kill, crash, orphan and leave.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "alone", [string]$Part = "memory")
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
  static IntPtr Find(string kind) { IntPtr f = IntPtr.Zero; EnumWindows((h, l) => { var s = new StringBuilder(128); GetClassName(h, s, 128); if (s.ToString() == kind && IsWindowVisible(h)) { f = h; return false; } return true; }, IntPtr.Zero); return f; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box r);
  struct Box { public int l, t, r, b; }
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint how, bool i, uint pid);
  [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr p, uint code);
  public static int Kids(string of, string kind) { int n = 0; var p = Find(of); if (p == IntPtr.Zero) return 0; var a = IntPtr.Zero; while ((a = FindWindowEx(p, a, kind, null)) != IntPtr.Zero) n++; return n; }
  // 1 when it is put away, 0 when not, -1 when there is none.
  public static int Away(string kind) { var h = Find(kind); return h == IntPtr.Zero ? -1 : IsIconic(h) ? 1 : 0; }
  public static string Where(string kind) { Box b; GetWindowRect(Find(kind), out b); return b.l + "," + b.t + " to " + b.r + "," + b.b; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static void Close(string kind, string title) { PostMessage(FindWindow(kind, title), 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static void Crash(uint pid) { TerminateProcess(OpenProcess(1, false, pid), 0xC0000005); }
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
# This machine still wants to ask its first questions, on a page that covers everything.
$oobe = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE"
Set-ItemProperty $oobe PrivacyConsentStatus 1 -ErrorAction SilentlyContinue; Set-ItemProperty $oobe LaunchUserOOBE 0 -ErrorAction SilentlyContinue
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-alone"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\folders.once" ""
$os = Get-CimInstance Win32_OperatingSystem; Say "$($os.Caption) $($os.Version) $env:PROCESSOR_ARCHITECTURE"
Say ("shell: " + (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon").Shell)
foreach ($i in 1..4) {
  Calm; Start-Sleep 5
  if ((Bar) -and -not (Get-Process WWAHost -ErrorAction SilentlyContinue)) { break }
  Explorers | Stop-Process -Force; Start-Sleep 3
  if (-not (Explorers)) { Start-Process explorer.exe }; $null = Until { Bar } 20
}
if (-not (Bar)) { Say "no taskbar here"; exit 3 }
$ErrorActionPreference = "Continue"
$failed = @()
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name } }
function Named($class) { @([Pc]::List() | Where-Object { ($_ -split "\|")[1] -eq $class }) }
function Framed($title) { @([Pc]::List() | Where-Object { $_ -match "\|ApplicationFrameWindow\|$title\|$" }).Count -gt 0 }
function Copies { @(Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'") }
function Of($option) { @(Copies | Where-Object { $_.CommandLine -match "--$option" }) }
function Main { Copies | Where-Object { $_.CommandLine -notmatch " --" } | Select-Object -First 1 }
function End-Of($these) { foreach ($c in $these) { Stop-Process -Id $c.ProcessId -Force -ErrorAction SilentlyContinue } }
function Runtime { @(Get-Process ShellAppRuntime -ErrorAction SilentlyContinue).Count -gt 0 }
function Ask($options, $file = $Exe) { $p = Start-Process $file $options -PassThru; Check "$options ends" ($p.WaitForExit(60000)) }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$ui = [Windows.Automation.AutomationElement]
# Something Skew shows, by its name.
function Shown($name) {
  $ours = New-Object Windows.Automation.PropertyCondition ($ui::ProcessIdProperty), ([int](Main).ProcessId)
  $so = New-Object Windows.Automation.PropertyCondition ($ui::NameProperty), $name
  foreach ($w in $ui::RootElement.FindAll("Children", $ours)) { try { $e = $w.FindFirst("Descendants", $so); if ($e) { return $e } } catch { } }
}
$note = "$env:SKEW_HOME\alone.txt"
# Nothing of ours is up, and Windows is as it was.
function Plain($why, $seconds = 25) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $back = Until { Bar } $seconds
  Check "${why}: the taskbar of Windows is back after $([int]$t.ElapsedMilliseconds) ms" $back
  Start-Sleep 4
  Check "      it stays, with one Explorer, and nothing is left to put right" ((Bar) -and (Explorers).Count -eq 1 -and -not (Test-Path $note) -and -not (Test-Path "$env:SKEW_HOME\taskbar.txt"))
  Check "      our desktop has gone" (Until { (Of "ground").Count -eq 0 } 10)
}
function Settings($without) { Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`nwithout_explorer = $without" }
# Start Skew, and wait until Explorer has left. A new Explorer is left in peace for 90 s.
function Alone {
  Settings "true"; Start-Process $Exe; $t = [Diagnostics.Stopwatch]::StartNew()
  $gone = Until { (Explorers).Count -eq 0 -and (Of "ground").Count -eq 1 } 125
  Check "Explorer has left after $([int]$t.Elapsed.TotalSeconds) s, and our desktop is there" $gone
  Start-Sleep 3
  if (-not $gone) { Windows "not left"; Shot "not-left-$([int]$clock.Elapsed.TotalSeconds)" }
}

if ($Part -eq "memory") {
  $desk = [Environment]::GetFolderPath("Desktop")
  Set-Content "$desk\Some notes.txt" "notes"; New-Item -ItemType Directory -Force "$desk\A folder" | Out-Null
  Set-Content "$env:SKEW_HOME\profiles\main\desktop.toml" "on = true`nwallpaper = 'scene:ridges'`n[[widgets]]`nkind = 'clock'`nx = 0.5`ny = 0.2`n[[widgets]]`nkind = 'calendar'`nx = 1.0`ny = 0.6`nplate = true"
  Settings "false"; Start-Process $Exe; Start-Sleep 20
  Look "with Explorer" 1; Shot "1-with"
  Ask "--quit"; Start-Sleep 3
  Alone; Start-Sleep 17
  Look "without Explorer" 1; [Pc]::Press(0x5B, 0x44); Start-Sleep 2; Shot "2-without"; Windows "alone"
  $screen = [Windows.Forms.Screen]::PrimaryScreen; Say "screen $($screen.Bounds), free for windows $($screen.WorkingArea)"
  Check "windows leave room for the dock" ($screen.WorkingArea.Height -lt $screen.Bounds.Height -and $screen.WorkingArea.Height -gt $screen.Bounds.Height - 200)
  $n = [Pc]::Kids("SkewGround", "SkewIcon"); Check "there are icons on the desktop: $n" ($n -ge 2)
  $n = [Pc]::Kids("SkewGround", "SkewBehind"); Check "the moving wallpaper lies in it: $n" ($n -ge 1)
  Start-Process $Exe "--desktop", "--report" -Wait; Start-Sleep 1
  Get-Content "$env:SKEW_HOME\desktop-report.txt" -ErrorAction SilentlyContinue | Select-Object -First 12 | ForEach-Object { Write-Host "      $_" }
  # Without a moving wallpaper it is ours that shows the picture of Windows.
  Start-Process $Exe "--desktop", "--quit" -Wait; Start-Sleep 2; Shot "3-picture"
  Ask "--quit"; Plain "quit"; Shot "4-after"
}
if ($Part -eq "use") {
  Alone
  Start-Process notepad; $null = Until { [Pc]::Away("Notepad") -eq 0 } 30; Start-Sleep 3
  [Pc]::Press(0x5B, 0x44); Start-Sleep 2; Shot "win-d"
  Check "Win+D puts windows away" ([Pc]::Away("Notepad") -eq 1)
  [Pc]::Press(0x5B, 0x44); Start-Sleep 2
  Check "      and brings them back" ([Pc]::Away("Notepad") -eq 0)
  [Pc]::Press(0x5B, 0x25); Start-Sleep 2; Shot "win-left"; Say "      notepad at $([Pc]::Where("Notepad"))"
  $dialogs = (Named "#32770").Count
  [Pc]::Press(0x5B, 0x52); Check "Win+R opens Run" (Until { (Named "#32770").Count -gt $dialogs } 6); Shot "win-r"; [Windows.Forms.SendKeys]::SendWait("{ESC}")
  [Pc]::Press(0x5B, 0x45); Check "Win+E opens the files" (Until { @(Get-Process skewfiles -ErrorAction SilentlyContinue).Count -gt 0 } 10); Start-Sleep 3; Shot "win-e"; Get-Process skewfiles -ErrorAction SilentlyContinue | Stop-Process -Force
  $t = [Diagnostics.Stopwatch]::StartNew(); [Pc]::Press(0x5B, 0x49)
  $there = Until { Framed "Settings" } 25
  Check "Win+I opens Settings after $($t.ElapsedMilliseconds) ms" $there
  if (-not $there) { Windows "no Settings, runtime $(Runtime)" }
  Start-Sleep 2; Shot "win-i"; Check "      Explorer is not needed for it" ((Explorers).Count -eq 0); Look "with Settings open" 1
  [Pc]::Close("ApplicationFrameWindow", "Settings"); Start-Sleep 2; Check "      and it closes" (-not (Framed "Settings")); $t.Restart()
  $rest = Until { -not (Runtime) } 110
  Check "what runs apps of Windows leaves again, after $([int]$t.Elapsed.TotalSeconds) s" $rest
  $null = Until { (Explorers).Count } 12
  Check "      and Explorer stays away" ((Explorers).Count -eq 0)
  Get-CimInstance Win32_Process -Filter "Name='explorer.exe'" | ForEach-Object { $q = $_.ParentProcessId; Say "      explorer $($_.CommandLine), from $q $((Get-Process -Id $q -ErrorAction SilentlyContinue).ProcessName)" }
  if ((Explorers).Count) { Windows "Explorer came" }
  Look "after Settings" 1
  [Pc]::Press(0x10)
  # Another program opens an app of Windows: nobody has asked us first.
  $seen = @(); $t.Restart(); Start-Process cmd "/c start calculator:" -WindowStyle Hidden; $there = $false
  while ($t.Elapsed.TotalSeconds -lt 55 -and -not $there) {
    $there = (Framed "Calculator") -or (Named "CalcFrame").Count
    $now = @([Pc]::List() | ForEach-Object { $p = $_ -split "\|"; "$((Get-Process -Id $p[0] -ErrorAction SilentlyContinue).ProcessName) $($p[1]) $($p[2]) $($p[3])" })
    $now += @(Get-Process CalculatorApp, ApplicationFrameHost, ShellAppRuntime -ErrorAction SilentlyContinue | ForEach-Object { "process $($_.ProcessName)" })
    foreach ($k in $now) { if ($seen -notcontains $k) { $seen += $k; Write-Host ("      {0,6} ms  {1}" -f $t.ElapsedMilliseconds, $k) } }
    Start-Sleep -Milliseconds 100
    if ($t.ElapsedMilliseconds -lt 5000) { [Pc]::Press(0x10) }
  }
  Check "an app of Windows opens for another program, after $($t.ElapsedMilliseconds) ms" $there; Shot "calculator"
  Get-Process CalculatorApp, win32calc -ErrorAction SilentlyContinue | Stop-Process -Force
  # The first questions of a new machine take the keys while their page is in front.
  Calm; Start-Sleep 3; Say "      in front: $((Get-Process -Id ([Pc]::Front()) -ErrorAction SilentlyContinue).ProcessName)"
  $t.Restart(); [Pc]::Press(0x5B, 0x49)
  Check "Settings open a second time" (Until { Framed "Settings" } 25); Say "      after $($t.ElapsedMilliseconds) ms"; Windows "Settings again"
  Ask "--quit"; Plain "quit"
}
if ($Part -eq "kill") {
  Alone; taskkill /F /PID (Main).ProcessId | Out-Null; Plain "the dock ended by the task manager"
  Alone; End-Of @(Main); Plain "the dock killed"; Shot "killed"
  Alone; End-Of (Of "watch"); End-Of @(Main); Plain "the dock and its guard killed" 40
}
if ($Part -eq "crash") {
  Alone; End-Of (Of "watch"); End-Of (Of "ground"); End-Of (Copies); Start-Sleep 8
  Check "nobody was left to bring it back" ((Explorers).Count -eq 0 -and (Test-Path $note))
  Start-Process $Exe; Check "the next Skew goes on without Explorer" (Until { (Of "ground").Count -eq 1 } 15)
  Start-Sleep 62; [Pc]::Crash((Main).ProcessId); Start-Sleep 2
  Check "after a crash it comes up again" (Until { (Main) -and (Of "ground").Count -eq 1 } 20); Start-Sleep 14
  Check "      still without Explorer, with one desktop of ours" ((Main) -and (Of "ground").Count -eq 1 -and (Explorers).Count -eq 0); Shot "crashed"
  [Pc]::Crash((Main).ProcessId); Plain "a second crash right after"
  Alone; End-Of (Of "watch"); End-Of (Of "ground"); End-Of (Copies); Start-Sleep 1
  Ask "--restore"; Plain "--restore, with nothing of Skew left"
}
if ($Part -eq "orphan") {
  # After a crash the next copy cannot be started, and what paints the desktop is gone too: the guard is the last one.
  $dir = Join-Path ([IO.Path]::GetTempPath()) "skew-orphan"; New-Item -ItemType Directory -Force $dir | Out-Null
  Copy-Item $Exe "$dir\skew.exe"; $Exe = "$dir\skew.exe"
  Alone; Start-Sleep 62
  Rename-Item $Exe "skew.gone.exe"; End-Of (Of "ground"); $m = @(Get-CimInstance Win32_Process | Where-Object { $_.Name -like "skew*" -and $_.CommandLine -notmatch " --" })[0]
  [Pc]::Crash($m.ProcessId); Plain "a crash, and Skew cannot be started again"
}
if ($Part -eq "leave") {
  Alone
  Ask "--quit"; Start-Process $Exe
  Check "a restart does not bring Explorer" (-not (Until { (Explorers).Count } 8)); Check "      and our desktop is there" (Until { (Of "ground").Count -eq 1 } 15)
  Ask "--install"; $copy = "$env:LOCALAPPDATA\Programs\Skew\skew.exe"
  Check "the installed copy takes over" (Until { @(Copies | Where-Object { $_.ExecutablePath -eq $copy }).Count -ge 2 } 30); Start-Sleep 6
  Say "      explorers $((Explorers).Count), desktops of ours $((Of "ground").Count)"
  Ask @("--uninstall", "--quiet") $copy
  Plain "uninstalled"; Check "      nothing of Skew runs or is installed" (Until { (Copies).Count -eq 0 -and -not (Test-Path $copy) } 15)
  Alone
  # A second start opens the settings of the first.
  Start-Process $Exe; $e = $null; $t.Restart()
  while (-not $e -and $t.Elapsed.TotalSeconds -lt 15) {
    Start-Sleep -Milliseconds 300; $e = Shown "Run without Explorer"
    # It is on the page about Windows.
    $page = Shown "Windows"
    if (-not $e -and $page) { try { $page.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select() } catch { try { $page.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() } catch { } } }
  }
  Shot "switch"; Check "the switch is in the settings" ($null -ne $e)
  if ($e) { $e.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle() }
  Check "      turning it off brings Explorer" (Until { (Explorers).Count -eq 1 -and -not (Test-Path $note) } 20)
  # Its page with the first questions comes along on a new machine, and the taskbar is built anew when it goes.
  foreach ($i in 1..8) { Start-Sleep 1; Say "      explorers $((Explorers).Count), taskbar seen $(Bar), page $(@(Get-Process WWAHost -ErrorAction SilentlyContinue).Count), grounds $((Of "ground").Count), dock $([bool](Main))" }
  Shot "with-page"; Calm; Start-Sleep 8
  Check "      which stays, behind our dock" ((Explorers).Count -eq 1 -and (Of "ground").Count -eq 0 -and (Main) -and -not (Bar)); Shot "switched-off"
  Ask "--quit"; Plain "quit after that"
  Alone
  Ask "--restore"; Check "--restore beside a running Skew brings Explorer" (Until { (Explorers).Count } 20)
  End-Of (Copies); Ask "--restore"; Plain "at the end"
}
Say "$($failed.Count) failed"; $failed | ForEach-Object { Say "FAIL  $_" }
if ($failed.Count) { exit 1 }
