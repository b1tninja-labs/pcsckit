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

# The two tests below have the program in the background, so they run what `cargo run` built.
pcsckit=${CARGO_TARGET_DIR:-target}/debug/pcsckit
running=()
trap 'kill "${running[@]}" "$card" "$pcscd" 2>/dev/null || true' EXIT
select_piv='00A404000BA000000308000010000100'

# `send` is one transaction: a second program's command waits for the last of the first's. The first reads the
# certificate 600 times, over 400 KiB of output and more than a pipe holds (16 pages: 64 KiB with 4 KiB pages), so once
# it has printed a line it has its transaction and cannot finish until the pipe is read. No timing makes a correct `send`
# fail here: the five seconds are only for the second program to show that it can get in, which takes it milliseconds.
reads=()
for _ in $(seq 600); do reads+=('00CB3FFF055C035FC10500'); done
mkfifo "$work/pipe"
"$pcsckit" send "$PCSCKIT_READER" "$select_piv" "${reads[@]}" >"$work/pipe" &
first=$!
running+=("$first")
exec 3<"$work/pipe"
read -r -t 60 line <&3 || fail
"$pcsckit" send "$PCSCKIT_READER" "$select_piv" >"$work/second" &
second=$!
running+=("$second")
for _ in $(seq 50); do
    kill -0 "$second" 2>/dev/null || break
    sleep 0.1
done
if ! kill -0 "$second" 2>/dev/null; then
    echo "send: another program got a command in between, or could not wait to"
    fail
fi
# With the pipe read, the first program finishes and then the second has its turn.
rest=$(timeout 120 cat <&3 | wc -l)
exec 3<&-
wait "$first" || fail
[ "$rest" -eq "${#reads[@]}" ] || fail
timeout 60 tail --pid="$second" -f /dev/null || fail
wait "$second" || fail
grep -q '90 00$' "$work/second" || fail

# `watch` reports each reader once, and again when its card leaves or comes back. It never ends by itself.
timeout 120 "$pcsckit" watch >"$work/watch" &
watch=$!
running+=("$watch")
# What `watch` has said of the card's reader so far.
watched() { awk -F '\t' -v reader="$PCSCKIT_READER" '$1 == reader { printf "%s ", $2 }' "$work/watch"; }
await() {
    for _ in $(seq 300); do
        [ "$(watched)" != "$1" ] || return 0
        sleep 0.1
    done
    echo "watch: waited for '$1', have:"
    cat "$work/watch"
    fail
}
await 'card '
# It looks each second: what has not changed is not said again.
sleep 3
[ "$(watched)" = 'card ' ] || { echo "watch: said again what had not changed:"; cat "$work/watch"; fail; }
kill "$card"
wait "$card" || true
await 'card empty '
"$FAKECARD_BIN" >>"$work/card.log" 2>&1 &
card=$!
await 'card empty card '
# The service stopping takes its readers away, and `watch` finds them again when the service is back.
kill "$pcscd"
wait "$pcscd" || true
await 'card empty card gone '
kill "$card" 2>/dev/null || true
pcscd --foreground --disable-polkit >>"$work/pcscd.log" 2>&1 &
pcscd=$!
"$FAKECARD_BIN" >>"$work/card.log" 2>&1 &
card=$!
for _ in $(seq 300); do
    case $(watched) in *'gone '*'card ') break ;; esac
    sleep 0.1
done
case $(watched) in
    *'gone '*'card ') ;;
    *) echo "watch: the service came back and it did not see the card:"; cat "$work/watch"; fail ;;
esac
kill -0 "$watch" || fail
kill "$watch"
echo "the command-line program: ok"
