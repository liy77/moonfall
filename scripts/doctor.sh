#!/usr/bin/env bash
# MoonFall doctor — what is missing, in plain words.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ok=0
warn=0

check() {
  if eval "$2" >/dev/null 2>&1; then
    echo "OK  $1"
    ok=$((ok+1))
  else
    echo "!!  $1 — $3"
    warn=$((warn+1))
  fi
}

echo "MoonFall doctor"
echo "root: $ROOT"
check "mikasa on PATH" "command -v mikasa" "install Mikasa (~/.mikasa/bin)"
check "node on PATH" "command -v node" "install Node.js 20+"
check "npm on PATH" "command -v npm" "install npm"
check "vendor/login.mjs" "test -f \"$ROOT/vendor/login.mjs\"" "restore vendor/"
check "Cursor auth file" "test -f \"$HOME/.cursor/sdk/auth.json\"" "open MoonFall → Entrar com Cursor"
check "brain main" "test -f \"$ROOT/brain/main.mika\"" "restore brain/"
check "UI MoonFall.mui" "test -f \"$ROOT/app/MoonFall.mui\"" "restore app/"

if [[ "$(uname -s)" == "Darwin" ]]; then
  check "python3 (mac act/capture)" "command -v python3" "xcode CLT / python3"
  check "screencapture" "command -v screencapture" "macOS tool missing?"
elif [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
  check "powershell" "command -v powershell" "Windows PowerShell required for act"
fi

echo
echo "$ok ok, $warn need attention"
test "$warn" -eq 0
