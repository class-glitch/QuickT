#!/usr/bin/env bash
# QuickT uninstaller. Keeps your sketches, references and dictionary unless --purge is given.
set -euo pipefail
BIN_DIR="$HOME/.local/bin"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/quickt"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/quickt"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps/quickt.svg"
BACKUP="$DATA_DIR/install-backup.env"
KB_PATH="/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/quickt/"
say() { printf '\033[1;38;5;208m▸\033[0m %s\n' "$*"; }

if command -v gsettings >/dev/null && gsettings list-schemas | grep -q org.gnome.settings-daemon.plugins.media-keys; then
  list=$(gsettings get org.gnome.settings-daemon.plugins.media-keys custom-keybindings)
  if [[ "$list" == *"$KB_PATH"* ]]; then
    new=$(python3 -I -c "import ast,sys; cur=sys.argv[1].replace('@as ',''); v=[x for x in ast.literal_eval(cur) if x!=sys.argv[2]]; print('[' + ', '.join(repr(x) for x in v) + ']')" "$list" "$KB_PATH")
    gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings "$new"
    gsettings reset-recursively "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:$KB_PATH" 2>/dev/null || true
    say "Removed the Super+Space shortcut"
  fi
  if [[ -f "$BACKUP" ]]; then
    orig=$(grep '^SWITCH_INPUT_SOURCE=' "$BACKUP" | cut -d= -f2-)
    [[ -n "$orig" ]] && gsettings set org.gnome.desktop.wm.keybindings switch-input-source "$orig" && say "Restored input-source shortcut: $orig"
    rm -f "$BACKUP"
  fi
fi

rm -f "$BIN_DIR/quickt" "$APP_DIR/quickt.desktop" "$ICON"
rm -rf "$DATA_DIR/model"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$APP_DIR" || true
say "Removed QuickT program files"

if [[ "${1:-}" == "--purge" ]]; then
  rm -rf "$DATA_DIR" "$CONFIG_DIR"
  say "Purged data and settings"
else
  say "Kept your data in $DATA_DIR and settings in $CONFIG_DIR (use --purge to delete them)"
fi
