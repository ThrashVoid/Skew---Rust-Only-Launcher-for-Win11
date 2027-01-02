# Compares Skew with what it takes the place of: the same computer with the plain Windows desktop and with Skew, in turns.
# Memory, processor use at rest, and how long it takes until the picture on the screen is there.
# It presses keys, hides the taskbar and closes task managers, so it is meant for a build machine.
#   pwsh scripts/compare-test.ps1 -Exe target\release\skew.exe -Out compare -Part desktop
# -Part: panels (only how fast Start, search and quick settings are there), desktop (that, memory and rest)
# or programs (task manager, also under load).
# -Old: another skew.exe, an older one, that takes its turn too.
# -First: skew or windows, whichever goes first, so that neither always has the fresh computer.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "compare", [string]$Part = "desktop", [string]$First = "windows", [string]$Old = "", [int]$Rounds = 2, [int]$Times = 6)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
if ($Old) { $Old = (Resolve-Path $Old).Path }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$cores = [Environment]::ProcessorCount

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Threading; using System.Diagnostics; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Pc {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, uint b, out int v, uint f);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr d, IntPtr o);
  [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr d, ref Info i, uint use, out IntPtr bits, IntPtr s, uint o);
  [DllImport("gdi32.dll")] static extern int SetStretchBltMode(IntPtr d, int m);
  [DllImport("gdi32.dll")] static extern bool StretchBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, int sw, int sh, uint op);
  [DllImport("gdi32.dll")] static extern bool GdiFlush();
  [DllImport("psapi.dll")] static extern bool GetPerformanceInfo(out Perf p, int size);
  [StructLayout(LayoutKind.Sequential)] struct Info { public int size, w, h; public short planes, bits; public int comp, image, xp, yp, used, important, c0; }
  [StructLayout(LayoutKind.Sequential)] struct Perf { public int cb; public UIntPtr commit, limit, peak, total, available, cache, kernel, paged, nonpaged, page; public int handles, processes, threads; }

  public static int Animations() { int v; SystemParametersInfo(0x1042, 0, out v, 0); return v; }
  // Megabytes promised to programs, and megabytes free.
  public static double[] Memory() {
    Perf p; GetPerformanceInfo(out p, Marshal.SizeOf(typeof(Perf))); double page = (double)p.page / 1048576;
    return new[] { (double)p.commit * page, (double)p.available * page };
  }
  public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
  public static IntPtr[] Windows(uint of, string kind) {
    var v = new List<IntPtr>();
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid); if (pid != of || !IsWindowVisible(h)) return true;
      var s = new StringBuilder(128); GetClassName(h, s, 128); if (kind == "" || s.ToString() == kind) v.Add(h);
      return true;
    }, IntPtr.Zero);
    return v.ToArray();
  }
  public static void Close(IntPtr h) { PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }

  // Films the screen, a quarter as wide and high, while something is done, and tells when the picture changed.
  const int W = 256, H = 192;
  static readonly List<byte[]> film = new List<byte[]>(); static readonly List<double> at = new List<double>();
  static volatile bool on; static Thread thread; static Stopwatch clock; static double start;
  static void Shoot() {
    IntPtr screen = GetDC(IntPtr.Zero), dc = CreateCompatibleDC(screen), bits;
    var i = new Info { size = 40, w = W, h = -H, planes = 1, bits = 32 };
    SelectObject(dc, CreateDIBSection(screen, ref i, 0, out bits, IntPtr.Zero, 0)); SetStretchBltMode(dc, 3);
    var b = System.Windows.Forms.Screen.PrimaryScreen.Bounds;
    while (on) {
      double t = clock.Elapsed.TotalMilliseconds;
      StretchBlt(dc, 0, 0, W, H, screen, 0, 0, b.Width, b.Height, 0x00CC0020); GdiFlush();
      var f = new byte[W * H * 4]; Marshal.Copy(bits, f, 0, f.Length);
      // What is in the picture was on the screen at the latest when the copy was done.
      lock (film) { film.Add(f); at.Add((t + clock.Elapsed.TotalMilliseconds) / 2); }
      Thread.Sleep(4);
    }
  }
  public static void Film() { film.Clear(); at.Clear(); clock = Stopwatch.StartNew(); on = true; thread = new Thread(Shoot); thread.Priority = ThreadPriority.AboveNormal; thread.Start(); Thread.Sleep(250); }
  public static void Now() { start = clock.Elapsed.TotalMilliseconds; }
  static bool Same(byte[] a, byte[] b, int p) { return Math.Abs(a[p] - b[p]) + Math.Abs(a[p + 1] - b[p + 1]) + Math.Abs(a[p + 2] - b[p + 2]) <= 30; }
  // Milliseconds until the first change, until 90 of 100 changed points are as they stay, how much of the screen changed, and between two pictures.
  public static double[] Cut() {
    on = false; thread.Join();
    int n = film.Count, before = 0; while (before + 1 < n && at[before + 1] < start) before++;
    var a = film[before]; var z = film[n - 1]; var points = new List<int>();
    for (int p = 0; p < a.Length; p += 4) if (!Same(a, z, p)) points.Add(p);
    double share = points.Count / (double)(W * H), first = -1, done = -1;
    if (share < 0.02) return new[] { -1, -1, share, 0 };
    for (int f = before + 1; f < n; f++) {
      int moved = 0, right = 0; foreach (int p in points) { if (!Same(film[f], a, p)) moved++; if (Same(film[f], z, p)) right++; }
      if (first < 0 && moved > points.Count * 0.05) first = at[f] - start;
      if (right < points.Count * 0.9) done = -1; else if (done < 0) done = at[f] - start;
    }
    return new[] { first, done, share, (at[n - 1] - at[0]) / (n - 1) };
  }
  static void Down(byte k) { keybd_event(k, 0, 0, UIntPtr.Zero); }
  static void Up(byte k) { keybd_event(k, 0, 2, UIntPtr.Zero); }
  // The clock starts where the shortcut is complete: Win alone counts once it is let go.
  public static void Press(byte with, byte key) {
    if (with == 0) { Down(key); Thread.Sleep(30); Now(); Up(key); return; }
    Down(with); Thread.Sleep(30); Now(); Down(key); Thread.Sleep(30); Up(key); Thread.Sleep(30); Up(with);
  }
}
"@ -ReferencedAssemblies System.Windows.Forms, System.Windows.Forms.Primitives, System.Drawing.Primitives, System.Collections, System.Threading, System.Threading.Thread, System.Diagnostics.Process, System.ComponentModel.Primitives, System.Runtime.InteropServices

$clock = [Diagnostics.Stopwatch]::StartNew()
function Say($t) { $t = "{0,4:n0} s  {1}" -f $clock.Elapsed.TotalSeconds, $t; Write-Host $t; Add-Content "$Out\report.txt" $t }
# One line for whoever puts several computers together.
function Row($h) { $t = "DATA " + ($h | ConvertTo-Json -Compress); Write-Host $t; Add-Content "$Out\data.txt" $t }
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
}
function Bar { foreach ($e in Get-Process explorer -ErrorAction SilentlyContinue) { if ([Pc]::Windows($e.Id, "Shell_TrayWnd").Count) { return $true } }; $false }
function Until($what, $seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return $true }; Start-Sleep -Milliseconds 50 }
  $false
}
# On a new machine Start and the setup page open by themselves.
function Calm {
  Get-Process wsl, WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  foreach ($i in 1..4) {
    if ((Get-Process -Id ([Pc]::Front()) -ErrorAction SilentlyContinue).ProcessName -notmatch "StartMenu|SearchHost|ShellExperience|ShellHost") { return }
    [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep -Milliseconds 700
  }
}
function Middle($v) { $s = @($v | Sort-Object); if ($s.Count % 2) { $s[($s.Count - 1) / 2] } else { ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2 } }

# The programs that make up the desktop of Windows.
$desktop = "explorer", "StartMenuExperienceHost", "SearchHost", "ShellExperienceHost", "ShellHost", "Widgets", "WidgetService", "WidgetBoard", "TextInputHost", "sihost", "CrossDeviceResume"
# Megabytes and processor seconds of each group, together.
function Groups {
  $own = @{}; Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $own[[int]$_.IDProcess] = $_.WorkingSetPrivate / 1MB }
  $g = @{}; foreach ($n in "windows", "skew", "dwm", "taskmgr") { $g[$n] = @{ ram = 0.0; private = 0.0; cpu = 0.0 } }
  foreach ($p in Get-CimInstance Win32_Process) {
    $n = $p.Name -replace "\.exe$"
    $to = if ($n -eq "skew") { "skew" } elseif ($n -eq "dwm") { "dwm" } elseif ($n -eq "Taskmgr") { "taskmgr" } elseif ($desktop -contains $n) { "windows" } else { continue }
    $g[$to].ram += $own[[int]$p.ProcessId]; $g[$to].private += $p.PrivatePageCount / 1MB
    $g[$to].cpu += ($p.KernelModeTime + $p.UserModeTime) / 1e7
  }
  $g
}
# Processor use of the groups over some seconds, in % of one core.
function Rest($seconds) {
  $a = Groups; $t = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep $seconds; $b = Groups; $s = $t.Elapsed.TotalSeconds
  $r = @{}; foreach ($k in $a.Keys) { $r[$k] = [Math]::Round(($b[$k].cpu - $a[$k].cpu) / $s * 100, 3) }
  $r
}

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-compare"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"

$os = Get-CimInstance Win32_OperatingSystem
$kind = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm" } else { "x64" }
Say "$($os.Caption) $($os.Version) $kind, $cores cores, $([int]($os.TotalVisibleMemorySize / 1024)) MB, animations $([Pc]::Animations()), $First first"
# The setup page of a new Windows 11 keeps the taskbar away until Explorer starts again.
foreach ($i in 1..4) {
  Calm; Start-Sleep 5
  if ((Bar) -and -not (Get-Process WWAHost -ErrorAction SilentlyContinue)) { break }
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
  $null = Until { Bar } 20
}
if (-not (Bar)) { Say "There is no Windows taskbar here, so nothing can be compared."; exit 3 }

function Enter($state) {
  if (($state -ne "windows") -and (Bar)) {
    Start-Process $(if ($state -eq "old") { $Old } else { $Exe })
    if (-not (Until { -not (Bar) } 20)) { throw "Skew did not come up" }
  } elseif ($state -eq "windows" -and (Get-Process skew -ErrorAction SilentlyContinue)) {
    $null = (Start-Process $Exe "--quit" -PassThru).WaitForExit(20000)
    if (-not (Until { Bar } 20)) { throw "the taskbar did not come back" }
  }
}
function Look($state, $round, $when) {
  $m = [Pc]::Memory(); $g = Groups; $r = Rest 15
  $d = [ordered]@{ os = $kind; first = $First; what = "desktop"; state = $state; round = $round; when = $when; commit = [int]$m[0]; free = [int]$m[1] }
  foreach ($k in "windows", "skew", "dwm") { $d["${k}_ram"] = [Math]::Round($g[$k].ram, 1); $d["${k}_private"] = [Math]::Round($g[$k].private, 1); $d["${k}_cpu"] = $r[$k] }
  Row $d
}
$order = if ($First -eq "skew") { "skew", "windows" } else { "windows", "skew" }
if ($Old -and $Part -ne "programs") { $order = if ($First -eq "skew") { "skew", "windows", "old" } else { "old", "windows", "skew" } }
$took = @{}

if ($Part -in "desktop", "panels") {
  $places = [ordered]@{ start = 0, 0x5B; search = 0x5B, 0x53; quick = 0x5B, 0x41 }
  foreach ($round in 1..$Rounds) {
    foreach ($state in $order) {
      Say "$state, round $round"
      Enter "windows"; Enter $state; Calm; Start-Sleep $(if ($Part -eq "panels") { 8 } else { 20 }); Calm
      if ($round -eq 1) { Shot "$state-desktop" }
      if ($Part -eq "desktop") { Look $state $round "fresh" }
      foreach ($p in $places.Keys) {
        foreach ($i in 1..$Times) {
          Calm
          [Pc]::Film(); [Pc]::Press($places[$p][0], $places[$p][1]); Start-Sleep -Milliseconds 1700; $c = [Pc]::Cut()
          if ($round -eq 1 -and $i -eq 2) { Shot "$state-$p" }
          Row ([ordered]@{ os = $kind; first = $First; what = $p; state = $state; round = $round; i = $i; begun = [int]$c[0]; done = [int]$c[1]; share = [Math]::Round($c[2], 3); step = [Math]::Round($c[3], 1) })
          if ($c[1] -ge 0) { $took["$p $state"] = @($took["$p $state"] | Where-Object { $_ }) + $c[1] }
          [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep -Milliseconds 900
          # Windows' search needs a second one when it kept something typed.
          Calm
        }
      }
      if ($Part -eq "desktop") { Start-Sleep 8; Look $state $round "used" }
    }
  }
  Enter "windows"
  foreach ($p in $places.Keys) { Say ("{0,-7} {1}" -f $p, (($order | ForEach-Object { "$_ $([int](Middle $took["$p $_"])) ms" }) -join ", ")) }
}

if ($Part -eq "programs") {
  # Each stands for one kind of window: how to start it, how to find it, and whose memory it takes.
  $programs = @{
    tasks = @{ windows = { [Diagnostics.Process]::Start("$env:SystemRoot\System32\Taskmgr.exe") }; skew = { [Diagnostics.Process]::Start($Exe, "--tasks") }; name = "Taskmgr"; kind = "" }
    files = @{ windows = { [Diagnostics.Process]::Start("$env:SystemRoot\explorer.exe", "$env:SystemRoot") }; skew = { [Diagnostics.Process]::Start($Exe, "--files `"$env:SystemRoot`"") }; name = "explorer"; kind = "CabinetWClass" }
  }
  function Seen($p, $state) {
    $v = $programs[$p]; $n = if ($state -eq "skew") { "skew" } else { $v.name }; $k = if ($state -eq "skew") { "" } else { $v.kind }
    @(Get-Process $n -ErrorAction SilentlyContinue | ForEach-Object { [Pc]::Windows($_.Id, $k) })
  }
  function Shut($p, $state) {
    Seen $p $state | ForEach-Object { [Pc]::Close($_) }
    if (-not (Until { (Seen $p $state).Count -eq 0 } 8)) { Say "      $state $p did not close"; if ($state -eq "skew") { Get-Process skew -ErrorAction SilentlyContinue | Stop-Process -Force } elseif ($p -eq "tasks") { Get-Process Taskmgr -ErrorAction SilentlyContinue | Stop-Process -Force } }
    Start-Sleep 1
  }
  function Time($p, $state, $wait) {
    Calm; [Pc]::Film(); [Pc]::Now(); $null = & $programs[$p][$state]; Start-Sleep -Milliseconds $wait; [Pc]::Cut()
  }
  function Put($what, $p, $state, $round, $i, $c) {
    Row ([ordered]@{ os = $kind; first = $First; what = $what; of = $p; state = $state; round = $round; i = $i; begun = [int]$c[0]; done = [int]$c[1]; share = [Math]::Round($c[2], 3); step = [Math]::Round($c[3], 1) })
  }
  # Both on the plain desktop, so that only the program itself differs.
  foreach ($round in 1..$Rounds) {
    foreach ($p in @("tasks")) { # files: the explorer is a program of its own now, built elsewhere
      foreach ($state in $order) {
        Say "$p of $state, round $round"
        foreach ($i in 1..$Times) {
          Put "open" $p $state $round $i (Time $p $state 3500)
          if ($round -eq 1 -and $i -eq 2) { Shot "$state-$p" }
          if ($i -lt $Times) { Shut $p $state }
        }
        # The last one stays for its memory and its appetite.
        Start-Sleep 5
        $whose = if ($state -eq "skew") { "skew" } elseif ($p -eq "tasks") { "taskmgr" } else { "windows" }
        $g = Groups; $r = Rest 15
        $d = [ordered]@{ os = $kind; first = $First; what = "cost"; of = $p; state = $state; round = $round; ram = [Math]::Round($g[$whose].ram, 1); private = [Math]::Round($g[$whose].private, 1); cpu = $r[$whose]; dwm_cpu = $r["dwm"] }
        if ($p -eq "tasks") {
          Seen $p $state | ForEach-Object { $null = [Pc]::ShowWindow($_, 6) }; Start-Sleep 3
          $d["cpu_away"] = (Rest 10)[$whose]
        }
        Shut $p $state
        if ($whose -eq "windows") { Start-Sleep 3; $h = Groups; $d["ram_closed"] = [Math]::Round($h[$whose].ram, 1); $d["private_closed"] = [Math]::Round($h[$whose].private, 1) }
        Row $d
      }
    }
  }
  Say "On a computer that is out of breath"
  $many = 1..($cores * 4) | ForEach-Object { Start-Process pwsh "-NoProfile -Command `"while (1) {}`"" -WindowStyle Hidden -PassThru }
  Start-Sleep 12
  foreach ($i in 1..4) { foreach ($state in $order) { Put "load" "tasks" $state 1 $i (Time "tasks" $state 9000); Shut "tasks" $state } }
  $many | ForEach-Object { try { $_.Kill() } catch {} }
}
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
Say "done"
