#!/bin/sh
# MoonFall on macOS and Linux: Mikasa AOT (astra native-services) + Mocida mui-signal-host.
#   ASTRA_BIN            astra binary (default: astra on PATH)
#   MUI_SIGNAL_HOST_BIN  mui-signal-host built with --features standalone-native
#   MOCIDA_RS_DIR        alternative: mocida-rs checkout with target/native/mui-signal-host
#   TIMEOUT_SECONDS      optional child time limit
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
astra=${ASTRA_BIN:-astra}

if [ -z "${MUI_SIGNAL_HOST_BIN:-}" ] && [ -n "${MOCIDA_RS_DIR:-}" ]; then
    for profile in native release debug; do
        if [ -x "$MOCIDA_RS_DIR/target/$profile/mui-signal-host" ]; then
            MUI_SIGNAL_HOST_BIN="$MOCIDA_RS_DIR/target/$profile/mui-signal-host"
            break
        fi
    done
fi
if [ -z "${MUI_SIGNAL_HOST_BIN:-}" ]; then
    echo "run_moonfall_aot: set MUI_SIGNAL_HOST_BIN or MOCIDA_RS_DIR" >&2
    exit 2
fi
export MUI_SIGNAL_HOST_BIN

cd "$root"
if [ -n "${TIMEOUT_SECONDS:-}" ]; then
    exec "$astra" native-services --timeout-seconds "$TIMEOUT_SECONDS" native/moonfall_host.mika
fi
exec "$astra" native-services native/moonfall_host.mika
