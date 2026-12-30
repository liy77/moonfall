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
# Catch SDK errors before building the compiler. CI only runs the compiler
# once, so skip optimizing the compiler itself. The app keeps its native profile.
if [[ ! -x "$MIKASA" ]]; then
    if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
        CARGO_PROFILE_DEV_DEBUG=0 cargo build --manifest-path "$compiler/Cargo.toml" --bin mikasa
        MIKASA="$compiler/target/debug/mikasa"
    else
        cargo build --release --manifest-path "$compiler/Cargo.toml" --bin mikasa
    fi
fi
export CFORGE_ONLINE=1 CFORGE_RELEASE=1
"$MIKASA" build --backend rust "$root/policy" >/dev/null
bundle="$root/dist/MoonFall.app"
if [[ "$(uname -m)" == x86_64 ]]; then
    # ort-sys only has ARM prebuilt libraries for Darwin. The official Intel
    # runtime implements API 23. Change only the generated Intel manifest.
    archive="onnxruntime-osx-x86_64-1.23.2"
    tmp=$(mktemp -d)
    trap 'rm -rf -- "$tmp"' EXIT
    curl -fLsS --retry 3 "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/$archive.tgz" -o "$tmp/ort.tgz"
    (cd "$tmp" && echo 'd10359e16347b57d9959f7e80a225a5b4a66ed7d7e007274a15cae86836485a6  ort.tgz' | shasum -a 256 -c - && tar -xzf ort.tgz)
    export ORT_LIB_LOCATION="$tmp/$archive/lib" ORT_PREFER_DYNAMIC_LINK=1 ORT_SKIP_DOWNLOAD=1
    CFORGE_CHECK=1 "$MIKASA" build .
    sed -i '' 's|^ort = "=2.0.0-rc.15"$|ort = { version = "=2.0.0-rc.15", default-features = false, features = ["std", "ndarray", "tracing", "api-23"] }|' dist/rust/Cargo.toml
    grep -q '"api-23"' dist/rust/Cargo.toml
    (cd dist/rust && cargo rustc --profile native --bin MoonFall -- -C link-arg=-Wl,-headerpad_max_install_names)
    cp dist/rust/target/native/MoonFall dist/MoonFall
else
    "$MIKASA" build .
fi
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$root/dist/MoonFall" "$bundle/Contents/MacOS/MoonFall"
if [[ "$(uname -m)" == x86_64 ]]; then
    mkdir -p "$bundle/Contents/Frameworks"
    lib="$bundle/Contents/Frameworks/libonnxruntime.dylib"
    install -m 755 "$ORT_LIB_LOCATION/libonnxruntime.dylib" "$lib"
    cp "$tmp/$archive/LICENSE" "$bundle/Contents/Resources/ONNXRuntime-LICENSE"
    old=$(otool -L "$bundle/Contents/MacOS/MoonFall" | awk '/libonnxruntime.*dylib/ { print $1 }')
    test -n "$old"
    install_name_tool -id '@rpath/libonnxruntime.dylib' "$lib"
    install_name_tool -change "$old" '@executable_path/../Frameworks/libonnxruntime.dylib' "$bundle/Contents/MacOS/MoonFall"
    codesign --force --sign - "$lib"
fi
cp tools/Info.plist "$bundle/Contents/Info.plist"
version=$(awk -F'"' '/^version = / {print $2;exit}' properties.kson)
plutil -replace CFBundleShortVersionString -string "$version" "$bundle/Contents/Info.plist"
plutil -lint "$bundle/Contents/Info.plist"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
"$bundle/Contents/MacOS/MoonFall" --bench
printf 'Built %s\n' "$bundle"
