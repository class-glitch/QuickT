#!/usr/bin/env bash
# QuickT installer — user-level only (no sudo). Re-running is safe (idempotent).
#   ./install.sh               build (if needed) and install, bind Super+Space on GNOME
#   ./install.sh --no-hotkey   install without touching GNOME keybindings
set -euo pipefail
cd "$(dirname "$0")"

BIN_DIR="$HOME/.local/bin"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/quickt"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
BACKUP="$DATA_DIR/install-backup.env"
KB_PATH="/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/quickt/"
HOTKEY="<Super>space"
WANT_HOTKEY=1
[[ "${1:-}" == "--no-hotkey" ]] && WANT_HOTKEY=0

say() { printf '\033[1;37m▸\033[0m %s\n' "$*"; }

if [[ ! -x target/release/quickt || -n "$(find src assets Cargo.toml Cargo.lock -newer target/release/quickt -print -quit)" ]]; then
  say "Building release binary (cargo build --release --locked)…"
  cargo build --release --locked
fi

say "Installing binary → $BIN_DIR/quickt"
mkdir -p "$BIN_DIR" "$DATA_DIR/model" "$DATA_DIR/licenses" "$APP_DIR" "$ICON_DIR"
install -m 755 target/release/quickt "$BIN_DIR/quickt.new"
mv -f "$BIN_DIR/quickt.new" "$BIN_DIR/quickt"

say "Installing semantic model (potion-base-8M, MIT) → $DATA_DIR/model"
install -m 644 assets/model/config.json assets/model/tokenizer.json assets/model/model.safetensors "$DATA_DIR/model/"
install -m 644 LICENSE THIRD_PARTY_NOTICES.md assets/model/MODEL-README.md \
  assets/fonts/AdwaitaSans-OFL.txt assets/fonts/JetBrainsMono-OFL.txt "$DATA_DIR/licenses/"

say "Installing desktop entry and icon"
sed "s|@BIN@|$BIN_DIR/quickt|" packaging/quickt.desktop > "$APP_DIR/quickt.desktop"
install -m 644 packaging/quickt.svg "$ICON_DIR/quickt.svg"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$APP_DIR" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "${ICON_DIR%/scalable/apps}" 2>/dev/null || true

if [[ $WANT_HOTKEY == 1 ]] && command -v gsettings >/dev/null && gsettings list-schemas | grep -q org.gnome.settings-daemon.plugins.media-keys; then
  # Back up the input-source bindings once, so uninstall can restore them exactly.
  if [[ ! -f "$BACKUP" ]]; then
    {
      echo "SWITCH_INPUT_SOURCE=$(gsettings get org.gnome.desktop.wm.keybindings switch-input-source | sed 's/^@as //')"
    } > "$BACKUP"
  fi
  current=$(gsettings get org.gnome.desktop.wm.keybindings switch-input-source)
  if [[ "$current" == *"$HOTKEY"* ]]; then
    say "Freeing Super+Space from input-source switching (Shift+Super+Space still switches)"
    python3 -I - "$current" "$HOTKEY" <<'PY' | xargs -0 gsettings set org.gnome.desktop.wm.keybindings switch-input-source
import ast, sys
cur = sys.argv[1].replace("@as ", "")
vals = [v for v in ast.literal_eval(cur) if v != sys.argv[2]]
sys.stdout.write("[" + ", ".join(repr(v) for v in vals) + "]")
PY
  fi
  list=$(gsettings get org.gnome.settings-daemon.plugins.media-keys custom-keybindings)
  if [[ "$list" != *"$KB_PATH"* ]]; then
    new=$(python3 -I -c "import ast,sys; cur=sys.argv[1].replace('@as ',''); v=ast.literal_eval(cur); v.append(sys.argv[2]); print('[' + ', '.join(repr(x) for x in v) + ']')" "$list" "$KB_PATH")
    gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings "$new"
  fi
  S="org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:$KB_PATH"
  gsettings set "$S" name "QuickT"
  gsettings set "$S" command "$BIN_DIR/quickt"
  gsettings set "$S" binding "$HOTKEY"
  say "Bound Super+Space → QuickT (press again to dismiss)"
else
  say "Skipped hotkey. Bind '$BIN_DIR/quickt' to a shortcut in your desktop settings."
fi

say "Done. Summon with Super+Space, or run: quickt"
say "Your data: $DATA_DIR   Settings & shortcuts: ${XDG_CONFIG_HOME:-$HOME/.config}/quickt/config.toml"
