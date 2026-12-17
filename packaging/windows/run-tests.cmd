@echo off
rem One line, run from %TEMP%: uninstall deletes the folder this file is in.
cd /d "%TEMP%" & powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run-tests.ps1" %* & pause
