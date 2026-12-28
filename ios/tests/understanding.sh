#!/bin/bash
# What Luna makes of a list of sentences and dates, on Windows or Linux x86-64.
#   ios/tests/understanding.sh [mikasa] [--update]
set -euo pipefail
cd "$(dirname "$0")"
mikasa="${1:-mikasa}"
for name in when commands blocks tools; do
  if [[ "${2:-}" == --update ]]; then
    "$mikasa" run "${name}_test.mika" | tr -d '\r' > "$name.expected"
  else
    diff -u "$name.expected" <("$mikasa" run "${name}_test.mika" | tr -d '\r')
  fi
done
echo "every sentence was understood as expected"
