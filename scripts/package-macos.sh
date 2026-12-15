#!/usr/bin/env bash
# Build MoonFall.app (ad-hoc signed) and optionally open it.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_OUT="${1:-$ROOT/dist/MoonFall.app}"
OPEN_AFTER="${OPEN_AFTER:-1}"

export MOCIDA_INCLUDE_DIR="${MOCIDA_INCLUDE_DIR:-$ROOT/../mocida/mocida/src/headers}"
export MOCIDA_LIB_DIR="${MOCIDA_LIB_DIR:-$ROOT/../mocida/mocida/build/darwin/release-shared}"
if [[ -d "$MOCIDA_LIB_DIR" ]]; then
  export DYLD_LIBRARY_PATH="$MOCIDA_LIB_DIR:${DYLD_LIBRARY_PATH:-}"
  export RUSTFLAGS="${RUSTFLAGS:--C link-arg=-Wl,-rpath,@executable_path -C link-arg=-Wl,-rpath,$MOCIDA_LIB_DIR}"
fi

echo "→ build brain"
(
  cd "$ROOT/brain"
  export CARGO_TARGET_DIR="$PWD/target"
  cargo build --release -q
)

echo "→ build UI"
(
  cd "$ROOT/app"
  export CARGO_TARGET_DIR="$PWD/target"
  cargo build --release -q
)

echo "→ vendor npm (Cursor SDK)"
( cd "$ROOT/vendor" && npm install --silent )

echo "→ assemble $APP_OUT"
rm -rf "$APP_OUT"
mkdir -p "$APP_OUT/Contents/MacOS" "$APP_OUT/Contents/Resources" "$APP_OUT/Contents/Frameworks"

cp "$ROOT/app/target/release/moonfall" "$APP_OUT/Contents/MacOS/moonfall"
cp "$ROOT/brain/target/release/moonfall-brain" "$APP_OUT/Contents/MacOS/moonfall-brain"
chmod +x "$APP_OUT/Contents/MacOS/moonfall" "$APP_OUT/Contents/MacOS/moonfall-brain"

# Ship libmocida + SDL beside the binary (Remote Control pattern) AND in Frameworks.
# LaunchServices clears DYLD_LIBRARY_PATH — @executable_path rpath is required.
MACOS="$APP_OUT/Contents/MacOS"
FW="$APP_OUT/Contents/Frameworks"
copy_lib() {
  local src="$1"
  [[ -f "$src" ]] || return 0
  cp -f "$src" "$FW/"
  cp -f "$src" "$MACOS/"
}
copy_lib "$MOCIDA_LIB_DIR/libmocida.dylib"
for p in \
  "$HOME/.local/share/mocida/lib/libSDL3.0.dylib" \
  "$HOME/.local/share/mocida/lib/libSDL3.dylib" \
  "$HOME/.local/share/mocida/lib/libSDL3_ttf.0.dylib" \
  "$HOME/.local/share/mocida/lib/libSDL3_image.0.dylib"
do
  copy_lib "$p"
done
# Prefer versioned SDL names the binary links against.
[[ -f "$MACOS/libSDL3.dylib" && ! -f "$MACOS/libSDL3.0.dylib" ]] && cp -f "$MACOS/libSDL3.dylib" "$MACOS/libSDL3.0.dylib"
[[ -f "$FW/libSDL3.dylib" && ! -f "$FW/libSDL3.0.dylib" ]] && cp -f "$FW/libSDL3.dylib" "$FW/libSDL3.0.dylib"
# Drop absolute build rpaths baked by cargo; keep only executable-relative.
EXISTING_RPATHS="$(otool -l "$MACOS/moonfall" | awk '/path / && prev~/LC_RPATH/{print $2} {prev=$0}')"
while IFS= read -r rp; do
  [[ -z "$rp" ]] && continue
  [[ "$rp" == @executable_path* ]] && continue
  install_name_tool -delete_rpath "$rp" "$MACOS/moonfall" 2>/dev/null || true
done <<< "$EXISTING_RPATHS"
install_name_tool -add_rpath "@executable_path" "$MACOS/moonfall" 2>/dev/null || true
install_name_tool -add_rpath "@executable_path/../Frameworks" "$MACOS/moonfall" 2>/dev/null || true
if otool -L "$MACOS/moonfall" | grep -q libmocida; then
  OLD="$(otool -L "$MACOS/moonfall" | awk '/libmocida/{print $1; exit}')"
  if [[ -n "$OLD" && "$OLD" != "@rpath/libmocida.dylib" ]]; then
    install_name_tool -change "$OLD" "@rpath/libmocida.dylib" \
      "$MACOS/moonfall" 2>/dev/null || true
  fi
fi
xattr -cr "$APP_OUT" 2>/dev/null || true
# libmocida ships absolute SDL rpaths from the mocida build tree — rewrite so
# LaunchServices (no DYLD_LIBRARY_PATH) finds the copies next to the binary.
for LIB in "$MACOS/libmocida.dylib" "$FW/libmocida.dylib"; do
  [[ -f "$LIB" ]] || continue
  while IFS= read -r rp; do
    [[ -z "$rp" ]] && continue
    [[ "$rp" == @* ]] && continue
    install_name_tool -delete_rpath "$rp" "$LIB" 2>/dev/null || true
  done < <(otool -l "$LIB" | awk '/path / && prev~/LC_RPATH/{print $2} {prev=$0}')
  install_name_tool -add_rpath "@loader_path" "$LIB" 2>/dev/null || true
  install_name_tool -add_rpath "@executable_path" "$LIB" 2>/dev/null || true
done
# Ad-hoc sign dylibs then the bundle (order matters for deep seal).
codesign --force --sign - "$MACOS"/lib*.dylib 2>/dev/null || true
codesign --force --sign - "$FW"/lib*.dylib 2>/dev/null || true

# Resources: UI, assets, vendor
cp "$ROOT/app/MoonFall.mui" "$APP_OUT/Contents/Resources/"
cp "$ROOT/app/app.bundle" "$APP_OUT/Contents/Resources/"
cp -R "$ROOT/app/assets" "$APP_OUT/Contents/Resources/assets"
cp -R "$ROOT/vendor" "$APP_OUT/Contents/Resources/vendor"
# Drop huge caches if any
rm -rf "$APP_OUT/Contents/Resources/vendor/node_modules/.cache" 2>/dev/null || true

# Icon .icns (optional — iconutil/sips need unrestricted /tmp; don't block the app)
SRC_ICON="$ROOT/app/assets/icon.png"
ICONSET="$ROOT/dist/.MoonFall.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
make_icon() { sips -z "$1" "$1" "$SRC_ICON" --out "$ICONSET/$2" >/dev/null 2>&1 || true; }
make_icon 16   icon_16x16.png
make_icon 32   icon_16x16@2x.png
make_icon 32   icon_32x32.png
make_icon 64   icon_32x32@2x.png
make_icon 128  icon_128x128.png
make_icon 256  icon_128x128@2x.png
make_icon 256  icon_256x256.png
make_icon 512  icon_256x256@2x.png
make_icon 512  icon_512x512.png
make_icon 1024 icon_512x512@2x.png
if ! iconutil -c icns "$ICONSET" -o "$APP_OUT/Contents/Resources/AppIcon.icns" 2>/dev/null; then
  # Fallback: ship PNG; Dock/Finder still pick CFBundleIconFile when present.
  cp -f "$SRC_ICON" "$APP_OUT/Contents/Resources/AppIcon.png" 2>/dev/null || true
  echo "⚠ AppIcon.icns skipped (iconutil unavailable); using PNG"
fi
rm -rf "$ICONSET"

cat > "$APP_OUT/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>MoonFall</string>
  <key>CFBundleExecutable</key><string>moonfall</string>
  <key>CFBundleIdentifier</key><string>ai.moonfall.app</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>MoonFall</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSUIElement</key><false/>
  <key>NSAccessibilityUsageDescription</key>
  <string>MoonFall needs Accessibility in Drive mode to click and type.</string>
  <key>NSScreenCaptureUsageDescription</key>
  <string>MoonFall needs Screen Recording so the model can see your screen.</string>
</dict>
</plist>
PLIST

# Ad-hoc sign so Gatekeeper is less noisy for local runs
codesign --force --deep --sign - "$APP_OUT" 2>/dev/null || true

echo "✓ $APP_OUT"
if [[ "$OPEN_AFTER" == "1" ]]; then
  pkill -f 'MoonFall.app/Contents/MacOS/moonfall' 2>/dev/null || true
  pkill -f 'target/release/moonfall$' 2>/dev/null || true
  sleep 0.2
  open "$APP_OUT"
  echo "→ opened"
fi
