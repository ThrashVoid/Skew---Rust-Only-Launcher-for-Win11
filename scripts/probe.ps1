# Temporary: when explorer /select names its file.
param([Parameter(Mandatory)][string]$Bin)
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path (Join-Path $Bin "skewfiles.exe")).Path
$skew = Join-Path (Split-Path $Exe) "skew.exe"; $name = [IO.Path]::GetFileNameWithoutExtension($Exe)
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Desk {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct Box { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box b);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr x);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // The titles of the windows of one process, or of every folder window of Explorer.
  static List<IntPtr> All(uint of) {
    var v = new List<IntPtr>();
    EnumWindows((h, l) => {
      var s = new StringBuilder(64); GetClassName(h, s, 64); uint pid; GetWindowThreadProcessId(h, out pid);
      if (IsWindowVisible(h) && (of == 0 ? s.ToString() == "CabinetWClass" : pid == of)) v.Add(h);
      return true;
    }, IntPtr.Zero);
    return v;
  }
  public static string[] Titles(uint of) {
    var v = new List<string>();
    foreach (var h in All(of)) { var t = new StringBuilder(260); GetWindowText(h, t, 260); if (t.Length > 0) v.Add(t.ToString()); }
    return v.ToArray();
  }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern IntPtr ILCreateFromPathW(string p);
  [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr folder, uint n, IntPtr[] items, uint flags);
  // As browsers do it for "Show in folder".
  public static int Reveal(string file) { return SHOpenFolderAndSelectItems(ILCreateFromPathW(file), 0, null, 0); }
  // Windows without a title, and what they are.
  public static string[] Nameless(uint of) {
    var v = new List<string>();
    foreach (var h in All(of)) {
      var t = new StringBuilder(260); GetWindowText(h, t, 260); if (t.Length > 0) continue;
      GetClassName(h, t, 260); Box b; GetWindowRect(h, out b); v.Add(t + " " + (b.R - b.L) + "x" + (b.B - b.T) + " at " + b.L + "," + b.T);
    }
    return v.ToArray();
  }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  public static string InFront() {
    var h = GetForegroundWindow(); var c = new StringBuilder(128); var t = new StringBuilder(128);
    GetClassName(h, c, 128); GetWindowText(h, t, 128);
    return c + " \"" + t + "\"";
  }
  public static void Close(uint of) { foreach (var h in All(of)) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static void Front(uint of) { foreach (var h in All(of)) { keybd_event(0x12, 0, 0, IntPtr.Zero); keybd_event(0x12, 0, 2, IntPtr.Zero); SetForegroundWindow(h); } }
  public static void WinE() {
    keybd_event(0x5B, 0, 0, IntPtr.Zero); keybd_event(0x45, 0, 0, IntPtr.Zero); keybd_event(0x45, 0, 2, IntPtr.Zero); keybd_event(0x5B, 0, 2, IntPtr.Zero);
  }
}
"@
$env:SKEWFILES_CONFIG_DIR = Join-Path ([IO.Path]::GetTempPath()) "skew-probe"
$dir = Join-Path ([IO.Path]::GetTempPath()) "skew probe\work"
New-Item -ItemType Directory -Force $env:SKEWFILES_CONFIG_DIR, $dir | Out-Null
"one", "two" | ForEach-Object { Set-Content "$dir\$_.txt" $_ }
foreach ($i in 1..3) { Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 4 }
$app = New-Object -ComObject Shell.Application
function Watch($seconds) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $last = ""
  Start-Process explorer.exe "/select,`"$dir\two.txt`""
  while ($t.Elapsed.TotalSeconds -lt $seconds) {
    $now = "explorer windows $([Desk]::Titles(0).Count); " + (@($app.Windows()) | Where-Object { $_ } | ForEach-Object {
      try { "$($_.HWND) $($_.LocationURL -replace '.*/') ready $($_.ReadyState) items $($_.Document.Folder.Items().Count) selected $($_.Document.SelectedItems().Count) focused $($_.Document.FocusedItem.Name)" } catch { "not readable" } }) -join " | "
    if ($now -ne $last) { Write-Host ("  {0,5} ms  {1}" -f $t.ElapsedMilliseconds, $now); $last = $now }
    Start-Sleep -Milliseconds 20
  }
  @($app.Windows()) | Where-Object { $_ } | ForEach-Object { try { $_.Quit() } catch {} }; Start-Sleep 1
}
Write-Host "File Explorer alone"; foreach ($i in 1..3) { Write-Host " $i"; Watch 6 }
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-probe-home"
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
Start-Process $skew; Start-Sleep 20
Write-Host "With Skew"
foreach ($i in 1..4) {
  Write-Host " $i"; Watch 7
  Get-Process $name | ForEach-Object { Write-Host "  $($_.Id): $([Desk]::Titles($_.Id) -join ', ')"; [Desk]::Close($_.Id) }; Start-Sleep 5
}
Get-ChildItem $env:SKEWFILES_CONFIG_DIR, "$env:SKEW_HOME" -Recurse -Filter *.log | ForEach-Object { Write-Host "== $($_.FullName)"; Get-Content $_.FullName -Tail 120 }
& $skew --quit | Out-Null
