# What keeps windows that are put away off the screen without Explorer: several ways, one after the other. For a build machine.
#   pwsh scripts/bars-test.ps1 -Exe bin\skew.exe -Out desktop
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
  public static bool There(string kind, string title) { return FindWindow(kind, title) != IntPtr.Zero; }
  public static void Press(params byte[] k) { foreach (var x in k) keybd_event(x, 0, 0, UIntPtr.Zero); Thread.Sleep(60); Array.Reverse(k); foreach (var x in k) keybd_event(x, 0, 2, UIntPtr.Zero); }
  public static void Say(string what) { IntPtr r; SendMessageTimeout((IntPtr)0xffff, 0x1A, IntPtr.Zero, what, 2, 2000, out r); }
  public static void Picture(string file) { Text(20, 0, file, 3); }
  public static void Reload() { Plain(0x57, 0, IntPtr.Zero, 2); }
  [DllImport("user32.dll")] static extern bool SetTaskmanWindow(IntPtr h);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetShellWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool RegisterShellHookWindow(IntPtr h);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int n);
  [DllImport("user32.dll", EntryPoint = "SetWindowPos")] static extern bool Pos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  public static int Metric() { return GetSystemMetrics(56); }
  public static void Set(int a, uint f) { M m = new M(); m.cb = 20; SystemParametersInfo(0x2B, 20, ref m, 0); m.arrange = a; SystemParametersInfo(0x2C, 20, ref m, f); }
  public static bool Taskman(IntPtr h) { return SetTaskmanWindow(h); }
  public static bool Hook(IntPtr h) { return RegisterShellHookWindow(h); }
  public static string Own(IntPtr h) { bool b = SetShellWindow(h); return b + " " + Marshal.GetLastWin32Error() + " now " + GetShellWindow() + " mine " + h; }
  public static string Off(IntPtr h) { bool b = Pos(h, IntPtr.Zero, -32000, -32000, 0, 0, 0x15); Box r; GetWindowRect(h, out r); return b + " " + r.l + "," + r.t; }
  // Every change of the flag, with the time.
  public static List<string> Log = new List<string>(); static bool on; static System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
  public static void Watch() { on = true; new Thread(() => { int was = -1; IntPtr sh = (IntPtr)(-1); while (on) { int a = Arrange(); IntPtr s = GetShellWindow(); if (a != was || s != sh) { lock (Log) Log.Add(clock.ElapsedMilliseconds + " ms arrange " + a + " shell " + s); was = a; sh = s; } Thread.Sleep(10); } }) { IsBackground = true }.Start(); }
  public static string[] News() { lock (Log) { var v = Log.ToArray(); Log.Clear(); return v; } }
}
"@ -ReferencedAssemblies System.Collections, System.Threading.Thread, System.Threading, System.Runtime.InteropServices, System.Diagnostics.Process, System.Runtime.Extensions
$clock = [Diagnostics.Stopwatch]::StartNew()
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
Settings "true"; Start-Process $Exe
Check "Explorer has left" (Until { -not (Get-Process explorer -ErrorAction SilentlyContinue) -and (Test-Path "$env:SKEW_HOME\alone.txt") } 125)
Start-Sleep 3; Say "metric $([Pc]::Metric())"; Away "as it is"
$null = [Pc]::Put($pad, $true); Say "moved away while small: $([Pc]::Off($pad))"; $null = [Pc]::Put($pad, $false); Away "after it was moved once"
$old = $pad; Start-Process charmap; $null = Until { (Get-Process charmap -ErrorAction SilentlyContinue | Where-Object MainWindowHandle) } 20; Start-Sleep 1
$pad = (Get-Process charmap | Where-Object MainWindowHandle | Select-Object -First 1).MainWindowHandle; Away "a window opened now"; Away "the same again"; $pad = $old
[Pc]::Set(0, 0); [Pc]::Set(8, 0); Away "flag set again"
[Pc]::Set(0, 0); [Pc]::Set(8, 3); Away "flag set again and told"
$form = New-Object Windows.Forms.Form; $form.ShowInTaskbar = $false; $h = $form.Handle
Say "taskman $([Pc]::Taskman($h))"; Away "with a task window"
Say "hook $([Pc]::Hook($h))"; Away "with a shell hook"
Say "off $([Pc]::Taskman([IntPtr]::Zero))"
Say "shell $([Pc]::Own($h))"; Away "with a shell window of ours"
[Pc]::Press(0x5B, 0x49); Check "Settings opens with a shell window of ours" (Until { [Pc]::There("ApplicationFrameWindow", "Settings") } 25); Start-Sleep 3; Shot "settings"; Away "with Settings"
Get-Process ShellAppRuntime, explorer -ErrorAction SilentlyContinue | ForEach-Object { Say "runs: $($_.ProcessName)" }
$form.Dispose(); Start-Sleep 1; Say "shell after ours is gone: $([Pc]::Shell())"; Away "ours is gone"
