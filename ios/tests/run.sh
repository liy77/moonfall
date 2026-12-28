#!/bin/bash
# Runs the whole app on arm64 Linux, or on any Linux with qemu-aarch64 and the arm64 cross
# compiler, with fake_phone.c in place of iOS. Give it the object of
#   mikasa build ios/app.mika --target linux-arm64 -o app.o
# and it compares what the app does with the .expected files; --update rewrites them. Mocida checks
# every view.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
object="${1:?usage: run.sh app.o [--update]}"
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
"$cc" -static -O1 -Wall -Wextra -Wno-format-truncation -DMIKASA_AOT_MAIN -I "$mocida/src/headers" "$runtime" \
  "$here/fake_phone.c" "$mocida/src/native/native.c" "$mocida/src/native/material_region.c" "$object" -lm -o "$work/app"
export LUNA_ASSETS="$(cd "$here/../../ui/assets" && pwd)"
play() { "${run[@]}" "$work/app" < "$here/$1.txt" > "$work/$1" || { tail -40 "$work/$1"; return 1; }; }
play conversation & first=$!
LUNA_ENGLISH=1 play conversation.en & second=$!
wait "$first"
wait "$second"
if [[ "${2:-}" == --update ]]; then
  for name in conversation conversation.en; do cp "$work/$name" "$here/$name.expected"; done
else
  for name in conversation conversation.en; do diff -u "$here/$name.expected" "$work/$name"; done
  echo "both conversations went as expected"
fi
