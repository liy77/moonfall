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
# Pausing decorative animation must stop periodic wakeups and resume on return.
printf 'expect-timeout 90\npost 34 off\nexpect-timeout -1\npost 34 on\nexpect-timeout 90\n' | "${run[@]}" "$work/app" > "$work/motion"
# A visible goal clock survives Reduce Motion, but sleeps while the app is hidden.
"${run[@]}" "$work/app" > "$work/goal-clock" <<'END'
size 320 640
write /goal Test
tap Enviar
post 34 off
expect-timeout 1000
advance-seconds 65
expect-label 1min 05s
tap Pausar
expect-timeout -1
advance-seconds 120
expect-label 1min 05s
tap Retomar
expect-timeout 1000
post 34 background
expect-timeout -1
advance-seconds 7
post 34 off
expect-timeout 1000
expect-label 1min 12s
END
names=(conversation conversation.en harness)
jobs=()
for name in "${names[@]}"; do
  if [[ $name == *.en ]]; then export LUNA_ENGLISH=1; else unset LUNA_ENGLISH; fi
  play "$name" & jobs+=($!)
done
for job in "${jobs[@]}"; do wait "$job"; done
if [[ "${2:-}" == --update ]]; then
  for name in "${names[@]}"; do cp "$work/$name" "$here/$name.expected"; done
else
  for name in "${names[@]}"; do diff -u "$here/$name.expected" "$work/$name"; done
  echo "every conversation went as expected"
fi
