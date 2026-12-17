# Build the Windows zip: target\quickt-windows-x64\ (staging) and target\quickt-windows-x64.zip.
# Usage (from anywhere): powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $root

$exe = 'target\release\quickt.exe'
if (-not (Test-Path $exe)) {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
}

$name = 'quickt-windows-x64'
$stage = Join-Path 'target' $name
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
foreach ($dir in 'model', 'licenses', 'tests\scripts', 'tests\fixtures') {
    New-Item -ItemType Directory -Force (Join-Path $stage $dir) | Out-Null
}

Copy-Item $exe $stage
foreach ($f in 'model.safetensors', 'config.json', 'tokenizer.json', 'MODEL-README.md') {
    Copy-Item (Join-Path 'assets\model' $f) (Join-Path $stage 'model')
}
Copy-Item 'assets\fonts\*-OFL.txt' (Join-Path $stage 'licenses')
Copy-Item 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'CHANGELOG.md' $stage
Copy-Item 'docs\SHORTCUTS.md' $stage
foreach ($f in 'install.ps1', 'uninstall.ps1', 'run-tests.ps1', 'install.cmd', 'uninstall.cmd', 'run-tests.cmd', 'README-Windows.txt') {
    Copy-Item (Join-Path $PSScriptRoot $f) $stage
}
Copy-Item 'tests\scripts\*.qts' (Join-Path $stage 'tests\scripts')
Copy-Item 'tests\fixtures\*' (Join-Path $stage 'tests\fixtures') -Recurse

$zip = "$stage.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
Set-Content -Path "$zip.sha256" -Value "$hash  $name.zip" -Encoding ascii
Write-Host "$zip"
Write-Host "sha256 $hash"
