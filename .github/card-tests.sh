#!/usr/bin/env bash
# The card tests against pcscd, vsmartcard's vpcd reader and fakecard (https://github.com/b1tninja-labs/fakecard).
# Needs pcscd, vsmartcard-vpcd, libpcsclite-dev, yubico-piv-tool and no other pcscd running. It runs pcscd itself, so
# it needs root. FAKECARD_BIN names a fakecard to run; without it the checkout in FAKECARD (../fakecard) is built,
# which needs a cardkit checkout beside it.
set -euo pipefail
cd "$(dirname "$0")/.."

tests=(cargo test -p pcsckit --test card --test context)
"${tests[@]}" --no-run

if [ -z "${FAKECARD_BIN:-}" ]; then
    source=${FAKECARD:-../fakecard}
    # Some versions of fakecard put what Yubico's tools need behind a feature.
    features=()
    if grep -q '^yubico =' "$source/Cargo.toml"; then features=(--features yubico); fi
    (cd "$source" && cargo build --release --locked "${features[@]}")
    FAKECARD_BIN=$(cd "$source" && pwd)/target/release/fakecard
fi

work=$(mktemp -d)
pcscd --foreground --disable-polkit >"$work/pcscd.log" 2>&1 &
pcscd=$!
"$FAKECARD_BIN" >"$work/card.log" 2>&1 &
card=$!
trap 'kill "$card" "$pcscd" 2>/dev/null || true' EXIT
fail() {
    cat "$work/pcscd.log" "$work/card.log"
    exit 1
}

# The public test values of the card.
export PCSCKIT_READER="Virtual PCD 00 00" PCSCKIT_TEST_PIN=123456
key=010203040506070801020304050607080102030405060708

# A certificate over 256 octets in slot 9A, for the test of a response in parts. The first step waits for the card.
piv() { yubico-piv-tool -r Virtual "$@" >"$work/piv.log" 2>&1; }
for attempt in $(seq 50); do
    piv -k"$key" -a generate -s 9a -A RSA2048 -o "$work/public.pem" && break
    [ "$attempt" -lt 50 ] || { cat "$work/piv.log"; fail; }
    sleep 0.2
done
piv -a verify-pin -P "$PCSCKIT_TEST_PIN" -a selfsign -s 9a -S /CN=pcsckit-test/ -i "$work/public.pem" -o "$work/cert.pem" \
    || { cat "$work/piv.log"; fail; }
piv -k"$key" -a import-certificate -s 9a -i "$work/cert.pem" || { cat "$work/piv.log"; fail; }

"${tests[@]}" --no-fail-fast -- --include-ignored --test-threads=1 || fail

# The command-line program against the same card: listing, the Answer-to-Reset and SELECT of the PIV application.
cli() { cargo run -q -p pcsckit --features cli -- "$@"; }
cli readers | grep -qF "$PCSCKIT_READER"$'\tcard' || fail
cli atr "$PCSCKIT_READER" | grep -q '^3B' || fail
cli send "$PCSCKIT_READER" '00A404000BA000000308000010000100' | grep -q '90 00$' || fail

# A response that cannot be written must not reset the card: the PIN verified before is still verified after.
cli send "$PCSCKIT_READER" '00A404000BA000000308000010000100' '0020008008313233343536FFFF' | tail -n 1 | grep -qx '90 00' || fail
if cli send "$PCSCKIT_READER" '00200080' >/dev/full; then fail; fi
cli send "$PCSCKIT_READER" '00200080' | grep -qx '90 00' || fail
echo "the command-line program: ok"
