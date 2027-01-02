# Every theme on a real desktop, one after the other in the same Skew, chosen in Settings with the mouse as people do:
# the dock, Start and its search, quick settings, the day, the menus and the switcher with its seats.
#   pwsh scripts/themes-test.ps1 -Exe target\release\skew.exe -Out shots
param([Parameter(Mandatory)][string]$Exe, [string]$Out = "themes-test")
$ErrorActionPreference = "Stop"
& "$PSScriptRoot\quiet.ps1"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
. "$PSScriptRoot\hand.ps1"
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Keys {
  [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint how, UIntPtr extra);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint how);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public static void Down(byte k) { keybd_event(k, (byte)MapVirtualKey(k, 0), 0, UIntPtr.Zero); Thread.Sleep(40); }
  public static void Up(byte k) { keybd_event(k, (byte)MapVirtualKey(k, 0), 2, UIntPtr.Zero); Thread.Sleep(40); }
  public static void Tap(byte k) { Down(k); Up(k); }
}
"@
$env:SKEW_HOME = Join-Path ([IO.Path]::GetTempPath()) "skew-themes-test"
Remove-Item $env:SKEW_HOME -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:SKEW_HOME\profiles\main" | Out-Null
$config = "$env:SKEW_HOME\profiles\main\config.toml"
Set-Content $config "[general]`nwelcomed = true`nupdates = false"
$no = [Hand]::Size(1920, 1080); Start-Sleep 2
[Hand]::Real(); [Hand]::Animations()
# Two programs that are not Skew's, for the switcher.
$one = Start-Process charmap -PassThru; $null = Wait 20 { [Hand]::Titled($one.Id) -ne [IntPtr]::Zero }; $a = [Hand]::Titled($one.Id)
$two = Start-Process notepad -PassThru
# The one of Windows 11 takes its time, and comes from another process than the one started.
function Notepad { Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { [Hand]::Titled($_.Id) } | Where-Object { $_ -ne [IntPtr]::Zero } | Select-Object -First 1 }
$null = Wait 30 { $null -ne (Notepad) }; Start-Sleep 3; $b = Notepad
Say "      for the switcher: $([Hand]::Title($a)), $([Hand]::Title($b))"
Start-Process $Exe -RedirectStandardError "$Out\said.txt"
$null = Wait 30 { (Parts "--watch").Count -gt 0 }; Start-Sleep 6
$dock = Get-CimInstance Win32_Process -Filter "Name = 'skew.exe'" | Where-Object { $_.CommandLine -notmatch " --\w" } | Select-Object -First 1 -ExpandProperty ProcessId
function Escape { [Keys]::Tap(0x1B); Start-Sleep -Milliseconds 700 }
foreach ($theme in "Graphite", "Clear", "Daylight", "Cove", "Classic", "Graphite again") {
  $name = ($theme -split " ")[0]; $low = $theme.ToLower() -replace " ", "-"; Say $theme
  if ($theme -ne "Graphite") {
    $null = Point $dock "Quick settings*" "Right"; $null = Point $dock "Settings"; $null = Point $dock "Appearance"; $null = Point $dock $name
    Check "${theme}: a click chooses it" (Wait 5 { (Get-Content $config -Raw) -match "(?m)^design = `"$name`"" -or ($name -eq "Graphite" -and (Get-Content $config -Raw) -notmatch "(?m)^design = `"c") })
    Check "${theme}: Settings stay open" (There $dock "Appearance"); Start-Sleep 1; Shot "$low-settings"; Escape
  }
  [Hand]::Away(); Start-Sleep 2; Shot "$low-dock"
  Check "${theme}: the dock has its parts" ((There $dock "Start" 2) -and (There $dock "Quick settings*" 2) -and (There $dock "Character Map*" 2))
  $null = Point $dock "Start"
  Check "${theme}: a click opens Start" (There $dock "Search apps, files and the web"); Start-Sleep 1; Shot "$low-start"
  [Windows.Forms.SendKeys]::SendWait("notepad"); Start-Sleep 1
  Check "${theme}: typing finds an app" (There $dock "Notepad*"); Shot "$low-search"
  Escape; if (There $dock "Search apps, files and the web" 0) { Escape }
  Check "${theme}: Escape closes Start" (-not (There $dock "Search apps, files and the web" 1))
  $null = Point $dock "Quick settings*"
  Check "${theme}: a click opens the quick settings" (There $dock "*olume*"); Shot "$low-quick"; Escape
  if (There $dock "Home*" 1) { $null = Point $dock "Home*"; Check "${theme}: the clock opens the day" (There $dock "Add to *"); Shot "$low-day"; Escape }
  $null = Point $dock "Start" "Right"
  Check "${theme}: the right button on Start offers to leave" (There $dock "Shut down"); Shot "$low-leave"; Escape
  $null = Point $dock "Character Map*" "Right"
  Check "${theme}: an app has its menu" (There $dock "Close*"); Shot "$low-menu"; Escape
  # Alt+Tab to the window before, once quickly and once by looking.
  foreach ($w in $a, $b) { [void][Hand]::ShowWindow($w, 6); Start-Sleep -Milliseconds 300; [void][Hand]::ShowWindow($w, 9); Start-Sleep -Milliseconds 600 }
  $from = [Keys]::GetForegroundWindow()
  [Keys]::Down(0x12); [Keys]::Tap(0x09); [Keys]::Up(0x12)
  Check "${theme}: a quick Alt+Tab goes to the window before" (Wait 3 { $now = [Keys]::GetForegroundWindow(); $now -ne $from -and ($now -eq $a -or $now -eq $b) })
  Say "      from $([Hand]::Title($from)) to $([Hand]::Title([Keys]::GetForegroundWindow()))"
  [Keys]::Down(0x12); [Keys]::Tap(0x09); Start-Sleep 1
  Check "${theme}: holding Alt shows the windows" (There $dock "Character Map*" 2); Shot "$low-seats"
  [Keys]::Tap(0x09); Start-Sleep -Milliseconds 400; Shot "$low-seats-next"
  [Keys]::Tap(0x1B); [Keys]::Up(0x12); Start-Sleep 1
  # The first app to come has the first seat, whose key is Q on this keyboard, and A is the fourth.
  if ($name -ne "Classic") {
    $went = @()
    foreach ($key in 0x51, 0x57, 0x45) {
      [Keys]::Down(0x12); [Keys]::Tap(0x09); Start-Sleep -Milliseconds 500; [Keys]::Tap($key); Start-Sleep -Milliseconds 700; [Keys]::Up(0x12); Start-Sleep -Milliseconds 300
      $went += [Keys]::GetForegroundWindow()
    }
    Check "${theme}: the keys of the seats go to their windows" (($went -contains $a) -and ($went -contains $b))
    if (-not $seats) { $seats = $went } else { Check "${theme}: every app kept its seat" ("$went" -eq "$seats") }
  }
}
Get-Content "$Out\said.txt" -ErrorAction SilentlyContinue | ForEach-Object { Say "      Skew said: $_" }
Check "it is still the same Skew" ($null -ne (Get-Process -Id $dock -ErrorAction SilentlyContinue))
Start-Process $Exe "--quit" -Wait
foreach ($p in $one, $two) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if ($failed) { Say "$($failed.Count) failed: $($failed -join '; ')"; exit 1 }
Say "all good"
