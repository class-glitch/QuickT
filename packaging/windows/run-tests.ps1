# Run QuickT's scripted UI tests on this PC and bundle the results for review.
# Every run uses a fresh QUICKT_HOME under %TEMP%, so real QuickT data is never touched.
# Keep the PC otherwise idle while it runs (about 5 minutes); windows will open and close.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$exe = Join-Path $root 'quickt.exe'
$out = Join-Path $env:TEMP 'quickt-test-run'
$promptProj = Join-Path $env:TEMP 'qt-prompt-proj'
$exportProj = Join-Path $env:TEMP 'qt-export-proj'
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
foreach ($dir in $out, (Join-Path $out 'scripts'), $promptProj, $exportProj) {
    New-Item -ItemType Directory -Force $dir | Out-Null
}
$utf8 = New-Object System.Text.UTF8Encoding($false)
$summary = New-Object System.Collections.Generic.List[string]
$script:failed = 0

function Say([string]$line) {
    Write-Host $line
    $summary.Add($line)
}

function Quote([string]$s) { '"' + $s + '"' }

function Run-Script([string]$name, [string]$qtHome, [string]$script, [hashtable]$extraEnv = @{}) {
    # Linux scratch paths in the scripts become %TEMP% folders here.
    $text = [IO.File]::ReadAllText((Join-Path $root "tests\scripts\$script.qts"))
    $text = $text.Replace('/tmp/qt-prompt-proj', $promptProj).Replace('/tmp/qt-export-proj', $exportProj)
    $qts = Join-Path $out "scripts\$name.qts"
    [IO.File]::WriteAllText($qts, $text, $utf8)
    $shots = Join-Path $out $name
    $log = Join-Path $out "$name.log"
    $err = Join-Path $out "$name.err.log"

    $saved = @{}
    $env:QUICKT_HOME = $qtHome
    foreach ($k in $extraEnv.Keys) {
        $saved[$k] = [Environment]::GetEnvironmentVariable($k)
        [Environment]::SetEnvironmentVariable($k, $extraEnv[$k])
    }
    try {
        $p = Start-Process -FilePath $exe -WorkingDirectory $root -PassThru `
            -ArgumentList @('--script', (Quote $qts), '--out', (Quote $shots)) `
            -RedirectStandardOutput $log -RedirectStandardError $err
        $null = $p.Handle  # keeps ExitCode readable after exit
        if (-not $p.WaitForExit(180000)) {
            $p.Kill()
            $p.WaitForExit()
            $code = 'timeout'
        } else {
            $code = $p.ExitCode
        }
    } finally {
        Remove-Item Env:QUICKT_HOME -ErrorAction SilentlyContinue
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }

    if ($code -eq 0) {
        $frames = Select-String -Path $log -Pattern '^frames frame-cpu' | Select-Object -First 1
        Say ('  {0,-18} PASS  {1}' -f $name, $(if ($frames) { $frames.Line -replace '^frames ', '' }))
    } else {
        $script:failed++
        Say ('  {0,-18} FAIL  (exit {1})' -f $name, $code)
        Get-Content $log, $err -ErrorAction SilentlyContinue |
            Where-Object { $_ -match 'FAIL|error|panic' } |
            Select-Object -First 15 | ForEach-Object { Say "      $_" }
    }
}

Say "QuickT Windows test run $(Get-Date -Format s)"
Say ("version: " + (& $exe --version 2>&1 | Out-String).Trim())
$os = Get-CimInstance Win32_OperatingSystem
Say "os: $($os.Caption) $($os.Version) $($os.OSArchitecture)"
Get-CimInstance Win32_VideoController | ForEach-Object { Say "gpu: $($_.Name) driver $($_.DriverVersion)" }
Say "screen scale: $((Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' -ErrorAction SilentlyContinue).AppliedDPI) dpi"
Say '== runtime scripts'

Run-Script 'notebook' (Join-Path $out 'h-notebook') 'notebook'
Run-Script 'carousel' (Join-Path $out 'h-carousel') 'carousel'
Run-Script 'smoke' (Join-Path $out 'h-smoke') 'smoke'
Run-Script 'import-formats' (Join-Path $out 'h-import-formats') 'import-formats'
# Expected layouts are Poppler's; Xpdf's pdftotext (e.g. from Git for Windows) differs.
$poppler = (Get-Command pdftotext -ErrorAction SilentlyContinue) -and
    ((cmd /c 'pdftotext -v 2>&1' | Out-String) -match 'Poppler')
if ($poppler) {
    $h = Join-Path $out 'h-import'
    Run-Script 'import-terms' $h 'import-terms'
    Run-Script 'import-restart' $h 'import-restart'
    Run-Script 'import-pdf-formats' (Join-Path $out 'h-import-pdf') 'import-pdf-formats'
} else {
    Say '  PDF import scripts: skipped (Poppler pdftotext is not on PATH)'
}
Run-Script 'sketch' (Join-Path $out 'h-sketch') 'sketch'
Run-Script 'shortcuts' (Join-Path $out 'h-shortcuts') 'shortcuts'
Run-Script 'clipboard' (Join-Path $out 'h-clip') 'clipboard'

$h = Join-Path $out 'h-persist'
Run-Script 'persist-1' $h 'persist-1'
Run-Script 'persist-2' $h 'persist-2'
$r = Join-Path $out 'h-recover'
Copy-Item $h $r -Recurse  # after persist-2 the .bak holds the 2-shape sketch
Run-Script 'persist-3' $h 'persist-3'
[IO.File]::WriteAllText((Join-Path $r 'data\sketch.json'), '{"v":1,"shapes":[{"id":', $utf8)  # a torn write
Run-Script 'recover' $r 'recover'
if (Get-ChildItem (Join-Path $r 'data') -Filter 'sketch.corrupt-*' -ErrorAction SilentlyContinue) {
    Say '  damaged file quarantined: yes'
} else {
    Say '  damaged file quarantined: NO'; $script:failed++
}

$m = Join-Path $out 'h-migrate'
New-Item -ItemType Directory -Force (Join-Path $m 'data') | Out-Null
$brief = '{"v":1,"title":"Old shop brief","observation":"Buttons look identical.","intent":"","change":"","verification":"","pinned":[],"include_sketch":true,"recent_dirs":[]}'
[IO.File]::WriteAllText((Join-Path $m 'data\brief.json'), $brief, $utf8)
Run-Script 'migrate' $m 'migrate'
if ([IO.File]::ReadAllText((Join-Path $m 'data\brief.json')) -ceq $brief) {
    Say '  old brief.json untouched: yes'
} else {
    Say '  old brief.json untouched: NO'; $script:failed++
}

$h = Join-Path $out 'h-prompt'
Run-Script 'prompt-1' $h 'prompt-1'
Run-Script 'prompt-2' $h 'prompt-2'
Run-Script 'offline' (Join-Path $out 'h-offline') 'offline' @{ HTTPS_PROXY = 'http://127.0.0.1:9' }  # env names are case-insensitive here

Say '== headless benchmark'
$env:QUICKT_HOME = Join-Path $out 'h-bench'
& $exe --bench 2>&1 | Out-File -FilePath (Join-Path $out 'bench.log') -Encoding utf8
Remove-Item Env:QUICKT_HOME
Get-Content (Join-Path $out 'bench.log') | ForEach-Object { Say "  $_" }

if ($script:failed -eq 0) { Say 'ALL PASSED' } else { Say "SOME TESTS FAILED ($($script:failed))" }
[IO.File]::WriteAllLines((Join-Path $out 'summary.txt'), $summary, $utf8)

$zip = Join-Path ([Environment]::GetFolderPath('Desktop')) 'quickt-test-results.zip'
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $out '*') -DestinationPath $zip
Write-Host ''
Write-Host "Results saved to $zip - please send that file back."
