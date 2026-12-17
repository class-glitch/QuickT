#!/usr/bin/env bash
# Record docs/demo-lookup.gif: vague questions typed into Lookup, one frame per keystroke.
# Needs a graphical session (DISPLAY), ffmpeg and a release build. Uses a throwaway QUICKT_HOME.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v ffmpeg >/dev/null || { echo "ffmpeg is required" >&2; exit 1; }
cargo build --release -q
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
script="$work/demo.qts"
list="$work/frames.txt"
queries=(
  "the eye doesn't know where to look first|Visual hierarchy"
  "my dropdown is hidden behind the header|Stacking context"
  "the model just agrees with everything I say|Sycophancy"
)
n=0
frame() { # name seconds
  printf 'shot f%04d\n' "$n" >> "$script"
  printf "file '%s/out/f%04d.png'\nduration %s\n" "$work" "$n" "$2" >> "$list"
  n=$((n + 1))
}
{ echo "wait 5"; echo "expect mode Lookup"; echo "wait-semantic"; } > "$script"
: > "$list"
frame start 1.2
for pair in "${queries[@]}"; do
  query=${pair%%|*} want=${pair#*|}
  echo "key Ctrl+A" >> "$script"
  echo "key Backspace" >> "$script"
  pending=""
  for ((i = 0; i < ${#query}; i++)); do
    ch=${query:i:1}
    # Script lines are trimmed, so a space is sent together with the next character.
    if [[ $ch == " " ]]; then pending=" "; continue; fi
    echo "type ${pending}$ch" >> "$script"
    pending=""
    frame type 0.07
  done
  echo "wait 4" >> "$script"
  echo "expect-contains top5 $want" >> "$script"
  frame result 2.8
done
# The concat demuxer ignores the last entry's duration unless the file is repeated.
tail -2 "$list" | head -1 >> "$list"
QUICKT_HOME="$work/home" ./target/release/quickt --script "$script" --out "$work/out" > "$work/log" 2>&1 \
  || { grep FAIL "$work/log" >&2; exit 1; }
ffmpeg -loglevel error -y -f concat -safe 0 -i "$list" \
  -vf "scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=64:stats_mode=diff[p];[b][p]paletteuse=dither=none" \
  -loop 0 docs/demo-lookup.gif
echo "wrote docs/demo-lookup.gif ($(du -h docs/demo-lookup.gif | cut -f1), $n frames)"
