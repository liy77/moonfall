#!/bin/bash
# On macOS, build the MoonFall voice screen with the platform selected explicitly.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
projects="$(dirname "$root")/Projects"
mikasa="${MIKASA:-$projects/mikasa/target/release/mikasa}"
case "${1:-simulator}" in
  simulator) sdk=iphonesimulator; target=ios-simulator-arm64 ;;
  device) sdk=iphoneos; target=ios-arm64 ;;
  *) echo "usage: bash tools/build-ios-voice.sh [simulator|device]" >&2; exit 2 ;;
esac
if [[ "$(uname -s)" != Darwin ]]; then
  echo "This step needs macOS and Xcode. Run tests/test_ios_voice.py for ARM64 emulation." >&2
  exit 1
fi
if [[ ! -x "$mikasa" ]] || ! "$mikasa" build --help | grep -q 'ios-arm64'; then
  echo "Set MIKASA to a compiler with native ios-arm64 support." >&2
  exit 1
fi
xcrun --sdk "$sdk" --show-sdk-path >/dev/null
out="$root/dist/ios/voice/$target"
cmake -G Xcode -S "$root/ios/voice" -B "$out" \
  -DCMAKE_SYSTEM_NAME=iOS -DCMAKE_OSX_ARCHITECTURES=arm64 \
  -DCMAKE_OSX_SYSROOT="$sdk" -DCMAKE_OSX_DEPLOYMENT_TARGET=16.0 \
  -DMIKASA_CLI="$mikasa" -DPROJECTS="$projects"
args=()
if [[ "$sdk" == iphoneos ]]; then
  # An unsigned compile check by default. Signing stays with the developer.
  args+=(CODE_SIGNING_ALLOWED=NO)
fi
cmake --build "$out" --target MoonFall --config Release -- -sdk "$sdk" "${args[@]}"
app="$(find "$out" -name MoonFall.app -type d -print -quit)"
[[ -n "$app" && -x "$app/MoonFall" && -s "$app/0.png" && -s "$app/talk-0.png" ]]
plutil -lint "$app/Info.plist"
xcrun lipo "$app/MoonFall" -verify_arch arm64
echo "$app"
