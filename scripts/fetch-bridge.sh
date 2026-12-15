#!/usr/bin/env bash
# Download cursor-sdk-bridge standalone for this OS into vendor/sdk-bridge/
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/vendor/sdk-bridge"
mkdir -p "$OUT"

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
case "$OS" in
  darwin) PLATFORM=darwin ;;
  linux) PLATFORM=linux ;;
  msys*|cygwin*|mingw*) PLATFORM=win32 ;;
  *) echo "unsupported OS: $OS"; exit 1 ;;
esac
case "$ARCH" in
  arm64|aarch64) A=arm64 ;;
  x86_64|amd64) A=x64 ;;
  *) echo "unsupported arch: $ARCH"; exit 1 ;;
esac
if [[ "$PLATFORM" == "win32" ]]; then A=x64; fi

TAG="${CURSOR_SDK_BRIDGE_TAG:-latest}"
BASE="https://github.com/cursor/sdk-bridge/releases"
if [[ "$TAG" == "latest" ]]; then
  URL="$BASE/latest/download/cursor-sdk-bridge-standalone-${PLATFORM}-${A}.tar.gz"
else
  URL="$BASE/download/${TAG}/cursor-sdk-bridge-standalone-${PLATFORM}-${A}.tar.gz"
fi

echo "fetch $URL"
TMP="$(mktemp -d)"
curl -fsSL "$URL" -o "$TMP/bridge.tgz"
tar -xzf "$TMP/bridge.tgz" -C "$OUT"
rm -rf "$TMP"
echo "installed under $OUT"
ls -la "$OUT" || true
