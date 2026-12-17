QuickT for Windows 10/11 (64-bit)
=================================

This is an unsigned test build. Windows SmartScreen may say "Windows protected your PC":
click "More info", then "Run anyway".

Install
  1. Extract the whole zip to a folder (right-click > Extract All).
  2. Double-click install.cmd.
     QuickT is copied to %LOCALAPPDATA%\Programs\QuickT and gets a Start Menu shortcut.
  3. Press Ctrl+Alt+F12 to open QuickT. Press it again to hide QuickT.
     If the hotkey does nothing at first, sign out of Windows and back in once.
     You can also start QuickT from the Start Menu.
  Press F1 inside QuickT to see all shortcuts.

Run the tests (please do this once)
  Double-click run-tests.cmd and leave the PC alone for about 5 minutes. QuickT windows
  will open and close by themselves. When it finishes, it saves quickt-test-results.zip
  on the Desktop. Please send that file back.
  The tests use temporary folders only and never touch your QuickT data.

PDF import (optional)
  Importing terminology from PDF files needs pdftotext from Poppler for Windows.
  Put its bin folder on PATH. Markdown import works without it.

Your data
  Notes, sketches and board:  %LOCALAPPDATA%\QuickT
  Settings (config.toml):     %APPDATA%\QuickT

Uninstall
  Double-click uninstall.cmd in %LOCALAPPDATA%\Programs\QuickT (or in this folder).
  Your data folders are kept; delete them yourself if you want them gone.
