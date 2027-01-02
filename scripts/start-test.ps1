# Start with the real mouse and the Windows key: it has to come out of its own button wherever that is, leave everything
# else on the dock where it was, and scroll without holding still or jumping. With new settings and with those of somebody
# who has had Skew for a while, at both edges, hidden and shown.
#   pwsh scripts/start-test.ps1 -Exe target\release\skew.exe -Out shots
# It changes the size of the screen, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "start-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class Roll {
  [DllImport("user32.dll")] static extern void mouse_event(uint what, int x, int y, int data, UIntPtr extra);
  [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint how, UIntPtr extra);
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr d);
  [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr d, ref Info i, uint u, out IntPtr bits, IntPtr s, uint o);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr d, IntPtr o);
  [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint how);
  [StructLayout(LayoutKind.Sequential)] struct Info { public int Size, W, H; public short Planes, Bits; public int Comp, Img, XP, YP, Used, Imp, C; }
  public static void Win() { keybd_event(0x5B, 0, 0, UIntPtr.Zero); Thread.Sleep(40); keybd_event(0x5B, 0, 2, UIntPtr.Zero); }
  public static void Escape() { keybd_event(0x1B, 0, 0, UIntPtr.Zero); Thread.Sleep(40); keybd_event(0x1B, 0, 2, UIntPtr.Zero); }
  public static void Tap() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(20); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  // Turns the wheel under the pointer while it films a part of the screen, and tells how far the list moved from picture to picture.
  // Returns: how far in all, the longest it held still on the way in ms, the farthest it went back, pictures, and the share it had done when the wheel stopped.
  public static List<string> Log = new List<string>();
  public static double[] Turn(int x, int y, int w, int h, int steps, int delta, int every) {
    var screen = GetDC(IntPtr.Zero); var dc = CreateCompatibleDC(screen);
    var i = new Info { Size = 40, W = w, H = -h, Planes = 1, Bits = 32 }; IntPtr bits;
    SelectObject(dc, CreateDIBSection(dc, ref i, 0, out bits, IntPtr.Zero, 0));
    var pics = new List<int[]>(); var at = new List<double>(); var raw = new int[w * h];
    var clock = System.Diagnostics.Stopwatch.StartNew(); double stopped = 0;
    var hand = new Thread(() => {
      Thread.Sleep(150);
      double next = clock.Elapsed.TotalMilliseconds;
      for (int n = 0; n < steps; n++) { mouse_event(0x800, 0, 0, delta, UIntPtr.Zero); next += every; while (clock.Elapsed.TotalMilliseconds < next) Thread.Sleep(1); }
      stopped = clock.Elapsed.TotalMilliseconds;
    });
    hand.Start();
    while (stopped == 0 || clock.Elapsed.TotalMilliseconds < stopped + 700) {
      BitBlt(dc, 0, 0, w, h, screen, x, y, 0x00CC0020); at.Add(clock.Elapsed.TotalMilliseconds);
      Marshal.Copy(bits, raw, 0, raw.Length);
      var small = new int[h * 32]; // 32 places in each line, as brightness
      for (int r = 0; r < h; r++) for (int c = 0; c < 32; c++) small[r * 32 + c] = (raw[r * w + c * w / 32] >> 8) & 255;
      pics.Add(small); Thread.Sleep(4);
    }
    int way = delta < 0 ? 1 : -1; double sum = 0, back = 0; var where = new List<double> { 0 };
    for (int n = 1; n < pics.Count; n++) {
      int best = 0; double least = double.MaxValue;
      for (int s = 0; s <= h * 2 / 3; s++) foreach (int d in s == 0 ? new[] { 0 } : new[] { s, -s }) {
        long off = 0; int rows = 0;
        for (int r = Math.Max(0, -d); r < Math.Min(h, h - d); r += 2) { rows++; for (int c = 0; c < 32; c++) off += Math.Abs(pics[n - 1][(r + d) * 32 + c] - pics[n][r * 32 + c]); }
        double each = (double)off / rows + s * 0.002; if (each < least - 1e-9) { least = each; best = d; }
      }
      best *= way; sum += best; back = Math.Min(back, best); where.Add(sum);
    }
    double still = 0, since = -1, done = 0; var line = "";
    for (int n = 1; n < where.Count; n++) {
      line += (int)at[n] + ":" + (int)where[n] + " ";
      if (at[n] <= stopped) done = where[n] / Math.Max(1, sum);
      bool amid = where[n] > sum * 0.03 && where[n] < sum * 0.97;
      if (amid && where[n] == where[n - 1]) { if (since < 0) since = at[n - 1]; still = Math.Max(still, at[n] - since); } else since = -1;
    }
    Log.Add(line);
    return new[] { sum, still, -back, pics.Count, done };
  }
}
"@
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-start-test"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Skew start test"
# A machine for builds has few apps, and a short list does not scroll.
New-Item -ItemType Directory -Force $menu | Out-Null
$shell = New-Object -ComObject WScript.Shell
foreach ($i in 1..60) { $l = $shell.CreateShortcut("$menu\Made up $i.lnk"); $l.TargetPath = "$env:WINDIR\System32\cmd.exe"; $l.Arguments = "/c rem $i"; $l.Save() }

function Boxes($id, $name) {
  foreach ($e in Things $id) { try { $r = $e.Current.BoundingRectangle; if ($e.Current.Name -eq $name -and $r.Width -gt 0) { , @([int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height) } } catch { } }
}
# The button and the panel have the same name. The panel is the large one.
function Button($id) { Boxes $id "Start" | Where-Object { $_[3] -lt 150 } | Select-Object -First 1 }
function Panel($id) { Boxes $id "Start" | Where-Object { $_[3] -gt 250 } | Select-Object -First 1 }
function Row($id) { foreach ($n in "Clock and status", "Pill", "Apps", "Memory", "Processor", "Disks") { Boxes $id $n | Where-Object { $_[3] -lt 150 } | Select-Object -First 1 | ForEach-Object { "$n $($_ -join ',')" } } }

# Clicks where the pointer is and puts twelve pictures of the next moments side by side.
function Film($name, $x, $y, $w, $h) {
  $one = foreach ($i in 1..12) { New-Object Drawing.Bitmap $w, $h }; $g = @($one | ForEach-Object { [Drawing.Graphics]::FromImage($_) }); $when = @()
  $c = [Diagnostics.Stopwatch]::StartNew(); [Roll]::Tap()
  foreach ($i in 0..11) { $when += $c.ElapsedMilliseconds; $g[$i].CopyFromScreen($x, $y, 0, 0, $one[$i].Size) }
  $s = New-Object Drawing.Bitmap ($w * 2), ([int]($h * 2 / 3)); $d = [Drawing.Graphics]::FromImage($s)
  foreach ($i in 0..11) { $d.DrawImage($one[$i], [int](($i % 6) * $w / 3), [int]([Math]::Floor($i / 6) * $h / 3), [int]($w / 3), [int]($h / 3)) }
  $s.Save("$Out\$name.png"); Say "      ${name}: at $($when -join ', ') ms"
}

$plain = "[general]`nwelcomed = true`nupdates = false"
# What 0.1.2 left behind for somebody who has moved the dock and the sections.
$old = @"
[general]
language = "auto"
name = "Somebody"
size = "normal"
replace_taskbar = true
win_key = true
alt_tab = true
welcomed = true
updates = false
[look]
design = "classic"
theme = "dark"
magnify = true
[search]
files = true
recent = true
all_apps = true
everything = false
compact = false
[bar]
all_screens = true
floating_panels = false
reserve_space = true
icon_size = 26.0
magnify = true
labels = true
"@
$full = '"disk", "memory", "cpu", "status", "pill", "apps", "ai"'
$tries = @(
  @{ name = "new"; scale = 100; edge = "bottom"; toml = $plain; over = $true },
  @{ name = "clear"; scale = 125; edge = "top"; toml = "$plain`n[look]`ndesign = `"clear`"`n[bar]`nedge = `"top`""; over = $true },
  @{ name = "cove-hidden"; scale = 150; edge = "bottom"; hide = $true; toml = "$plain`n[look]`ndesign = `"cove`"`n[bar]`nhide = `"always`""; over = $true },
  @{ name = "old-top-hidden"; scale = 125; edge = "top"; hide = $true; toml = "$old`nedge = `"top`"`nhide = `"always`"`norder = [$full]" },
  @{ name = "old-apps-first"; scale = 100; edge = "top"; toml = "$old`nedge = `"top`"`nhide = `"never`"`norder = [`"apps`", `"pill`", `"status`", `"cpu`", `"memory`"]" },
  @{ name = "old-apps-last"; scale = 150; edge = "bottom"; hide = $true; toml = "$old`nedge = `"bottom`"`nhide = `"always`"`norder = [`"status`", `"pill`", `"memory`", `"apps`"]" }
)
$no = [Hand]::Size(1920, 1080); Start-Sleep 2
[Hand]::Real(); [Hand]::Animations()
$places = @{}
foreach ($t in $tries) {
  $n = $t.name; Say $n
  $why = [Hand]::Scale($t.scale); Start-Sleep 4; if ($why) { Say "      $($t.scale) %: $why" }
  Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
  Set-Content "$env:SKEW_HOME\profiles\main\config.toml" $t.toml
  $w, $h = [Hand]::Screen(); $edge = if ($t.edge -eq "top") { 0 } else { $h - 1 }
  [Hand]::Point([int]($w / 2), [int]($h / 2))
  Start-Process $Exe
  $null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 7
  $dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
  if ($t.hide) {
    Check "${n}: the dock is hidden" (-not (Button $dock))
    [Hand]::Point([int]($w / 2) + 60, $edge)
  }
  $null = Wait 5 { Button $dock }; Start-Sleep -Milliseconds 900
  $b = Button $dock; $row = @(Row $dock)
  Say "      the button: $($b -join ', '); $($row -join '; ')"
  if (-not $b) { Check "${n}: there is a Start button" $false; continue }
  Shot "$n-1-dock"
  $mid = $b[0] + $b[2] / 2
  function Look($how) {
    $null = Wait 5 { Panel $dock }; Start-Sleep -Milliseconds 700
    $p = Panel $dock; Shot "$n-2-$how"
    if (-not $p) { Check "${n}: Start opens ($how)" $false; return }
    Say "      Start: $($p -join ', ')"
    # Over the middle of its button, or as near to that as the edge of the screen allows.
    $k = $t.scale / 100; $want = [Math]::Max(8 * $k, [Math]::Min($mid - $p[2] / 2, $w - 8 * $k - $p[2]))
    # In the themes it stands over the middle of the dock.
    if ($t.over) { $want = ($w - $p[2]) / 2 }
    Check "${n}: Start opens in its place ($how)" ([Math]::Abs($p[0] - $want) -le $(if ($t.over) { 12 } else { 3 }) * $k)
    Check "${n}: next to the dock ($how)" $(if ($t.edge -eq "top") { $p[1] -ge $b[1] + $b[3] -and $p[1] -lt $b[1] + $b[3] + 40 * $k } else { $p[1] + $p[3] -le $b[1] -and $p[1] + $p[3] -gt $b[1] - 40 * $k })
    $now = @(Row $dock); $gone = @($row | Where-Object { $_ -notin $now })
    # The digits of the clock and the meters are not always equally wide.
    $names = @($row | ForEach-Object { $_ -replace ' [\d,]+$' }); $still = @($now | ForEach-Object { $_ -replace ' [\d,]+$' })
    if ($gone) { Say "      not where they were: $($gone -join '; ')  now: $($now -join '; ')" }
    Check "${n}: everything on the dock stays ($how)" (-not ($names | Where-Object { $_ -notin $still }))
    $places["$n $how"] = $p[0]
  }
  [Hand]::Click($b[0] + [int]($b[2] / 2), $b[1] + [int]($b[3] / 2))
  Look "click"
  [Hand]::Click($b[0] + [int]($b[2] / 2), $b[1] + [int]($b[3] / 2))
  Check "${n}: a second click closes it" (Wait 3 { -not (Panel $dock) })
  if ($n -eq "old-top-hidden") { foreach ($how in "opens", "closes") { Start-Sleep 1; Film "$n-film-$how" ($b[0] - 480) 0 960 720 }; Start-Sleep 1 }
  # In 0.1.3 the button was somewhere else by then, and the click opened something else.
  foreach ($i in 1..2) { [Roll]::Escape(); Start-Sleep -Milliseconds 500 }
  [Hand]::Point([int]($w / 2), [int]($h * 0.9 - $(if ($t.edge -eq "top") { 0 } else { $h * 0.8 }))); Start-Sleep 2
  [Roll]::Win()
  Look "key"
  $p = Panel $dock
  if ($p -and $n -in "new", "old-top-hidden") {
    $x, $y, $pw, $ph = $p; $k = $t.scale / 100
    if ($n -eq "new") { $null = Point $dock "All * apps"; Start-Sleep 1 }
    # The list lies between the field and the foot.
    $lx = $x + [int](40 * $k); $ly = $y + [int](100 * $k); $lw = $pw - [int](80 * $k); $lh = $ph - [int](190 * $k)
    [Hand]::Point($x + [int]($pw / 2), $y + [int]($ph / 2)); Start-Sleep -Milliseconds 500
    # Once down and up, so that all pictures of the apps are there.
    $null = [Roll]::Turn($lx, $ly, $lw, $lh, 14, -120, 60); $null = [Roll]::Turn($lx, $ly, $lw, $lh, 16, 120, 60)
    foreach ($r in @{ how = "touchpad"; steps = 90; delta = -12; every = 9 }, @{ how = "touchpad, up"; steps = 90; delta = 12; every = 9 }, @{ how = "wheel"; steps = 9; delta = -120; every = 70 }, @{ how = "wheel, up"; steps = 9; delta = 120; every = 70 }) {
      $m = [Roll]::Turn($lx, $ly, $lw, $lh, $r.steps, $r.delta, $r.every)
      Say ("      {0}: {1:n0} pixels, held still {2:n0} ms, back {3:n0}, {4} pictures, {5:p0} done when the hand stopped" -f $r.how, $m[0], $m[1], $m[2], $m[3], $m[4])
      Say "        $([Roll]::Log[-1])"
      Check "${n}: the list follows the $($r.how) without jumping back" ($m[0] -gt 200 -and $m[2] -le 3)
      # In 0.1.3 every step of a touchpad stopped the list first: it crept along and leapt once the fingers were gone, with a third done.
      Check "${n}: it keeps up with the $($r.how)" ($m[4] -ge 0.5)
    }
    Shot "$n-3-scrolled"
  }
  [Roll]::Escape(); $null = Wait 3 { -not (Panel $dock) }
  Start-Process $Exe "--quit" -Wait -ErrorAction SilentlyContinue
  if (-not (Wait 10 { -not (Get-Process skew -ErrorAction SilentlyContinue) })) { Get-Process skew -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 2 }
}
Say "      $(($places.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name): $($_.Value)" }) -join '; ')"
Remove-Item $menu -Recurse -Force -ErrorAction SilentlyContinue
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
