#!/bin/bash
# Same linux-arm64 object as run.sh, without a phone or network access.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
object="${1:?usage: voice_layout.sh app.o}"
runtime="${MIKASA_RUNTIME:-$(dirname "$object")/mikasa_aot_rt.c}"
mocida="${MOCIDA:-$here/../../../Projects/mocida/mocida}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cc=gcc
run=()
if [[ "$(uname -m)" != aarch64 ]]; then
  cc=aarch64-linux-gnu-gcc
  run=(qemu-aarch64)
fi
"$cc" -static -O1 -DMIKASA_AOT_MAIN -I "$mocida/src/headers" "$runtime" \
  "$here/voice_layout.c" "$mocida/src/native/native.c" "$mocida/src/native/material_region.c" "$object" -lm -o "$work/app"
export LUNA_ASSETS="$(cd "$here/../../ui/assets" && pwd)"
ulimit -c 0
for action in "Conversar por voz" "Talk by voice"; do
  if [[ $action == Talk* ]]; then export LUNA_ENGLISH=1; else unset LUNA_ENGLISH; fi
  {
    echo "tap $action"
    for h in 480 300 240 239 220 174 146 320 620 760; do echo "size 320 $h"; done
  } | "${run[@]}" "$work/app"
done
