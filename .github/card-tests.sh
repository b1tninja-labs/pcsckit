#!/usr/bin/env bash
# The card tests against pcscd, vsmartcard's vpcd reader and the stand-in card of crates/pcsckit/examples/vpcd_card.rs.
# Needs pcscd, vsmartcard-vpcd, libpcsclite-dev and no other pcscd running. It runs pcscd itself, so it needs root.
set -euo pipefail
cd "$(dirname "$0")/.."

tests=(cargo test -p pcsckit --test card --test context)
"${tests[@]}" --no-run
cargo build -p pcsckit --example vpcd_card

logs=$(mktemp -d)
pcscd --foreground --disable-polkit >"$logs/pcscd.log" 2>&1 &
pcscd=$!
"${CARGO_TARGET_DIR:-target}/debug/examples/vpcd_card" >"$logs/card.log" 2>&1 &
card=$!
trap 'kill "$card" "$pcscd" 2>/dev/null || true' EXIT

# The test values of the stand-in card.
export PCSCKIT_READER="Virtual PCD 00 00" PCSCKIT_TEST_PIN=123456

# Wait for the service to see the card. If it never does, the run below says why.
for _ in $(seq 50); do
    "${tests[@]}" -q -- --ignored --exact status_and_attributes_agree_with_the_answer_to_reset >/dev/null 2>&1 && break
    sleep 0.2
done

if ! "${tests[@]}" --no-fail-fast -- --include-ignored --test-threads=1; then
    cat "$logs/pcscd.log" "$logs/card.log"
    exit 1
fi
