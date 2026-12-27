# GitHub's Windows 11 on ARM opens an offer to install Linux again and again, in a window that comes to the front
# and takes any key for a yes. Here Windows starts a script that does nothing in its place.
# Only on GitHub's computers, which are thrown away afterwards: it changes a setting of the whole computer.
if ($env:GITHUB_ACTIONS -ne "true") { return }
Get-CimInstance Win32_Process -Filter "Name = 'wsl.exe'" | ForEach-Object {
  $by = Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue
  Write-Host "      closing wsl, which $($by.ProcessName) opened"
  Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
}
$nothing = "$env:ProgramData\nothing.vbs"
Set-Content $nothing "' Does nothing."
$key = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wsl.exe"
$null = New-Item $key -Force
Set-ItemProperty $key Debugger "`"$env:SystemRoot\System32\wscript.exe`" //B `"$nothing`""
