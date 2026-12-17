#!/usr/bin/env bash
# Build a self-contained QuickT directory with its offline model and notebook examples.
set -euo pipefail
cd "$(dirname "$0")/.."
# Keep local home and checkout paths out of the shipped binary; later prefixes win.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/quickt"
cargo build --locked --release
version=$(target/release/quickt --version)
name="quickt-${version#quickt }-linux-$(uname -m)"
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
base="$staging/$name"
mkdir -p "$base/bin" "$base/share/quickt/model" "$base/docs/examples" "$base/licenses"
install -m755 target/release/quickt "$base/bin/"
install -m644 assets/model/{model.safetensors,config.json,tokenizer.json,MODEL-README.md} "$base/share/quickt/model/"
install -m644 assets/fonts/{AdwaitaSans,JetBrainsMono}-OFL.txt "$base/licenses/"
install -m644 LICENSE THIRD_PARTY_NOTICES.md CHANGELOG.md "$base/"
install -m644 docs/{NOTEBOOK,SHORTCUTS}.md "$base/docs/"
install -m644 docs/examples/notebook.md "$base/docs/examples/"
cat > "$base/README.txt" <<'TXT'
Run ./bin/quickt from the extracted directory on a Linux desktop with X11 or XWayland
and OpenGL. Keep the share directory beside bin for offline semantic search.
The portable build uses your regular QuickT settings and data. For a separate profile,
set QUICKT_HOME to a different folder before launching.
Press F1 for shortcuts. The sample Markdown notebook is in docs/examples.
Drag-and-drop works without Zenity. PDF import requires pdftotext and timeout.
TXT
tar -C "$staging" -czf "target/$name.tar.gz" "$name"
# Bare file name so `sha256sum -c` works beside the downloaded tarball.
(cd target && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
cat "target/$name.tar.gz.sha256"
