#!/usr/bin/env bash
# Verify install.sh and uninstall.sh without touching the real HOME or GNOME settings.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked --offline -q
tmp=$(mktemp -d "${TMPDIR:-/tmp}/quickt-install-test.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/home" "$tmp/config" "$tmp/data" "$tmp/bin"
for tool in gsettings update-desktop-database gtk-update-icon-cache; do
  printf '#!/bin/sh\nexit 0\n' > "$tmp/bin/$tool"
  chmod +x "$tmp/bin/$tool"
done
env HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" \
  PATH="$tmp/bin:$PATH" ./install.sh --no-hotkey >/dev/null
test -x "$tmp/home/.local/bin/quickt"
test -f "$tmp/data/applications/quickt.desktop"
test -f "$tmp/data/icons/hicolor/scalable/apps/quickt.svg"
test -f "$tmp/data/quickt/model/model.safetensors"
test -f "$tmp/data/quickt/licenses/LICENSE"
test -f "$tmp/data/quickt/licenses/AdwaitaSans-OFL.txt"
test -f "$tmp/data/quickt/licenses/THIRD_PARTY_NOTICES.md"
test -f "$tmp/data/quickt/licenses/MODEL-README.md"
version=$(env HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" \
  "$tmp/home/.local/bin/quickt" --version)
[[ "$version" == "quickt 1.2.0" ]]
echo "keep" > "$tmp/data/quickt/user-data"
env HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" \
  PATH="$tmp/bin:$PATH" ./uninstall.sh >/dev/null
test ! -e "$tmp/home/.local/bin/quickt"
test ! -e "$tmp/data/applications/quickt.desktop"
test ! -e "$tmp/data/quickt/model"
test -f "$tmp/data/quickt/user-data"
env HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" \
  PATH="$tmp/bin:$PATH" ./uninstall.sh --purge >/dev/null
test ! -e "$tmp/data/quickt"
test ! -e "$tmp/config/quickt"
echo "install/uninstall isolated test: PASS"
