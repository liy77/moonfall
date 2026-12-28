#!/usr/bin/env bash
# Build a local, ad-hoc signed app on a Mac. No certificate is needed for development.
set -euo pipefail
[[ $(uname -s) == Darwin ]] || { echo "Run this build on macOS." >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
projects="$root/../Projects"
sdk="$projects/mocida"
compiler="$projects/mikasa"
: "${MIKASA:=$compiler/target/release/mikasa}"
if [[ ! -x "$MIKASA" ]]; then
    cargo build --release --manifest-path "$compiler/Cargo.toml" --bin mikasa
fi
export MOCIDA_INCLUDE_DIR="$sdk/mocida/src/headers" MOCIDA_STATIC=1 MOCIDA_NATIVE_WEBVIEW=0
export MOCIDA_LIB_DIR="$sdk/build/native-mac-$(uname -m)"
export MOCIDA_NATIVE_SCENE3D_LIB_DIR="$sdk/build/metal-$(uname -m)"
native="$sdk/mocida/src/native"
cmake -S "$native" -B "$MOCIDA_LIB_DIR" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DMOCIDA_BUILD_TESTS=OFF -DMOCIDA_NATIVE_UI=ON -DMOCIDA_NATIVE_WEBVIEW=OFF
cmake -S "$native/scene3d" -B "$MOCIDA_NATIVE_SCENE3D_LIB_DIR" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release -DMOCIDA_BUILD_TESTS=OFF -DMOCIDA_NATIVE_METAL=ON
cmake --build "$MOCIDA_LIB_DIR" --parallel
cmake --build "$MOCIDA_NATIVE_SCENE3D_LIB_DIR" --parallel
export CFORGE_ONLINE=1 CFORGE_RELEASE=1
"$MIKASA" build .
bundle="$root/dist/MoonFall.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$root/dist/MoonFall" "$bundle/Contents/MacOS/MoonFall"
cp tools/Info.plist "$bundle/Contents/Info.plist"
version=$(awk -F'"' '/^version = / {print $2;exit}' properties.kson)
plutil -replace CFBundleShortVersionString -string "$version" "$bundle/Contents/Info.plist"
plutil -lint "$bundle/Contents/Info.plist"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
"$bundle/Contents/MacOS/MoonFall" --bench
printf 'Built %s\n' "$bundle"
