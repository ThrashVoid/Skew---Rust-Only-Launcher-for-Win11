# Opens one window on the real desktop in every theme and takes pictures of it: normal, and over the whole screen.
param([Parameter(Mandatory)][string]$Bin, [string]$Out = "views")
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Desk {
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(int a, int b, string c, int d);
}
"@
if (-not ("Desk" -as [type])) { throw "no helpers" }
[void][Desk]::SetProcessDPIAware()
$env:SKEW_HOME = "$env:TEMP\skew-windows"
mkdir "$env:SKEW_HOME\profiles\main" -Force | Out-Null
$size = [Windows.Forms.SystemInformation]::VirtualScreen
# Something with colours and lines behind, so that glass and corners can be seen.
$w = New-Object Drawing.Bitmap $size.Width, $size.Height
$g = [Drawing.Graphics]::FromImage($w)
$b = New-Object Drawing.Drawing2D.LinearGradientBrush $size, ([Drawing.Color]::FromArgb(40, 90, 220)), ([Drawing.Color]::FromArgb(250, 150, 90)), 35
$g.FillRectangle($b, $size)
$pen = New-Object Drawing.Pen ([Drawing.Color]::White), 6
for ($x = 0; $x -lt 3000; $x += 130) { $g.DrawLine($pen, $x, 0, $x - 700, 1400) }
$g.Dispose(); $w.Save("$env:TEMP\behind.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $w.Dispose()
[void][Desk]::SystemParametersInfo(20, 0, "$env:TEMP\behind.bmp", 3)
(New-Object -ComObject Shell.Application).MinimizeAll()
function Shot($name) {
  $i = New-Object Drawing.Bitmap $size.Width, $size.Height
  $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($size.Location, [Drawing.Point]::Empty, $size.Size)
  $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
}
foreach ($f in "none", "wide") { $env:SKEW_FRAME = $f; foreach ($t in "graphite", "clear", "daylight") {
  Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[look]`ndesign = '$t'"
  $p = Start-Process "$Bin\tasks.exe" -PassThru
  Start-Sleep 6
  $p.Refresh()
  Shot "real-$f-$t"
  if ($t -eq "graphite") { [void][Desk]::ShowWindow($p.MainWindowHandle, 3); Start-Sleep 2; Shot "real-$f-$t-large" }
  Stop-Process $p
  Start-Sleep 1
}
}
