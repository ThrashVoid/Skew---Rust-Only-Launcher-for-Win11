# Installs, updates, moves and removes Skew with its setup, by clicking through it and without questions.
#   pwsh scripts/setup-test.ps1 -Setup Skew-Setup.exe -Exe skew.exe -Files skewfiles.exe -Out shots
# -Exe is the same program, to run it from somewhere else first. Meant for a build machine: it removes Skew's settings.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Files, [string]$Out = "setup-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Setup = (Resolve-Path $Setup).Path; $Exe = (Resolve-Path $Exe).Path
# Beside $Exe it would be opened by it. That is not what is tried here.
$Files = (Resolve-Path $Files).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Threading;
public static class Hand {
  delegate bool Each(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct Box { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box b);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint what, int x, int y, int data, UIntPtr extra);
  // A dialog whose title contains this, with a button of this number that can be pressed.
  public static IntPtr Button(string title, int id) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      var c = new StringBuilder(64); GetClassName(h, c, 64); var t = new StringBuilder(200); GetWindowText(h, t, 200);
      if (c.ToString() != "#32770" || !IsWindowVisible(h) || t.ToString().IndexOf(title) < 0) return true;
      var b = GetDlgItem(h, id);
      if (b == IntPtr.Zero || !IsWindowVisible(b) || !IsWindowEnabled(b)) return true;
      SetForegroundWindow(h); found = b; return false;
    }, IntPtr.Zero);
    return found;
  }
  public static void Click(IntPtr b) {
    Box r; GetWindowRect(b, out r); SetCursorPos((r.L + r.R) / 2, (r.T + r.B) / 2); Thread.Sleep(150);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(50); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
  public static bool Taskbar() { var h = FindWindow("Shell_TrayWnd", null); return h != IntPtr.Zero && IsWindowVisible(h); }
}
"@
$failed = @()
function Say($t) { Write-Host $t; Add-Content "$Out\report.txt" $t }
function Check($name, $ok) { Say ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $name); if (-not $ok) { $script:failed += $name; Shot "fail-$($failed.Count)" } }
function Shot($name) {
  try {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size); $i.Save("$Out\$name.png"); $g.Dispose(); $i.Dispose()
  } catch { Say "no picture of ${name}: $_" }
}
function Until($what, $seconds) { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $what) { return $true }; Start-Sleep -Milliseconds 200 }; $false }
# A new Windows 11 asks its first questions on a page over everything, and can come back with it at any time.
# It also opens its own Start, which lies over everything else until somebody clicks beside it.
function Calm { Get-Process StartMenuExperienceHost, SearchHost, WWAHost, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }
# With the real mouse. 1 is the button that goes on, 6 is yes, 7 is no.
function Press($title, $id, $picture, $seconds = 20) {
  if (-not (Until { [Hand]::Button($title, $id) -ne [IntPtr]::Zero } $seconds)) { return $false }
  Calm; Start-Sleep -Milliseconds 600
  if ($picture) { Shot $picture }
  [Hand]::Click([Hand]::Button($title, $id)); $true
}
function Copies($from = "") { @(Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { -not $from -or $_.ExecutablePath -eq $from }) }
function Ends($file, $options) { $p = Start-Process $file $options -PassThru; if (-not $p.WaitForExit(90000)) { Shot "stuck"; $p.Kill(); return -1 }; $p.ExitCode }

$home0 = "$env:LOCALAPPDATA\Programs\Skew"; $other = "$env:LOCALAPPDATA\Skew elsewhere"; $data = "$env:LOCALAPPDATA\Skew"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"; $desktop = [Environment]::GetFolderPath("Desktop")
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Skew"; $run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
function Said($name) { (Get-ItemProperty $key -ErrorAction SilentlyContinue).$name }
function Traces { @($home0, $other, "$menu\Skew.lnk", "$menu\Skew extras", "$desktop\Skew.lnk", $key, "HKCU:\Software\Classes\Directory\shell\skewfiles") | Where-Object { Test-Path $_ } }
foreach ($i in 1..3) { Calm; Start-Sleep 4 }
if (-not (Until { [Hand]::Taskbar() } 20)) { Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 5; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }; $null = Until { [Hand]::Taskbar() } 40 }
if (-not (Test-Path $run)) { $null = New-Item $run -Force }
Check "nothing is there before: $(Traces)" (@(Traces).Count -eq 0 -and -not (Test-Path $data))

Say "Clicking through it, while Skew runs from another folder"
New-Item -ItemType Directory -Force "$data\profiles\main" | Out-Null
Set-Content "$data\profiles\main\config.toml" "[general]`nwelcomed = true`nupdates = false"
Set-Content "$data\folders.on" ""
# Opening a newer one has to bring that one, not the settings of the old.
$before = Join-Path ([IO.Path]::GetTempPath()) "skew before"; $null = New-Item -ItemType Directory -Force $before; $before = "$((Get-Item $before).FullName)\skew.exe"
Invoke-WebRequest "https://github.com/ThrashVoid/Skew---Rust-Only-Launcher-for-Win11/releases/download/v0.1.1/skew.exe" -OutFile $before
Start-Process $before
Check "an older one runs" (Until { -not [Hand]::Taskbar() } 30)
Start-Sleep 5
Start-Process $Exe
Check "the newer one takes its place" (Until { (Copies $before).Count -eq 0 -and (Copies $Exe).Count -gt 0 } 40)
Check "it runs" (Until { -not [Hand]::Taskbar() } 30)
Start-Process $Exe "--files"; Start-Sleep 3
Set-ItemProperty $run Skew "`"$Exe`""
Start-Process $Setup
Check "the first page is there, and its button goes on" (Press "Skew" 1 "1-folder")
Check "it is installed" (Until { (Test-Path "$home0\skew.exe") -and (Test-Path "$home0\Uninstall Skew.exe") } 60)
Check "it opens by itself" (Until { (Copies "$home0\skew.exe").Count -gt 0 } 30)
Check "      and takes the taskbar's place" (Until { -not [Hand]::Taskbar() } 30)
Start-Sleep 3; Shot "2-installed"
Check "nothing runs from the folder before" ((Copies $Exe).Count -eq 0)
Check "Start and the desktop have it, and a way to remove it" ((Test-Path "$menu\Skew.lnk") -and (Test-Path "$desktop\Skew.lnk") -and (Test-Path "$menu\Skew extras\Uninstall Skew.lnk"))
Check "Installed apps in Windows knows it: $(Said DisplayName) $(Said DisplayVersion), $(Said EstimatedSize) KB" ((Said UninstallString) -eq "`"$home0\Uninstall Skew.exe`"" -and (Said InstallLocation) -eq $home0 -and [Math]::Abs((Said EstimatedSize) - ((Get-Item $Exe).Length + (Get-Item $Files).Length) / 1KB) -lt 1000)
Check "Windows starts the installed one from now on" ((Get-ItemProperty $run).Skew -eq "`"$home0\skew.exe`"")
Check "the settings are kept" ((Get-Content "$data\profiles\main\config.toml" -Raw) -match "welcomed = true")

Check "the file explorer is there" ((Get-FileHash "$home0\skewfiles.exe").Hash -eq (Get-FileHash $Files).Hash)
function Explorers { @(Get-Process skewfiles -ErrorAction SilentlyContinue) }
Start-Process "$home0\skew.exe" "--files"
Check "      and Skew opens it" (Until { (Explorers).Count -gt 0 } 20)
Start-Sleep 4

Say "Again, over the one that runs"
New-Item -ItemType Directory -Force $home0 | Out-Null
Set-Content "$home0\mine.txt" "somebody's own"
$since = Get-Date
Check "it ends well" ((Ends $Setup "/S") -eq 0)
Start-Sleep 1
if ((Copies).Count -and (Get-WinEvent -FilterHashtable @{ LogName = "Microsoft-Windows-Shell-Core/Operational"; Id = 9707; StartTime = $since } -ErrorAction SilentlyContinue | Where-Object { $_.Message -match "skew" })) {
  # Explorer gets to what starts with Windows only minutes after signing in, and that was just now.
  Say "      Windows itself has started it, so once more"
  Check "it ends well again" ((Ends $Setup "/S") -eq 0)
}
Check "nothing was opened" ((Copies).Count -eq 0)
Check "the file explorer has ended, and is there" ((Explorers).Count -eq 0 -and (Get-FileHash "$home0\skewfiles.exe").Hash -eq (Get-FileHash $Files).Hash)
Check "the taskbar is back meanwhile" (Until { [Hand]::Taskbar() } 15)
Check "it is there" ((Get-FileHash "$home0\skew.exe").Hash -eq (Get-FileHash $Exe).Hash)

Say "Into another folder"
Check "it ends well" ((Ends $Setup "/S /D=$other") -eq 0)
Check "it is there, and gone where it was" ((Test-Path "$other\skew.exe") -and (Test-Path "$other\skewfiles.exe") -and -not (Test-Path "$home0\skewfiles.exe") -and -not (Test-Path "$home0\skew.exe") -and -not (Test-Path "$home0\Uninstall Skew.exe"))
Check "what is not ours stays" (Test-Path "$home0\mine.txt")
Check "the shortcuts follow" ((New-Object -ComObject WScript.Shell).CreateShortcut("$menu\Skew.lnk").TargetPath -eq "$other\skew.exe")
Check "an update goes there too" ((Ends $Setup "/S") -eq 0 -and (Said InstallLocation) -eq $other -and -not (Test-Path "$home0\skew.exe"))
Check "      with its uninstaller" (Test-Path "$other\Uninstall Skew.exe")
# As a virus scanner does it: the file is held while setup wants to write it.
$held = [IO.File]::Open("$other\Uninstall Skew.exe", "Open", "Read", "Read, Delete")
$p = Start-Process $Setup "/S" -PassThru; Start-Sleep 5; $held.Close()
Check "also when that is held for a while" ($p.WaitForExit(90000) -and $p.ExitCode -eq 0 -and (Test-Path "$other\Uninstall Skew.exe"))
Remove-Item $home0 -Recurse

Say "Removing it by clicking"
Start-Process "$other\skew.exe"
Check "it runs" (Until { -not [Hand]::Taskbar() } 30)
Start-Process "$other\skew.exe" "--files"
$null = Until { (Explorers).Count -gt 0 } 20
Start-Sleep 3
Start-Process "$other\Uninstall Skew.exe"
Check "it asks first" (Press "Skew" 1 "3-remove")
Check "it asks about the settings, and no is no" (Press "Skew" 7 "4-settings" 40)
Check "everything is gone" (Until { @(Traces).Count -eq 0 } 40)
Say "      left: $(Traces)"
Start-Sleep 2; Shot "5-removed"
Check "      also from what starts with Windows" ((Get-Item $run).Property -notcontains "Skew")
Check "the taskbar is back" (Until { [Hand]::Taskbar() } 15)
Check "no process is left" (Until { (Copies).Count -eq 0 -and (Explorers).Count -eq 0 } 15)
Check "the settings are still there" (Test-Path "$data\profiles\main\config.toml")
$null = Press "Skew" 1 "" 5 # its last page

Say "Without questions, from Skew's own option"
Check "installed" ((Ends $Setup "/S") -eq 0 -and (Test-Path "$home0\skew.exe"))
$null = Ends "$home0\skew.exe" "--uninstall --quiet --purge"
Check "everything is gone, settings too" (Until { @(Traces).Count -eq 0 -and -not (Test-Path $data) } 60)
Say "      left: $(Traces) $(if (Test-Path $data) { $data })"
# Explorer writes down what it starts after signing in, and it can take minutes to get there.
function Begun { Get-WinEvent -FilterHashtable @{ LogName = "Microsoft-Windows-Shell-Core/Operational"; Id = 9707 } -ErrorAction SilentlyContinue | Where-Object { $_.Message -match "skew" } | ForEach-Object { Say "      Windows itself, $($_.TimeCreated.ToString('T')): $($_.Message)" } }
Begun
Get-CimInstance Win32_Process | Where-Object { $_.Name -match "skew|explorer|^Un" } | ForEach-Object { $id = $_.ParentProcessId; Say "      runs: $($_.CommandLine), since $($_.CreationDate.ToString('T')), started by $((Get-Process -Id $id -ErrorAction SilentlyContinue).ProcessName) ($id)" }
Check "the taskbar is there" ([Hand]::Taskbar())

Say "While somebody starts it again"
Check "installed" ((Ends $Setup "/S") -eq 0 -and (Test-Path "$home0\skew.exe"))
$null = Ends "$home0\skew.exe" "--uninstall --quiet --purge"
# Its file is there for a second and a half longer, while what ran before ends.
Start-Sleep -Milliseconds 700
$began = try { [bool](Start-Process "$home0\skew.exe" -PassThru) } catch { $false }
Check "it was started" $began
Check "everything is gone, settings too" (Until { @(Traces).Count -eq 0 -and -not (Test-Path $data) } 60)
Say "      left: $(Traces) $(if (Test-Path $data) { $data })"
Check "the taskbar is there" (Until { [Hand]::Taskbar() } 15)
Check "no process is left" (Until { (Copies).Count -eq 0 } 15)

Say "$($failed.Count) failed"
exit [int]($failed.Count -gt 0)
