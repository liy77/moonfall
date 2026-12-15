#!/usr/bin/env bash
# Start MoonFall UI (owns brain as a separate process + tray).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "→ vendor deps (Cursor SDK)"
( cd vendor && npm install --silent )

echo "→ brain binary"
(
  cd brain
  export CARGO_TARGET_DIR="$PWD/target"
  cargo build --release -q
)

echo "→ UI (tray + brain supervisor)"
export MOCIDA_INCLUDE_DIR="${MOCIDA_INCLUDE_DIR:-$ROOT/../mocida/mocida/src/headers}"
export MOCIDA_LIB_DIR="${MOCIDA_LIB_DIR:-$ROOT/../mocida/mocida/build/darwin/release-shared}"
if [[ -d "$MOCIDA_LIB_DIR" ]]; then
  export DYLD_LIBRARY_PATH="$MOCIDA_LIB_DIR:${DYLD_LIBRARY_PATH:-}"
  export RUSTFLAGS="${RUSTFLAGS:--C link-arg=-Wl,-rpath,$MOCIDA_LIB_DIR}"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/app/target}"
cargo run --release --manifest-path app/Cargo.toml
