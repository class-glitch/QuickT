#!/usr/bin/env bash
# Full regression suite: unit tests + scripted runtime tests in a real window.
# Needs a running graphical session (DISPLAY or WAYLAND_DISPLAY). Network scripts are opt-in: NET=1.
set -uo pipefail
cd "$(dirname "$0")/.."
BIN=./target/release/quickt
OUT=${OUT:-/tmp/quickt-test-run}
rm -rf "$OUT"; mkdir -p "$OUT"
mkdir -p /tmp/qt-prompt-proj /tmp/qt-export-proj
fail=0
run() { # name home script
  local name=$1 home=$2 script=$3
  if QUICKT_HOME="$home" timeout 180 "$BIN" --script "$script" --out "$OUT/$name" > "$OUT/$name.log" 2>&1; then
    printf '  %-14s PASS  %s\n' "$name" "$(grep -E '^frames frame-cpu' "$OUT/$name.log" | sed 's/frames //')"
  else
    printf '  %-14s FAIL\n' "$name"; grep -E 'FAIL' "$OUT/$name.log" | sed 's/^/      /'; fail=1
  fi
}
echo "== unit tests"; cargo test --release -q 2>&1 | grep -E "test result|FAILED|panicked" || fail=1
cargo build --release -q || exit 1
echo "== install/uninstall"
tests/install-test.sh || fail=1
echo "== runtime scripts"
run notebook "$OUT/h-notebook" tests/scripts/notebook.qts
run carousel "$OUT/h-carousel" tests/scripts/carousel.qts
run smoke   "$OUT/h-smoke"  tests/scripts/smoke.qts
if command -v pdftotext >/dev/null && command -v timeout >/dev/null; then
  run import-terms "$OUT/h-import" tests/scripts/import-terms.qts
  run import-restart "$OUT/h-import" tests/scripts/import-restart.qts
  run import-formats "$OUT/h-import-formats" tests/scripts/import-formats.qts
  run import-pdf-formats "$OUT/h-import-pdf" tests/scripts/import-pdf-formats.qts
else
  echo "  import terms: skipped (requires pdftotext and timeout)"
fi
run sketch  "$OUT/h-sketch" tests/scripts/sketch.qts
run shortcuts "$OUT/h-shortcuts" tests/scripts/shortcuts.qts
run clipboard "$OUT/h-clip" tests/scripts/clipboard.qts
H="$OUT/h-persist"
run persist-1 "$H" tests/scripts/persist-1.qts
run persist-2 "$H" tests/scripts/persist-2.qts
R="$OUT/h-recover"; rm -rf "$R"; cp -a "$H" "$R"   # after persist-2 the .bak holds the 2-shape sketch
run persist-3 "$H" tests/scripts/persist-3.qts
printf '{"v":1,"shapes":[{"id":' > "$R/data/sketch.json"   # simulate a torn write
run recover "$R" tests/scripts/recover.qts
ls "$R"/data/sketch.corrupt-* >/dev/null 2>&1 && echo "  damaged file quarantined: yes" || { echo "  damaged file quarantined: NO"; fail=1; }
M="$OUT/h-migrate"; mkdir -p "$M/data"
printf '{"v":1,"title":"Old shop brief","observation":"Buttons look identical.","intent":"","change":"","verification":"","pinned":[],"include_sketch":true,"recent_dirs":[]}' > "$M/data/brief.json"
cp "$M/data/brief.json" "$M/brief.orig"
run migrate "$M" tests/scripts/migrate.qts
cmp -s "$M/data/brief.json" "$M/brief.orig" && echo "  old brief.json untouched: yes" || { echo "  old brief.json untouched: NO"; fail=1; }
P="$OUT/h-prompt"
run prompt-1 "$P" tests/scripts/prompt-1.qts
run prompt-2 "$P" tests/scripts/prompt-2.qts
https_proxy=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 run offline "$OUT/h-offline" tests/scripts/offline.qts
if [[ "${NET:-0}" == 1 ]]; then
  run flow      "$OUT/h-flow" tests/scripts/flow.qts
  run knowledge "$OUT/h-know" tests/scripts/knowledge.qts
fi
echo "== headless benchmark"; QUICKT_HOME="$OUT/h-bench" "$BIN" --bench | sed 's/^/  /'
[[ $fail == 0 ]] && echo "ALL PASSED" || echo "SOME TESTS FAILED"
exit $fail
