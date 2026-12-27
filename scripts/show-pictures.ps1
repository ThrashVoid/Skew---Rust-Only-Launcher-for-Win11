# Prints the pictures of a folder into the log as small JPEGs, for whoever can read logs but not download files.
param([Parameter(Mandatory)][string]$From, [string]$Filter = "*.png")
Add-Type -AssemblyName System.Drawing
$jpeg = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"
$how = New-Object Drawing.Imaging.EncoderParameters 1
$how.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), ([long]80)
foreach ($f in Get-ChildItem $From -Filter $Filter) {
  $i = [Drawing.Image]::FromFile($f.FullName)
  $b = New-Object Drawing.Bitmap $i.Width, $i.Height
  $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::FromArgb(38, 36, 46)); $g.DrawImage($i, 0, 0, $i.Width, $i.Height)
  $m = New-Object IO.MemoryStream
  $b.Save($m, $jpeg, $how)
  Write-Host "PICTURE $($f.BaseName)"
  [Convert]::ToBase64String($m.ToArray()) -split "(.{3000})" | Where-Object { $_ } | Write-Host
  Write-Host "END"
  $g.Dispose(); $b.Dispose(); $i.Dispose()
}
