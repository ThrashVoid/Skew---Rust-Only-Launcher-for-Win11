# Uses Skew with nothing but the mouse, as people do: the dock, Start, its menus, and every window it opens.
# Other tests press buttons the way a screen reader does, which says nothing about whether a real click arrives.
#   pwsh scripts/mouse-test.ps1 -Exe target\release\skew.exe -Out shots -Scale 150
# -Scale is the size of everything on the screen in percent. It changes the screen, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "mouse-test", [int]$Scale = 100)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class Hand {
  delegate bool Each(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct Spot { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct Box { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box b);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint what, int x, int y, int data, UIntPtr extra);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Spot p);
  // Windows Server shows no animations unless it is asked to, and then the mark on Start has to rest.
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint what, uint n, IntPtr v, uint how);
  public static void Animations() { SystemParametersInfo(0x1043, 0, (IntPtr)1, 2); }
  // In real pixels, whatever the scale.
  public static void Real() { SetThreadDpiAwarenessContext((IntPtr)(-4)); }
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  public static int[] Screen() { Real(); return new[] { GetSystemMetrics(0), GetSystemMetrics(1) }; }
  static void Do(uint what) { mouse_event(what, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(50); }
  static void Go(int x, int y) { Real(); SetCursorPos(x - 3, y - 2); Thread.Sleep(40); SetCursorPos(x, y); Thread.Sleep(120); }
  public static void Click(int x, int y) { Go(x, y); Do(2); Do(4); }
  public static void Right(int x, int y) { Go(x, y); Do(8); Do(16); }
  public static void Twice(int x, int y) { Go(x, y); Do(2); Do(4); Do(2); Do(4); }
  public static void Point(int x, int y) { Go(x, y); }
  public static void Away() { Real(); SetCursorPos(400, 5); }
  public static void Drag(int x, int y, int tx, int ty) {
    Go(x, y); Do(2);
    for (int i = 1; i <= 12; i++) { SetCursorPos(x + (tx - x) * i / 12, y + (ty - y) * i / 12); Thread.Sleep(30); }
    Thread.Sleep(150); Do(4);
  }
  public static string Under(int x, int y) {
    Real(); var h = WindowFromPoint(new Spot { X = x, Y = y }); uint pid; GetWindowThreadProcessId(h, out pid);
    var c = new StringBuilder(128); GetClassName(h, c, 128); return pid + " " + c;
  }
  public static IntPtr Window(uint of) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid); if (pid != of || !IsWindowVisible(h)) return true;
      var c = new StringBuilder(128); GetClassName(h, c, 128); if (c.ToString() != "SkewWindow") return true;
      found = h; return false;
    }, IntPtr.Zero);
    return found;
  }
  public static string Title(IntPtr h) { var t = new StringBuilder(260); GetWindowText(h, t, 260); return t.ToString(); }
  public static int[] Place(IntPtr h) { Real(); Box b; GetWindowRect(h, out b); return new[] { b.L, b.T, b.R - b.L, b.B - b.T }; }
  public static uint Dpi(IntPtr h) { Real(); return GetDpiForWindow(h); }

  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name; public short Spec, Driver, Size, Extra; public int Fields, X, Y, Turn, Fixed; public short Color, Duplex, YRes, TT, Collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form; public short Log; public int Bits, W, H, Flags, Hz, A, B, C, D, E, F, G, I;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref Mode m, int how);
  public static int Size(int w, int h) { var m = new Mode(); m.Size = (short)Marshal.SizeOf(typeof(Mode)); m.W = w; m.H = h; m.Fields = 0x180000; return ChangeDisplaySettings(ref m, 0); }
  [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint what, out uint paths, out uint modes);
  [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint what, ref uint n, byte[] paths, ref uint m, byte[] modes, IntPtr topology);
  [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(byte[] ask);
  [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(byte[] ask);
  // As in the settings of Windows, at once. Windows has no documented way.
  public static string Scale(int percent) {
    int[] steps = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
    uint n, m; int e = GetDisplayConfigBufferSizes(2, out n, out m); if (e != 0) return "no screens: " + e;
    var p = new byte[n * 72]; var q = new byte[m * 64];
    e = QueryDisplayConfig(2, ref n, p, ref m, q, IntPtr.Zero); if (e != 0 || n == 0) return "no screens: " + e;
    var ask = new byte[32]; BitConverter.GetBytes(-3).CopyTo(ask, 0); BitConverter.GetBytes(32).CopyTo(ask, 4); Array.Copy(p, 0, ask, 8, 12);
    e = DisplayConfigGetDeviceInfo(ask); if (e != 0) return "the scale cannot be read: " + e;
    int least = BitConverter.ToInt32(ask, 20), most = BitConverter.ToInt32(ask, 28), want = Array.IndexOf(steps, percent) + least;
    if (want > most) return "at most " + steps[most - least];
    var set = new byte[24]; BitConverter.GetBytes(-4).CopyTo(set, 0); BitConverter.GetBytes(24).CopyTo(set, 4); Array.Copy(p, 0, set, 8, 12); BitConverter.GetBytes(want).CopyTo(set, 20);
    e = DisplayConfigSetDeviceInfo(set); return e == 0 ? "" : "the scale cannot be set: " + e;
  }
}
"@
$failed = @()
$clock = [Diagnostics.Stopwatch]::StartNew()
function Say($t) { $t = "{0,4:n0} s  {1}" -f $clock.Elapsed.TotalSeconds, $t; Write-Host $t; Add-Content "$Out\report.txt" $t }
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name; Shot "fail-$($failed.Count)" } }
function Shot($name) {
  try {
    $w, $t = [Hand]::Screen()
    $i = New-Object Drawing.Bitmap $w, $t
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $i.Size)
    $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
  } catch { Say "      no picture of ${name}: $_" }
}
function Wait($seconds, [scriptblock]$for) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  do { if (& $for) { return $true }; Start-Sleep -Milliseconds 60 } while ($t.Elapsed.TotalSeconds -lt $seconds)
  $false
}
$ui = [Windows.Automation.AutomationElement]
$all = [Windows.Automation.Condition]::TrueCondition
function Things($id) {
  $ours = New-Object Windows.Automation.PropertyCondition ($ui::ProcessIdProperty), ([int]$id)
  foreach ($w in $ui::RootElement.FindAll("Children", $ours)) { try { $w.FindAll("Descendants", $all) } catch { } }
}
# Where something with this name is, in the middle. The name may end in a star. Nothing is pressed this way, only found.
function Where-Is($id, $name, $seconds = 5) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  do {
    foreach ($e in Things $id) {
      try { $r = $e.Current.BoundingRectangle; if ($e.Current.Name -like $name -and $r.Width -gt 0) { return [int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2) } } catch { }
    }
    Start-Sleep -Milliseconds 100
  } while ($t.Elapsed.TotalSeconds -lt $seconds)
  $null
}
function There($id, $name, $seconds = 5) { $null -ne (Where-Is $id $name $seconds) }
function Names($id) { @(Things $id | ForEach-Object { try { $_.Current.Name } catch { } } | Where-Object { $_ } | Select-Object -Unique -First 40) -join " | " }
function Point($id, $name, $how = "Click") {
  $p = Where-Is $id $name
  if (-not $p) { Say "      nothing here is called ${name}: $(Names $id)"; return $false }
  $under = [Hand]::Under($p[0], $p[1])
  if ($under -notmatch "^$id ") { Say "      over ${name}: $under ($((Get-Process -Id ($under -split ' ')[0] -ErrorAction SilentlyContinue).ProcessName))" }
  [Hand]::$how($p[0], $p[1]); Start-Sleep -Milliseconds 700
  $true
}
function Parts($option) { @(Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -match $option } | ForEach-Object { [int]$_.ProcessId }) }
function Window($id) { $null = Wait 20 { [Hand]::Window($id) -ne [IntPtr]::Zero }; [Hand]::Window($id) }

# The questions of a new machine cover everything.
foreach ($i in 1..3) { Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 4 }
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 10 }
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
if ($Scale -ne 100) {
  $no = [Hand]::Size(1920, 1080); Start-Sleep 2
  $why = [Hand]::Scale($Scale); Start-Sleep 4
  Say "      1920 x 1080: $(if ($no) { "no, $no" } else { "yes" }); $Scale %: $(if ($why) { $why } else { "yes" })"
}

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-mouse-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`n[look]`ndark_icons = $(if ($Scale -eq 100) { "false" } else { "true" })"
$dir = Join-Path ([IO.Path]::GetTempPath()) "skew mouse"
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$dir\Inside" | Out-Null
[IO.File]::WriteAllText("$dir\one.txt", "first"); [IO.File]::WriteAllText("$dir\two.txt", "second")

# From here on in real pixels, also what Windows says about places.
[Hand]::Real()
Say "The dock"
[Hand]::Animations()
Start-Process $Exe
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 6
# With a space, because the folder may have such a name.
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
Say "      on it: $(Names $dock)"
Shot "1-dock"
# How much of the mark on Start looks different a moment later.
function Turning($at) {
  $n = [int](16 * $Scale / 100); $two = foreach ($i in 1, 2) {
    $b = New-Object Drawing.Bitmap (2 * $n), (2 * $n); $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($at[0] - $n, $at[1] - $n, 0, 0, $b.Size); $g.Dispose(); $b; Start-Sleep -Milliseconds 110
  }
  $k = 0
  for ($y = 0; $y -lt 2 * $n; $y += 2) { for ($x = 0; $x -lt 2 * $n; $x += 2) { if ([Math]::Abs($two[0].GetPixel($x, $y).G - $two[1].GetPixel($x, $y).G) -gt 40) { $k++ } } }
  $two | ForEach-Object { $_.Dispose() }; $k / ($n * $n)
}
$at = Where-Is $dock "Start"
if ($at) {
  [Hand]::Point($at[0], $at[1]); Start-Sleep -Milliseconds 600
  $on = Turning $at; [Hand]::Away(); Start-Sleep 2; $off = Turning $at
  Say ("      the mark: {0:p0} moves under the pointer, {1:p0} without it" -f $on, $off)
  Check "the mark swirls under the pointer, and rests without it" ($on -gt 0.03 -and $off -lt 0.01)
}
$null = Point $dock "Start"
Check "a click opens Start" (There $dock "Search apps, files and the web")
Shot "2-start"
$null = Point $dock "Files"
Check "a click in Start opens the file manager" (Wait 15 { (Parts "--files").Count -eq 1 })
$files = Parts "--files" | Select-Object -First 1
if ($files) {
  $h = Window $files; Start-Sleep 2
  Say "      scale of the window: $([Hand]::Dpi($h) / 96)"
  $null = Point $files "Minimize"
  Check "Minimize" (Wait 3 { [Hand]::IsIconic($h) })
  [Hand]::Away(); Start-Sleep 1
  Say "      on the dock: $(Names $dock)"
  if (-not [Hand]::IsIconic($h)) { [void][Hand]::ShowWindow($h, 6); Start-Sleep 1 }
  $null = Point $dock "*Skew*"
  Check "a click on the dock brings it back" (Wait 3 { -not [Hand]::IsIconic($h) })
  if ([Hand]::IsIconic($h)) { [void][Hand]::ShowWindow($h, 9) }
  Start-Sleep 1
  $null = Point $files "Close"
  Check "Close" (Wait 5 { (Parts "--files").Count -eq 0 })
  Parts "--files" | ForEach-Object { Stop-Process -Id $_ -Force }
}
$null = Point $dock "Start" "Right"
Check "the right button on Start opens its menu" (There $dock "Shut down")
$null = Point $dock "Start" # only closes the menu
Check "a click beside a menu closes it" (-not (There $dock "Shut down" 1))
$null = Point $dock "Quick settings*" "Right"
Check "the right button opens the menu of the dock" (There $dock "What is on the bar")
Shot "3-menu"
$null = Point $dock "Settings"
Check "a click in the menu opens Settings" (There $dock "Appearance")
$null = Point $dock "Shortcuts"
Check "a click goes to another page" (There $dock "Win + S, Search")
Shot "4-settings"
$null = Point $dock "Quick settings*"
Check "a click opens the quick settings" (There $dock "*olume*")
$null = Point $dock "Quick settings*"

Say "The file manager"
$p = Start-Process $Exe "--files", "`"$dir`"" -PassThru; $id = $p.Id; $h = Window $id; Start-Sleep 2
Shot "5-files"
$home1 = [Hand]::Title($h)
$null = Point $id "Inside" "Twice"
Check "two clicks open a folder" (Wait 5 { [Hand]::Title($h) -like "*Inside*" })
$null = Point $id "Back"
Check "Back" (Wait 5 { [Hand]::Title($h) -eq $home1 })
$null = Point $id "Forward"
Check "Forward" (Wait 5 { [Hand]::Title($h) -like "*Inside*" })
$null = Point $id "Up"
Check "Up" (Wait 5 { [Hand]::Title($h) -eq $home1 })
$null = Point $id "one.txt" "Right"
Shot "6-files-menu"
Check "the right button opens a menu" (There $id "Rename*")
$null = Point $id "Rename*"
[Windows.Forms.SendKeys]::SendWait("^a"); [Windows.Forms.SendKeys]::SendWait("three.txt"); Start-Sleep -Milliseconds 400
$null = Point $id "Rename"
Check "renamed with the mouse" (Wait 6 { Test-Path "$dir\three.txt" })
$a = Where-Is $id "two.txt"; $b = Where-Is $id "Inside"
if ($a -and $b) { [Hand]::Drag($a[0], $a[1], $b[0], $b[1]) }
Check "pulled into a folder" (Wait 6 { Test-Path "$dir\Inside\two.txt" })
Shot "7-files-pulled"
$null = Point $id "Filter this folder"
[Windows.Forms.SendKeys]::SendWait("zzz"); Start-Sleep 1
Check "a click into the field, and it takes letters" (-not (There $id "Inside" 1))
$null = Point $id "Downloads"
Check "a place at the side" (Wait 5 { [Hand]::Title($h) -like "*Downloads*" })
# With the keyboard: Tab to the places at the side, the arrows, Enter.
[Windows.Forms.SendKeys]::SendWait("{TAB}"); Start-Sleep -Milliseconds 400; Shot "8-files-side"
[Windows.Forms.SendKeys]::SendWait("{HOME}{DOWN}{ENTER}")
Check "Tab and the arrows go to another place" (Wait 5 { [Hand]::Title($h) -like "*Desktop*" })
$null = Point $id "Close"
Check "Close" ($p.WaitForExit(5000))
if (-not $p.HasExited) { $p.Kill() }

Say "The top of every window"
foreach ($part in "--files", "--tasks", "--view", "--video", "--debloat", "--wallpaper") {
  $p = Start-Process $Exe $part -PassThru; $id = $p.Id; $h = Window $id; Start-Sleep 3
  if ($h -eq [IntPtr]::Zero) { Check "$part shows a window" $false; continue }
  $null = Point $id "Maximize"; $big = Wait 3 { [Hand]::IsZoomed($h) }
  $null = Point $id "Maximize"; $small = Wait 3 { -not [Hand]::IsZoomed($h) }
  $was = [Hand]::Place($h); $top = [int]($was[1] + 26 * [Hand]::Dpi($h) / 96); $m = Where-Is $id "Minimize"
  if ($m) { $x = $m[0] - [int](40 * [Hand]::Dpi($h) / 96); [Hand]::Drag($x, $top, $x + 60, $top + 40) }
  $moved = Wait 3 { $now = [Hand]::Place($h); $now[0] -ne $was[0] -and $now[1] -ne $was[1] }
  $null = Point $id "Minimize"; $least = Wait 3 { [Hand]::IsIconic($h) }
  [void][Hand]::ShowWindow($h, 9); Start-Sleep 1
  $null = Point $id "Close"; $shut = $p.WaitForExit(8000)
  Check "${part}: maximize $big, back $small, moved $moved, minimize $least, close $shut" ($big -and $small -and $moved -and $least -and $shut)
  if (-not $p.HasExited) { $p.Kill() }
}

Say "The end"
$null = Point $dock "Quick settings*" "Right"
$null = Point $dock "Quit"
Check "Quit in the menu of the dock" (Wait 10 { -not (Get-Process -Id $dock -ErrorAction SilentlyContinue) })
Start-Process $Exe "--quit" -Wait
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
