# What Start does with an app beyond starting it: "Open file location" shows it in our own file explorer, and "Uninstall…" opens
# the app's own uninstaller. Neither may bring up File Explorer or the settings of Windows. With three made up apps.
#   pwsh scripts/apps-test.ps1 -Exe target\release\skew.exe -Out shots      (skewfiles.exe lies beside skew.exe)
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "apps-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-apps-test"
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
Set-Content "$env:SKEW_HOME\profiles\main\config.toml" "[general]`nlanguage = `"en`"`nwelcomed = true`nupdates = false"

$home0 = "$env:LOCALAPPDATA\Probes"; $menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Probone"
# A program that shows a window with its own name and waits. One of Windows' own would miss its texts in another folder and
# end without a word. Only the older PowerShell makes programs.
$some = Join-Path ([IO.Path]::GetTempPath()) "skew-probe.exe"; Remove-Item $some -ErrorAction SilentlyContinue
$code = 'static class P { [System.STAThread] static void Main() { System.Windows.Forms.MessageBox.Show("Remove it?", System.IO.Path.GetFileName(System.Windows.Forms.Application.ExecutablePath)); } }'
$make = "Add-Type -TypeDefinition '$code' -ReferencedAssemblies System.Windows.Forms -OutputType WindowsApplication -OutputAssembly '$some'"
powershell.exe -NoProfile -EncodedCommand ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($make)))
if (-not (Test-Path $some)) { throw "no program to try it with" }
$shell = New-Object -ComObject WScript.Shell
foreach ($n in "Probone", "Probtwo", "Probthree") {
  New-Item -ItemType Directory -Force "$home0\$n" | Out-Null
  Copy-Item $some "$home0\$n\$n.exe" -Force
  $l = $shell.CreateShortcut("$menu\$n.lnk"); $l.TargetPath = "$home0\$n\$n.exe"; $l.Save()
}
# One is in the list of Windows, one only has its uninstaller beside it, and one has none.
Copy-Item $some "$home0\Probone\takeoff.exe" -Force; Copy-Item $some "$home0\Probtwo\unins000.exe" -Force
New-Item -Force $key | Out-Null
Set-ItemProperty $key DisplayName "Probone 1.4"; Set-ItemProperty $key UninstallString "`"$home0\Probone\takeoff.exe`""

function Folders { @((New-Object -ComObject Shell.Application).Windows() | Where-Object { $_ -and $_.FullName -like "*explorer.exe" }).Count }
function Settings { @(Get-Process SystemSettings -ErrorAction SilentlyContinue).Count }
function Menu-Of($name) {
  foreach ($try in 1..3) {
    [Windows.Forms.SendKeys]::SendWait("{ESC}"); Start-Sleep -Milliseconds 600
    if (-not (Point $main.Id "Start")) { continue }
    [Windows.Forms.SendKeys]::SendWait($name.ToLower()); Start-Sleep 1
    if ((Point $main.Id "$name*" "Right") -and (There $main.Id "Uninstall*" 4)) { return $true }
    Say "      once more: $(Names $main.Id)"
  }
  $false
}
Get-Process SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force
$before = Settings
try {
  $main = Start-Process $Exe -PassThru
  Check "Skew runs" (There $main.Id "Start" 30); Start-Sleep 4
  Start-Process $Exe "--apps", "`"$Out\apps.txt`"" -Wait
  Get-Content "$Out\apps.txt" -Encoding utf8 | ForEach-Object { $v = $_ -split "`t"; Say "      $($v[0]): $($v[2]) -> $($v[5])" }

  Say "Uninstall"
  Check "the menu of an app in the list of Windows" (Menu-Of "Probone"); Shot "1-menu"
  $null = Point $main.Id "Uninstall*"
  Check "its own uninstaller opens at once" (Wait 8 { Get-Process takeoff -ErrorAction SilentlyContinue }); Start-Sleep 1; Shot "2-uninstaller"
  Get-Process takeoff -ErrorAction SilentlyContinue | Stop-Process -Force
  Check "the menu of an app that Windows was not told about" (Menu-Of "Probtwo")
  $null = Point $main.Id "Uninstall*"
  Check "the uninstaller beside it opens" (Wait 8 { Get-Process unins000 -ErrorAction SilentlyContinue })
  Get-Process unins000 -ErrorAction SilentlyContinue | Stop-Process -Force
  Check "the menu of an app without one" (Menu-Of "Probthree")
  $null = Point $main.Id "Uninstall*"; Shot "3-none"
  Check "Skew says so and offers its folder" ((There $main.Id "Open file location"))
  Start-Sleep 2
  Check "the settings of Windows stayed closed" ((Settings) -le $before)

  Say "Open file location"
  $was = Folders
  $null = Point $main.Id "Open file location"
  # Whoever opened it goes on with the keyboard there, so it has to have it. What had it until then is written down.
  $w = Explorer 25; $since = [Diagnostics.Stopwatch]::StartNew(); $last = ""; $keys = $false
  while ($since.ElapsedMilliseconds -lt 3000) {
    $f = [Hand]::Front()
    if ($f -ne $last) { $last = $f; $of, $c = $f -split " "; Say "      after $($since.ElapsedMilliseconds) ms the keyboard is with $((Get-Process -Id $of -ErrorAction SilentlyContinue).Name) $c" }
    $keys = $last -match "^\d" -and (Get-Process -Id ($last -split " ")[0] -ErrorAction SilentlyContinue).Name -eq "skewfiles"
    Start-Sleep -Milliseconds 50
  }
  Shot "4-location"
  Check "      it has the keyboard" $keys
  Check "it opens in our own explorer: $([Hand]::Title($w))" ($w -ne [IntPtr]::Zero -and [Hand]::Title($w) -like "*Probthree*")
  # The file that is selected is the one that a copy takes. It is read as Windows keeps it, and beside that as .NET sees it.
  Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Copied {
  [DllImport("user32.dll")] static extern bool OpenClipboard(IntPtr w);
  [DllImport("user32.dll")] static extern bool CloseClipboard();
  [DllImport("user32.dll")] static extern IntPtr GetClipboardData(uint f);
  [DllImport("user32.dll")] static extern uint EnumClipboardFormats(uint f);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern uint DragQueryFileW(IntPtr h, uint i, StringBuilder s, uint n);
  public static string[] Files() {
    var all = new List<string>();
    if (!OpenClipboard(IntPtr.Zero)) return all.ToArray();
    try {
      IntPtr h = GetClipboardData(15);
      if (h != IntPtr.Zero) for (uint i = 0, n = DragQueryFileW(h, 0xFFFFFFFF, null, 0); i < n; i++) { var s = new StringBuilder(1024); DragQueryFileW(h, i, s, 1024); all.Add(s.ToString()); }
    } finally { CloseClipboard(); }
    return all.ToArray();
  }
  public static string Formats() {
    if (!OpenClipboard(IntPtr.Zero)) return "not to be opened";
    try { var t = ""; for (uint f = EnumClipboardFormats(0); f != 0; f = EnumClipboardFormats(f)) t += f + " "; return t; } finally { CloseClipboard(); }
  }
}
"@
  Set-Clipboard "nothing"; [Windows.Forms.SendKeys]::SendWait("^c")
  $null = Wait 10 { [Copied]::Files().Count -gt 0 }
  $got = @([Copied]::Files())
  Say "      on the clipboard: $([Copied]::Formats()), as .NET sees it: $([Windows.Forms.Clipboard]::GetFileDropList() -join ', ')"
  Check "      with the program selected ($($got -join ', '))" ($got.Count -eq 1 -and $got[0] -like "*\Probthree.exe")
  Check "      and File Explorer stayed closed" ((Folders) -le $was)
} finally {
  & $Exe --quit | Out-Null
  Get-Process skewfiles, takeoff, unins000 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  foreach ($n in "Probone", "Probtwo", "Probthree") { Remove-Item "$menu\$n.lnk" -Force -ErrorAction SilentlyContinue }
  Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue
  Start-Sleep 1; Remove-Item $home0, $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed) { throw "failed: $($failed -join ', ')" }
Say "all good"
