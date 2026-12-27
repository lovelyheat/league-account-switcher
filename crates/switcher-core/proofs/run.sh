#!/usr/bin/env bash
# Proves all three decay harnesses with Kani 0.68.0. Takes no arguments.
set -uo pipefail
[ "$#" -eq 0 ] || { echo 'usage: run.sh (no arguments; it always proves all three harnesses)' >&2; exit 2; }
cd "$(dirname "$0")"
command -v kani >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
version=$(kani --version 2>/dev/null | head -1)
[ "$version" = 'Kani Rust Verifier 0.68.0 (standalone)' ] || echo "warning: expected Kani 0.68.0, found: ${version:-none}" >&2
log=$(mktemp)
trap 'rm -f "$log"' EXIT

RUSTFLAGS="--edition 2024" kani decay.rs >"$log" 2>&1
status=$?

grep -E '^(Checking harness|VERIFICATION|Complete -)|^ \*\* ' "$log"
if grep -q 'Status: FAILURE' "$log"; then
    echo '--- failed checks ---'
    grep -B1 -A2 'Status: FAILURE' "$log"
fi
[ "$status" -eq 0 ] || grep -q '^VERIFICATION' "$log" || tail -40 "$log"

# A pass needs each harness proved and every cover hit, so a vacuous or skipped proof fails.
for h in manual_decay_days decay_badge preserve_decay; do
    grep -qx "Checking harness $h..." "$log" || { echo "missing harness: $h" >&2; status=1; }
done
[ "$(grep -cx 'VERIFICATION:- SUCCESSFUL' "$log")" -eq 3 ] || status=1
grep -qx 'Complete - 3 successfully verified harnesses, 0 failures, 3 total.' "$log" || status=1
covers=$(grep -E '^ \*\* [0-9]+ of [0-9]+ cover properties satisfied' "$log")
if [ "$(echo "$covers" | awk '$2 == $4 && $2 > 0' | wc -l)" -ne 3 ]; then
    echo 'vacuity: some cover properties were not satisfied' >&2
    grep -B1 -A2 -E 'Status: (UNSATISFIABLE|UNREACHABLE)' "$log" >&2
    status=1
fi

if [ "$status" -eq 0 ]; then echo 'verify-decay: PASS'; else echo 'verify-decay: FAIL' >&2; fi
exit "$status"
