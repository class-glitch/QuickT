# Remove the QuickT program and its Start Menu shortcut. Your data is kept.
$ErrorActionPreference = 'Stop'

$dest = Join-Path $env:LOCALAPPDATA 'Programs\QuickT'
$exe = Join-Path $dest 'quickt.exe'
$running = Get-Process -Name quickt -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
if ($running) {
    throw 'QuickT is running. Press Esc in QuickT to close it, then run the uninstaller again.'
}

$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'QuickT.lnk'
if (Test-Path $lnk) { Remove-Item $lnk -Force }
# Only remove a folder that really is a QuickT install.
if (Test-Path $exe) {
    Set-Location $env:TEMP
    Remove-Item $dest -Recurse -Force
}

Write-Host 'QuickT removed. Your data was kept in:'
Write-Host "  $env:LOCALAPPDATA\QuickT"
Write-Host "  $env:APPDATA\QuickT"
Write-Host 'Delete those folders yourself if you want it gone too.'
