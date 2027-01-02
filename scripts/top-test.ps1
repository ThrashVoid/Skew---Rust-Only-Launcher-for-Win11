# The top of every window of Skew, with "Show accent color on title bars" turned on in Windows: the glass has to be one
# colour from the edge down, and everything in the top has to lie on one line. At 100, 125 and 150 percent.
#   pwsh scripts/top-test.ps1 -Exe target\release\skew.exe -Out shots
# It changes settings of Windows and the size of the screen, so it is meant for a build machine.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "top-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Dwm {
  [StructLayout(LayoutKind.Sequential)] public struct Box { public int L, T, R, B; }
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int what, out Box b, int size);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint how, uint ms, out IntPtr r);
  // What can be seen of a window, without the invisible border around it.
  public static int[] Seen(IntPtr h) { Box b; DwmGetWindowAttribute(h, 9, out b, 16); return new[] { b.L, b.T, b.R, b.B }; }
  public static void Told() { IntPtr r; SendMessageTimeout((IntPtr)0xffff, 0x1A, IntPtr.Zero, "ImmersiveColorSet", 2, 3000, out r); }
}
"@
$TOP = 52 # crates/window/src/ui.rs

# Orange, as in Settings, Personalization, Colors.
$dwm = "HKCU:\SOFTWARE\Microsoft\Windows\DWM"
Set-ItemProperty $dwm AccentColor ([BitConverter]::ToInt32([byte[]](0xF7, 0x8C, 0x0A, 0xFF), 0)) -Type DWord
Set-ItemProperty $dwm ColorizationColor ([BitConverter]::ToInt32([byte[]](0x0A, 0x8C, 0xF7, 0xC4), 0)) -Type DWord
Set-ItemProperty $dwm ColorizationAfterglow ([BitConverter]::ToInt32([byte[]](0x0A, 0x8C, 0xF7, 0xC4), 0)) -Type DWord
Set-ItemProperty $dwm ColorPrevalence 1 -Type DWord
Set-ItemProperty "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize" EnableTransparency 1 -Type DWord
[Dwm]::Told(); Start-Sleep 3

$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-top-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
[Hand]::Real()

# A window of Windows' own kind shows that the setting has arrived, or the rest would prove nothing.
function Color($x, $y) {
  $b = New-Object Drawing.Bitmap 1, 1; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size)
  $c = $b.GetPixel(0, 0); $g.Dispose(); $b.Dispose(); $c
}
$plain = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-Command', 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = "plain"; $f.TopMost = $true; $f.Add_Shown({ $f.Hide(); $f.Show(); $f.Activate() }); [Windows.Forms.Application]::Run($f)'
$null = Wait 20 { $plain.Refresh(); $plain.MainWindowTitle -eq "plain" }; Start-Sleep 2
# Some machines keep that window to themselves. Then the console of the machine shows it as well, once it is the active window:
# the others have no colour.
$t = [Diagnostics.Stopwatch]::StartNew()
$null = Wait 25 {
  $plain.Refresh()
  foreach ($h in @($plain.MainWindowHandle) + @(Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Name -ne "skew" } | ForEach-Object MainWindowHandle)) {
    $s = [Dwm]::Seen($h); $x = [int](($s[0] + $s[2]) / 2)
    if ($s[2] -le $s[0]) { continue }
    if ($t.Elapsed.TotalSeconds -gt 10) { [Hand]::Click($x, $s[1] + 12); Start-Sleep 1 }
    $script:c = Color $x ($s[1] + 12)
    if ($c.R -gt $c.B + 60 -and $c.R -gt $c.G + 60) { return $true }
  }
}
Say "      a title bar of Windows: $($c.R), $($c.G), $($c.B)"
Shot "0-plain"
Check "Windows colours its title bars" ($c.R -gt $c.B + 60)
Stop-Process -Id $plain.Id -Force

$no = [Hand]::Size(1920, 1080); Start-Sleep 2
foreach ($scale in 100, 125, 150) {
  $why = [Hand]::Scale($scale); Start-Sleep 4
  if ($why) { Say "      ${scale} %: $why"; if ($scale -ne 100) { continue } }
  foreach ($part in "--files", "--tasks", "--view", "--video", "--debloat", "--wallpaper") {
    $p = Start-Process $Exe $part -PassThru; $id = $p.Id; $h = if ($part -eq "--files") { Explorer } else { Window $id }; Start-Sleep 3
    if ($h -eq [IntPtr]::Zero) { Check "$part shows a window" $false; continue }
    [Hand]::Away(); Start-Sleep -Milliseconds 400
    $k = [Hand]::Dpi($h) / 96; $s = [Dwm]::Seen($h)
    # Left of everything, inside the round corner of Graphite, the theme a new machine has: nothing of ours lies there.
    # Counted from what is ours, as some windows have the invisible border in their seen size and some don't.
    $x = [int]([Hand]::Inside($h)[0] + 12 * $k)
    $all4 = foreach ($y in 12, 22, 32, 42, 50) { Color $x ([int]($s[1] + $y * $k)) }
    $far = 0
    foreach ($ch in "R", "G", "B") { $m = $all4 | Measure-Object $ch -Minimum -Maximum; $far = [Math]::Max($far, $m.Maximum - $m.Minimum) }
    Say "      ${part} at $([int]($k * 100)) %: $(($all4 | ForEach-Object { "$($_.R),$($_.G),$($_.B)" }) -join '  ')"
    Shot "$scale$part"
    Check "${part} at $scale %: the top is one colour" ($far -le 14)
    # A program of its own, with tabs in its top and no names for others.
    if ($part -eq "--files") { Caption $h 0; $null = Wait 8 { (Explorer 0) -eq [IntPtr]::Zero }; continue }
    $line = $s[1] + $TOP / 2 * $k; $off = @(); $seen = 0
    foreach ($e in Things $id) {
      try { $r = $e.Current.BoundingRectangle; $name = $e.Current.Name } catch { continue }
      if ($r.Width -le 0 -or $r.Height -le 0 -or $r.Y -lt $s[1] -or $r.Bottom -gt $s[1] + $TOP * $k) { continue }
      $seen++; $d = $r.Y + $r.Height / 2 - $line
      if ([Math]::Abs($d) -gt 1.5) { $off += "$name $([Math]::Round($d, 1))" }
    }
    Check "${part} at $scale %: $seen things in the top lie on one line $($off -join ', ')" ($seen -ge 3 -and -not $off)
    $null = Point $id "Close"; if (-not $p.WaitForExit(5000)) { $p.Kill() }
  }
}
$null = [Hand]::Scale(100)
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
