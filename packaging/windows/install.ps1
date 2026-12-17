# Install QuickT for the current Windows user and add a Start Menu shortcut with a hotkey.
# Pressing the hotkey again while QuickT is focused hides it.
param([string]$Hotkey = 'CTRL+ALT+F12')
$ErrorActionPreference = 'Stop'

$dest = Join-Path $env:LOCALAPPDATA 'Programs\QuickT'
$exe = Join-Path $dest 'quickt.exe'
$running = Get-Process -Name quickt -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
if ($running) {
    throw 'QuickT is running. Press Esc in QuickT to close it, then run the installer again.'
}

foreach ($dir in $dest, (Join-Path $dest 'model'), (Join-Path $dest 'licenses')) {
    New-Item -ItemType Directory -Force $dir | Out-Null
}
Copy-Item (Join-Path $PSScriptRoot 'quickt.exe') $dest -Force
Copy-Item (Join-Path $PSScriptRoot 'model\*') (Join-Path $dest 'model') -Force
Copy-Item (Join-Path $PSScriptRoot 'licenses\*') (Join-Path $dest 'licenses') -Force
foreach ($f in 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'SHORTCUTS.md', 'uninstall.ps1', 'uninstall.cmd') {
    Copy-Item (Join-Path $PSScriptRoot $f) $dest -Force
}

$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'QuickT.lnk'
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($lnk)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $dest
$shortcut.Description = 'QuickT: prompting, sketching and reference companion'
$shortcut.Hotkey = $Hotkey
$shortcut.Save()

Write-Host "Installed QuickT to $dest"
Write-Host "Start Menu shortcut: $lnk"
Write-Host "Hotkey: $Hotkey (if it does nothing yet, sign out and back in once)"
Write-Host "Your data lives in $env:LOCALAPPDATA\QuickT and $env:APPDATA\QuickT"
