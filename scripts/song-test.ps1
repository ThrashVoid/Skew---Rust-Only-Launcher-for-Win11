# Runs SkewPlay's own picture behind the icons, with the SkewPlay that is installed: that it comes while a song plays and
# goes with it, lets every click through to the desktop, rests when nobody can see it, and leaves nothing running.
# It restarts Explorer and covers the screen, so it is meant for a build machine. The helpers are those of wallpaper-test.ps1.
#   pwsh scripts/song-test.ps1 -Exe target\fast\examples\desktop.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "song-test")
$text = Get-Content "$PSScriptRoot\wallpaper-test.ps1" -Raw
$from = $text.IndexOf('$ErrorActionPreference'); $to = $text.IndexOf('$before = Points')
. ([scriptblock]::Create($text.Substring($from, $to - $from).Replace('$PSScriptRoot', $PSScriptRoot)))

$notes = "$env:LOCALAPPDATA\NIGTUBE-Rust"; New-Item -ItemType Directory -Force $notes | Out-Null
function Song($playing, $at = 0) {
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() / 1000 + $at
  $o = [ordered]@{ version = 1; id = "file:none.wav"; title = "The song"; artist = "Someone"; image = ""; playing = $playing; position = 10.0; at = $now; duration = 600.0; speed = 1.0; lyricsOffset = 0.0 }
  [IO.File]::WriteAllText("$notes\now.json", ($o | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))
}
function Guest { if ((Ask).text -match "(?m)^guest (.*)") { $Matches[1].Trim() } }
function Up($seconds) { Until { (Guest) -match "alpha 255 seen true" } $seconds }
function Theirs { @(Get-Process SkewPlay -ErrorAction SilentlyContinue).Count }
$song = "song = true`n" + $few
Remove-Item "$notes\now.json" -ErrorAction SilentlyContinue

Say "Nothing plays"
Settings "scene:ridges" $song; Begin
$null = Until { (Ask).frames -gt 3 } 20; Start-Sleep 3
Check "the wallpaper is there" (Ask).stands
Check "SkewPlay is not started" ((Theirs) -eq 0)
$plain = Points; Shot "0-plain"

Say "A song plays"
Song $true
$ms = Up (40 * $slow); Say "      after $ms ms: $(Guest)"
Check "its picture comes" ($null -ne $ms)
Start-Sleep 2; $r = Ask; Say ($r.text -split "`n" -match "^order|^guest|^stands|^wall" -join "`n"); Shot "1-song"
$with = Points; Check ("the screen shows it, {0:n0} apart from before" -f (Apart $plain $with)) ((Apart $plain $with) -gt 8)
Check "it is not just black" (($with | Measure-Object -Maximum).Maximum -gt 60)
Check "the order of the windows is right" $r.stands
Check "the wallpaper below stands still" ($r.pace -eq "Still")
if ((Apart $plain $with) -le 8) {
  # What keeps it from being seen.
  Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Look {
  delegate bool Each(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, Each f, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder t, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
  [DllImport("user32.dll")] static extern bool SetLayeredWindowAttributes(IntPtr h, uint k, byte a, uint f);
  [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint k, out byte a, out uint f);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr d);
  [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr d, int x, int y);
  [DllImport("gdi32.dll")] static extern IntPtr CreateSolidBrush(uint c);
  [DllImport("user32.dll")] static extern int FillRect(IntPtr d, ref R r, IntPtr b);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint how);
  public static IntPtr Theirs = IntPtr.Zero, Sheet = IntPtr.Zero;
  public static string All(uint pid) {
    var s = new StringBuilder();
    EnumChildWindows(FindWindow("Progman", null), (h, l) => {
      uint p, k = 0, f = 0; byte a = 0; R r; GetWindowThreadProcessId(h, out p); GetWindowRect(h, out r); var c = new StringBuilder(99); GetClassName(h, c, 99);
      bool lay = GetLayeredWindowAttributes(h, out k, out a, out f); IntPtr d = GetDC(h); uint px = GetPixel(d, 300, 300); ReleaseDC(h, d);
      if (p == pid && Theirs == IntPtr.Zero) { Theirs = h; Sheet = GetParent(h); }
      s.AppendFormat("      {0:x} in {1:x} {2} pid {3} style {4:x} ex {5:x} at {6},{7},{8},{9} seen {10} layered {11} {12} pixel {13:x}\n", (long)h, (long)GetParent(h), c, p, GetWindowLong(h, -16), GetWindowLong(h, -20), r.l, r.t, r.r, r.b, IsWindowVisible(h), lay, a, px);
      return true; }, IntPtr.Zero);
    return s.ToString();
  }
  public static void Red() { var r = new R { r = 4000, b = 4000 }; IntPtr d = GetDC(Sheet); FillRect(d, ref r, CreateSolidBrush(0xff)); ReleaseDC(Sheet, d); }
  public static void Layer(IntPtr h) { SetWindowLong(h, -20, GetWindowLong(h, -20) | 0x80000); SetLayeredWindowAttributes(h, 0, 255, 2); SetWindowPos(h, IntPtr.Zero, 0, 0, 0, 0, 0x37); }
}
"@
  $id = [uint32](Get-Process SkewPlay | Select-Object -First 1).Id
  Say ([Look]::All($id))
  [Look]::Red(); Start-Sleep 1; Say ("      the sheet painted red: {0:n0} apart" -f (Apart $plain (Points))); Shot "1a-red"
  [Look]::Layer([Look]::Theirs); Start-Sleep 2; Say ("      theirs layered as well: {0:n0} apart" -f (Apart $plain (Points))); Shot "1b-layered"
  Say ([Look]::All($id))
}
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
[Sys]::Click([int]($b.Width * 0.5), [int]($b.Height * 0.55)); Check "a click goes to the desktop, not to it: $([Sys]::Under())" ([Sys]::Under() -eq "SysListView32")
Check "the click did not end it" ((Guest) -match "^pid")
$q = Get-Process SkewPlay -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $q) { if (Test-Path "$notes\crash.log") { Get-Content "$notes\crash.log" -Tail 30 | Write-Host }; Say "      $(Guest)"; throw "SkewPlay is not there" }
function Cost($seconds) { $q.Refresh(); $a = $q.TotalProcessorTime.TotalMilliseconds; Start-Sleep $seconds; $q.Refresh(); ($q.TotalProcessorTime.TotalMilliseconds - $a) / $seconds / 10 }
Say ("      SkewPlay's copy: {0:n0} MB, {1:n0} % of one core, all drawn by the processor here" -f ($q.PrivateMemorySize64 / 1MB), (Cost 5))

Say "When a window covers it"
$cover = Cover; $null = Until { (Ask).pace -eq "Still" -and (Guest) -match "seen false" } 20; Start-Sleep 2
$c = Cost 8; Check ("it rests: {0:n1} % of one core" -f $c) ($c -lt 4 * $slow)
$cover.Kill(); $ms = Up 15
Check "and is back at once, $ms ms" ($null -ne $ms)
$cover = Cover; $ms = Until { (Theirs) -eq 0 } 90
Check "after a minute it gives its memory back" ($null -ne $ms)
$cover.Kill(); $ms = Up (40 * $slow)
Check "and comes again, $ms ms" ($null -ne $ms); Shot "2-again"

Say "With a new Explorer"
Stop-Process -Name explorer -Force; Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
$null = Back 60; $ms = Up (60 * $slow); Say "      $(Guest)"
Check "it comes back, $ms ms" ($null -ne $ms)
Check "only one of it runs" ((Theirs) -eq 1); Shot "3-explorer"

Say "The song is over"
Song $true -1000; $ms = Until { (Theirs) -eq 0 } 30
Check "it ends, $ms ms" ($null -ne $ms)
$ms = Until { (Ask).pace -eq "Go" } 10; $a = (Ask).frames; Start-Sleep 1
Check "the wallpaper moves again" ((Ask).frames -gt $a); Shot "4-over"
Start-Sleep 5; Check "it is not started again" ((Theirs) -eq 0)

Say "Switched off, and at the end"
Song $true; $ms = Up (40 * $slow); Check "another song, $ms ms" ($null -ne $ms)
Settings "scene:ridges" $few; Change
Check "off means off" ($null -ne (Until { (Theirs) -eq 0 } 10))
Settings "scene:ridges" $song; Change; $null = Up (40 * $slow)
Check "on again" ((Theirs) -eq 1)
$p.Kill(); Check "it ends even when Skew is killed" ($null -ne (Until { (Theirs) -eq 0 } 10))
Say ""
if ($failed) { Say "$($failed.Count) failed: $($failed -join ', ')"; exit 1 }
Say "All fine."
