# Windows put away leave nothing on the screen, with Explorer and without it, and what swipes on the touchpad ask for happens (the
# swipes themselves cannot be made here, see crates/core/src/swipes.rs). Meant for a build machine: it closes the desktop.
#   pwsh scripts/stubs-test.ps1 -Exe bin\skew.exe -Out desktop
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "desktop")
$ErrorActionPreference = "Continue"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null; $Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Threading; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class Pc {
  [StructLayout(LayoutKind.Sequential)] struct M { public int cb, w, hg, vg, arrange; }
  [StructLayout(LayoutKind.Sequential)] public struct Box { public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, uint b, ref M m, uint f);
  [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW", CharSet = CharSet.Unicode)] static extern bool Text(uint a, uint b, string m, uint f);
  [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] static extern bool Plain(uint a, uint b, IntPtr m, uint f);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box r);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint ms, out IntPtr r);
  public static int Arrange() { M m = new M(); m.cb = 20; SystemParametersInfo(0x2B, 20, ref m, 0); return m.arrange; }
  public static IntPtr Shell() { return GetShellWindow(); }
  public static string Put(IntPtr h, bool away) { ShowWindow(h, away ? 6 : 9); Thread.Sleep(700); Box b; GetWindowRect(h, out b); return IsIconic(h) + " " + b.l + "," + b.t; }
  public static bool Seen(IntPtr h) { Box b; GetWindowRect(h, out b); return IsIconic(h) && b.l > -30000; }
  public static void Close(string kind, string title) { PostMessage(FindWindow(kind, title), 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static IntPtr Named(string title) { return FindWindow(null, title); }
  public static bool There(string kind, string title) { return FindWindow(kind, title) != IntPtr.Zero; }
  public static void Press(params byte[] k) { foreach (var x in k) keybd_event(x, 0, 0, UIntPtr.Zero); Thread.Sleep(60); Array.Reverse(k); foreach (var x in k) keybd_event(x, 0, 2, UIntPtr.Zero); }
  public static void Say(string what) { IntPtr r; SendMessageTimeout((IntPtr)0xffff, 0x1A, IntPtr.Zero, what, 2, 2000, out r); }
  public static void Picture(string file) { Text(20, 0, file, 3); }
  public static void Reload() { Plain(0x57, 0, IntPtr.Zero, 2); }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern uint RegisterWindowMessage(string s);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public static void Wish(int n) { PostMessage(FindWindow("SkewShell", null), RegisterWindowMessage("SkewShellCall"), (IntPtr)n, IntPtr.Zero); }
  public static IntPtr Front() { return GetForegroundWindow(); }
  public static uint FrontPid() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
  public static bool Small(IntPtr h) { return IsIconic(h); }
  // Every change of the flag, with the time.
  public static List<string> Log = new List<string>(); static bool on; static System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
  public static void Watch() { on = true; new Thread(() => { int was = -1; IntPtr sh = (IntPtr)(-1); while (on) { int a = Arrange(); IntPtr s = GetShellWindow(); if (a != was || s != sh) { lock (Log) Log.Add(clock.ElapsedMilliseconds + " ms arrange " + a + " shell " + s); was = a; sh = s; } Thread.Sleep(10); } }) { IsBackground = true }.Start(); }
  public static string[] News() { lock (Log) { var v = Log.ToArray(); Log.Clear(); return v; } }
}
"@ -ReferencedAssemblies System.Collections, System.Threading.Thread, System.Threading, System.Runtime.InteropServices, System.Diagnostics.Process, System.Runtime.Extensions
if (-not ("Pc" -as [type])) { throw "the helpers were not compiled" }
$clock = [Diagnostics.Stopwatch]::StartNew()
function FrontOf { (Get-Process -Id ([Pc]::FrontPid()) -ErrorAction SilentlyContinue).ProcessName }
function Say($t) { Write-Host ("{0,4:n0} s  {1}" -f $clock.Elapsed.TotalSeconds, $t) }
$failed = @()
function Check($name, $ok) { Say "$(if ($ok) { 'ok  ' } else { 'FAIL' })  $name"; if (-not $ok) { $script:failed += $name } }
function Until($what, $seconds) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
function Shot($name) { $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height; $g = [Drawing.Graphics]::FromImage($i); try { $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size) } catch { }; $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose() }
Start-Process notepad; $null = Until { (Get-Process notepad -ErrorAction SilentlyContinue | Where-Object MainWindowHandle) } 30; Start-Sleep 3
$pad = (Get-Process notepad | Where-Object MainWindowHandle | Select-Object -First 1).MainWindowHandle
[Pc]::Watch()
# Put the window away: nothing of it may be seen.
function Away($when) {
  Start-Sleep 1
  $first = [Pc]::Put($pad, $true); Start-Sleep 1
  $seen = [Pc]::Seen($pad); if ($seen) { Shot "stub-$($script:failed.Count)" }
  [Pc]::News() | ForEach-Object { Say "        $_" }
  Check "${when}: put away, nothing is left on the screen ($first, flag $([Pc]::Arrange()))" (-not $seen)
  $null = [Pc]::Put($pad, $false)
}
function Changes($when) {
  [Pc]::Say("ImmersiveColorSet"); Away "${when}, after new colours"
  [Pc]::Say("WindowMetrics"); Away "${when}, after new window sizes"
  [Pc]::Picture("$env:SystemRoot\Web\Wallpaper\Windows\img0.jpg"); Away "${when}, after a new picture"
  [Pc]::Reload(); Away "${when}, after new cursors"
  Start-Process rundll32.exe "user32.dll,UpdatePerUserSystemParameters 1, True" -Wait; Away "${when}, after all settings were read again"
  Set-DisplayResolution -Width 1280 -Height 720 -Force -ErrorAction SilentlyContinue; Away "${when}, after another resolution"
}
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-stubs"; Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null; Set-Content "$env:SKEW_HOME\folders.once" ""
function Settings($w) { Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false`nwithout_explorer = $w" }
Away "without Skew"
Settings "false"; Start-Process $Exe; Start-Sleep 8; Away "with Explorer beneath"
Start-Process $Exe "--quit" -Wait; Start-Sleep 2; Settings "true"; Start-Process $Exe
Check "Explorer has left" (Until { -not (Get-Process explorer -ErrorAction SilentlyContinue) -and (Test-Path "$env:SKEW_HOME\alone.txt") } 125)
Start-Sleep 4; Away "without Explorer"; Changes "without Explorer"
[Pc]::Press(0x5B, 0x49); $null = Until { [Pc]::There("ApplicationFrameWindow", "Settings") } 25; Start-Sleep 3; Away "with Settings open"
[Pc]::Close("ApplicationFrameWindow", "Settings"); $null = Until { -not (Get-Process ShellAppRuntime -ErrorAction SilentlyContinue) } 110; Start-Sleep 2; Away "after Settings"
# What the swipes ask for, by the numbers of `Wish`.
$code = 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = "Other"; [void]$f.ShowDialog()'
$other = Start-Process pwsh "-NoProfile", "-WindowStyle", "Hidden", "-EncodedCommand", ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))) -PassThru
$null = Until { [Pc]::Named("Other") -ne [IntPtr]::Zero } 30; $two = [Pc]::Named("Other"); Start-Sleep 1
$null = [Pc]::Put($pad, $true); $null = [Pc]::Put($pad, $false); Start-Sleep 1
function Front($h) { Until { [Pc]::Front() -eq $h } 5 }
function Ask($name, $n, $ok) { [Pc]::Wish($n); $r = Until $ok 5; if (-not $r) { Shot "wish-$n-$($script:failed.Count)"; Say "        in front: $([Pc]::Front()) $(FrontOf), first $pad, second $two" }; Check $name $r; Start-Sleep -Milliseconds 600 }
Ask "down shows the desktop" 105 { [Pc]::Small($pad) -and [Pc]::Small($two) }
Check "and leaves nothing of the windows" (-not ([Pc]::Seen($pad) -or [Pc]::Seen($two)))
Ask "down again changes nothing" 105 { [Pc]::Small($pad) -and [Pc]::Small($two) }
Ask "up brings them back" 104 { -not [Pc]::Small($pad) -and -not [Pc]::Small($two) }
$a = [Pc]::Front(); $b = if ($a -eq $pad) { $two } else { $pad }
Ask "up shows all windows" 104 { (FrontOf) -eq "skew" }
Start-Sleep 1; Shot "overview"
Ask "and down closes them" 105 { [Pc]::Front() -eq $a }
[Pc]::Wish(101); Start-Sleep 1; Shot "sideways"; Ask "sideways and let go is the next window" 103 { [Pc]::Front() -eq $b }
[Pc]::Press(0x5B, 0x09); Check "Win+Tab shows all windows" (Until { (FrontOf) -eq "skew" } 5); Start-Sleep 1
[Pc]::Press(0x27); Start-Sleep -Milliseconds 300; [Pc]::Press(0x0D); Check "arrow and Enter choose one" (Front $a)
[Pc]::Press(0x5B, 0x09); $null = Until { (FrontOf) -eq "skew" } 5; Start-Sleep 1; [Pc]::Press(0x1B); Check "Esc closes them" (Front $a)
Ask "three fingers open the search" 106 { (FrontOf) -eq "skew" }; Shot "search"; [Pc]::Press(0x1B); $null = Front $a
Ask "four open the notifications" 107 { (FrontOf) -eq "skew" }; Shot "notifications"; [Pc]::Press(0x1B); $null = Front $a
Stop-Process $other.Id -ErrorAction SilentlyContinue
Start-Process $Exe "--quit" -Wait; $null = Until { Get-Process explorer -ErrorAction SilentlyContinue } 30; Start-Sleep 5; Away "after Skew"
Say "$($failed.Count) failed"; $failed | ForEach-Object { Say "FAIL  $_" }
if ($failed.Count) { exit 1 }
