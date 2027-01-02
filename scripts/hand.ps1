# What the tests with the real pointer share: the mouse, the screen, and finding things by their names. Loaded with a dot in front,
# by a script that has $Out, the folder for its pictures and report.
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
  public static void Wheel(int x, int y, int notches) { Go(x, y); mouse_event(0x800, 0, 0, notches * 120, UIntPtr.Zero); }
  public static void Point(int x, int y) { Go(x, y); }
  public static void Away() { Real(); SetCursorPos(400, 5); }
  public static void Drag(int x, int y, int tx, int ty) {
    Go(x, y); Do(2); Thread.Sleep(150);
    for (int i = 1; i <= 24; i++) { SetCursorPos(x + (tx - x) * i / 24, y + (ty - y) * i / 24); Thread.Sleep(30); }
    Thread.Sleep(300); Do(4);
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll", EntryPoint = "IsWindowVisible")] static extern bool Seen(IntPtr h);
  // Pulls files. A hand lets go once it sees them hang on the pointer: how many milliseconds that took, or -1 if they never did.
  public static int Pull(int x, int y, int tx, int ty) {
    Go(x, y); Do(2); Thread.Sleep(150);
    var t = System.Diagnostics.Stopwatch.StartNew(); int hang = -1;
    for (int i = 1; i <= 24; i++) { SetCursorPos(x + (tx - x) * i / 24, y + (ty - y) * i / 24); Thread.Sleep(30); }
    while (t.ElapsedMilliseconds < 5000) {
      var h = FindWindow("SysDragImage", null);
      if (h != IntPtr.Zero && Seen(h)) { hang = (int)t.ElapsedMilliseconds; break; }
      SetCursorPos(tx + (int)(t.ElapsedMilliseconds / 50 % 2), ty); Thread.Sleep(20);
    }
    Thread.Sleep(400); Do(4); return hang;
  }
  public static string Under(int x, int y) {
    Real(); var h = WindowFromPoint(new Spot { X = x, Y = y }); uint pid; GetWindowThreadProcessId(h, out pid);
    var c = new StringBuilder(128); GetClassName(h, c, 128); return pid + " " + c;
  }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  public static string Front() {
    var h = GetForegroundWindow(); uint pid; GetWindowThreadProcessId(h, out pid);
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
  // The first window with a title, of a program that is not made with crates/window.
  public static IntPtr Titled(uint of) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid != of || !IsWindowVisible(h) || Title(h).Length == 0) return true; found = h; return false; }, IntPtr.Zero);
    return found;
  }
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Spot p);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Box b);
  // Where the inside of a window begins on the screen, and its size.
  public static int[] Inside(IntPtr h) { Real(); var p = new Spot(); ClientToScreen(h, ref p); Box b; GetClientRect(h, out b); return new[] { p.X, p.Y, b.R, b.B }; }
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
# The file explorer is a program of its own, which `skew.exe --files` starts.
function Explorer($seconds = 20) {
  $null = Wait $seconds { @(Get-Process skewfiles -ErrorAction SilentlyContinue | Where-Object { [Hand]::Titled($_.Id) -ne [IntPtr]::Zero }).Count -gt 0 }
  $p = Get-Process skewfiles -ErrorAction SilentlyContinue | Where-Object { [Hand]::Titled($_.Id) -ne [IntPtr]::Zero } | Select-Object -First 1
  if ($p) { [Hand]::Titled($p.Id) } else { [IntPtr]::Zero }
}
# Its things have no names for others, so they are found by their place, in points from the corner of the window.
function At($h, $x, $y, $how = "Click") { $b = [Hand]::Inside($h); $k = [Hand]::Dpi($h) / 96; [Hand]::$how([int]($b[0] + $x * $k), [int]($b[1] + $y * $k)); Start-Sleep -Milliseconds 700 }
# 0 closes, 1 maximizes, 2 minimizes: the buttons of its title bar from the right, 34 points wide each.
function Caption($h, $button) { $b = [Hand]::Inside($h); At $h ($b[2] * 96 / [Hand]::Dpi($h) - 17 - 34 * $button) 20 }
# The questions of a new machine cover everything.
foreach ($i in 1..3) { Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 4 }
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep 10 }
[Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep 1
