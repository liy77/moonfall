#!/bin/bash
# Builds MoonFall for iPhone on a Mac with Xcode and CMake.
#
#   tools/build-ios.sh            dist/ios/MoonFall.ipa, for AltStore to sign and install
#   tools/build-ios.sh simulator  dist/ios/simulator/MoonFall.app, and bridge-test beside it
#
# Needs the Mocida and Mikasa checkouts next to this one, as in the README. MIKASA chooses
# another compiler.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
projects="$(dirname "$root")/Projects"
mocida="$projects/mocida/mocida"
runtime="$projects/mikasa/crates/astra-vm/runtime/mikasa_aot_rt.c"
case "${1:-device}" in
  device) sdk=iphoneos; target=ios-arm64; triple=arm64-apple-ios16.0 ;;
  simulator) sdk=iphonesimulator; target=ios-simulator-arm64; triple=arm64-apple-ios16.0-simulator ;;
  *) echo "usage: tools/build-ios.sh [device|simulator]" >&2; exit 2 ;;
esac
[[ "$(uname -s)" == Darwin ]] || { echo "The iOS SDK needs macOS. ios/tests/run.sh tests the app on Linux." >&2; exit 1; }
mikasa="${MIKASA:-$projects/mikasa/target/release/mikasa}"
if [[ ! -x "$mikasa" ]]; then
  cargo build --release --locked --manifest-path "$projects/mikasa/Cargo.toml" -p mikasa
fi

out="$root/dist/ios/${1:-device}"
app="$out/MoonFall.app"
mkdir -p "$out/obj"
rm -rf "$app"
mkdir -p "$app/luna" "$app/providers"

"$mikasa" check --backend native "$root/ios/app.mika" --target "$target"
rm -f "$out/obj/app.o" # the compiler does not replace a file
"$mikasa" build "$root/ios/app.mika" --target "$target" -o "$out/obj/app.o"

cmake -S "$mocida/src/native" -B "$out/mocida" -DCMAKE_SYSTEM_NAME=iOS -DCMAKE_OSX_SYSROOT="$sdk" \
  -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=16.0 -DCMAKE_BUILD_TYPE=Release
cmake --build "$out/mocida" --target mocida_native --parallel

cc=(xcrun --sdk "$sdk" clang -target "$triple" -O2 -Wall -Wextra -Werror=objc-method-access
    -Werror=incompatible-pointer-types -I "$mocida/src/headers")
"${cc[@]}" -c "$runtime" -o "$out/obj/runtime.o"
# Link the same opt-in QUIC peer transport as the desktop host.
peer_target=aarch64-apple-ios
if [[ "$sdk" == iphonesimulator ]]; then peer_target=aarch64-apple-ios-sim; fi
rustup target add "$peer_target"
IPHONEOS_DEPLOYMENT_TARGET=16.0 cargo build --locked --release --target "$peer_target" \
  --manifest-path "$projects/mikasa/crates/mikasa-quic/Cargo.toml" --target-dir "$root/dist/ios/peers"
peer_lib="$root/dist/ios/peers/$peer_target/release/libmikasa_quic.a"
bridge=()
for name in luna chat chatgpt mcp jev; do
  "${cc[@]}" -fobjc-arc -c "$root/ios/bridge/$name.m" -o "$out/obj/$name.o"
  bridge+=("$out/obj/$name.o")
done
# The Live Activity: a part of the app that starts it, and an extension that draws it.
swift() { xcrun --sdk "$sdk" swiftc -target "$1" -O -wmo -parse-as-library -swift-version 5 "${@:2}"; }
swift "$triple" -import-objc-header "$root/ios/bridge/luna.h" -module-name LunaBridge \
  -emit-object "$root/ios/island/activity.swift" "$root/ios/bridge/island.swift" -o "$out/obj/island.o"
bridge+=("$out/obj/island.o" "$peer_lib")
island="$app/PlugIns/LunaIsland.appex"
mkdir -p "$island"
swift "${triple/ios16.0/ios16.2}" -application-extension -module-name LunaIsland \
  "$root/ios/island/activity.swift" "$root/ios/island/widget.swift" \
  -framework SwiftUI -framework WidgetKit -Xlinker -e -Xlinker _NSExtensionMain -Xlinker -dead_strip -o "$island/LunaIsland"
xcrun strip -x "$island/LunaIsland"
cp "$root/ios/island/Info.plist" "$island/Info.plist"
# The iOS network interface lookup in libmikasa_quic uses res_9_*.
# Link the resolver in both the app and the simulator bridge test.
frameworks=(-lresolv)
for name in AVFoundation Contacts CoreGraphics CoreText EventKit Foundation SystemConfiguration Network ImageIO MessageUI Photos \
            QuartzCore SafariServices Security Speech UIKit UserNotifications Vision; do
  frameworks+=(-framework "$name")
done
xcrun --sdk "$sdk" clang++ -target "$triple" -fobjc-arc "$out/obj/app.o" "$out/obj/runtime.o" "${bridge[@]}" \
  "$out/mocida/libmocida_native.a" "${frameworks[@]}" -weak_framework ActivityKit \
  -L "$(xcrun --sdk "$sdk" --show-sdk-path)/usr/lib/swift" -L "$(dirname "$(xcrun --find swiftc)")/../lib/swift/$sdk" \
  -Wl,-rpath,/usr/lib/swift -Wl,-dead_strip -o "$app/MoonFall"
xcrun strip -x "$app/MoonFall"

cp "$root/ios/Info.plist" "$app/Info.plist"
cp -R "$root/ios/en.lproj" "$root/ios/pt-BR.lproj" "$app/"
mkdir -p "$app/i18n"
cp "$root"/ui/i18n/*.json "$app/i18n/"
# draw_luna uses three 32-frame moods and eight speech frames.
frames=()
for ((i = 0; i < 96; i++)); do
  printf -v frame 'motion-%03d.png' "$i"
  frames+=("$root/ui/assets/luna/$frame")
done
cp "${frames[@]}" "$root/ui/assets/luna/"talk-{0..7}.png "$app/luna/"
# The marks of the providers in ios/models.mika.
for name in grok openai gemini anthropic openrouter deepseek groq moonshot fireworks ollama lmstudio server jev; do
  cp "$root/ui/assets/providers/$name.png" "$app/providers/"
done
icon() { sips -z "$1" "$1" "$root/ios/icon.png" --out "$app/$2.png" >/dev/null; }
icon 120 "AppIcon60x60@2x"
icon 180 "AppIcon60x60@3x"
icon 152 "AppIcon76x76@2x~ipad"
icon 167 "AppIcon83.5x83.5@2x~ipad"
plutil -lint "$app/Info.plist" "$island/Info.plist" "$app"/*.lproj/*.strings
# Signed for nobody. AltStore and Xcode replace this with the owner's certificate.
codesign --force --sign - "$island"
codesign --force --sign - "$app"

if [[ "$sdk" == iphoneos ]]; then
  package="$out/package"
  rm -rf "$package"
  mkdir -p "$package/Payload"
  cp -R "$app" "$package/Payload/"
  rm -f "$root/dist/ios/MoonFall.ipa"
  (cd "$package" && zip -qry "$root/dist/ios/MoonFall.ipa" Payload)
  rm -rf "$package"
  ls -l "$root/dist/ios/MoonFall.ipa"
else
  # ios/tests/bridge.m: the same bridge with a program of its own, for `simctl spawn`.
  "${cc[@]}" -fobjc-arc -Dmain=luna_main -c "$root/ios/bridge/luna.m" -o "$out/obj/luna-test.o"
  "${cc[@]}" -fobjc-arc -c "$root/ios/tests/bridge.m" -o "$out/obj/bridge-test.o"
  xcrun --sdk "$sdk" clang++ -target "$triple" -fobjc-arc "$out/obj/bridge-test.o" "$out/obj/luna-test.o" "${bridge[@]:1}" \
    "${frameworks[@]}" -weak_framework ActivityKit -Wl,-sectcreate,__TEXT,__info_plist,"$root/ios/Info.plist" \
    -L "$(xcrun --sdk "$sdk" --show-sdk-path)/usr/lib/swift" -L "$(dirname "$(xcrun --find swiftc)")/../lib/swift/$sdk" \
    -Wl,-rpath,/usr/lib/swift -o "$out/bridge-test"
  codesign --force --sign - "$out/bridge-test"
  echo "$app"
fi
