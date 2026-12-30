# pcsckit

The system PC/SC service (`WinSCard` on Windows, `pcsc-lite` on Linux, the `PCSC` framework on macOS) from Rust, with no third-party code: list
readers, wait for cards, connect, send command APDUs, hold transactions, read status and attributes, and have a reader
with a keypad take or change a PIN. On Windows it also reads and writes the card type database. `Card` is enough to talk
to a card; `Context` has the calls about readers, including what a program relaying another's PC/SC calls needs. The
system calls are declared in `pcsckit-sys`, the only crate with `unsafe`. On macOS the framework has `pcsc-lite`'s calls with different types, and control codes follow `pcsc-lite`; CI builds and links there, and no card or reader has been used.

`pcsc-lite` and the macOS framework lack reader and group management, the card type database, card search, the smart card cache, `SCardState`,
and the reader property and device instance calls; there they return `Error::UNSUPPORTED_FEATURE`. Control codes, the
raw protocol bit, card states and that error code have different numbers there than on Windows. Reader, group, card and
cache entry names are `CStr`: on Windows they are UTF-8, converted for the `W` functions, and elsewhere they are the
service's own bytes. What `attribute` returns is the driver's bytes on both, so `SCARD_ATTR_DEVICE_FRIENDLY_NAME_W` is
UTF-16.

It carries bytes and does not interpret them. [cardkit](https://github.com/b1tninja-labs/cardkit)'s `apdu-exchange`
implements its `Transmit` trait over this crate behind its `pcsc` feature, which adds chaining and GET RESPONSE.

Building on Debian needs `libpcsclite-dev`; macOS needs only the SDK. Not published to crates.io. Minimum Rust: 1.85.

## Command line

The `cli` feature builds a `pcsckit` program, with no third-party code either:

    cargo run -p pcsckit --features cli -- readers

It has `readers`, `atr <reader>`, `send <reader> <hex>...` and `watch`. `send` sends exactly the octets given, in one
transaction, and leaves the card unreset when it disconnects.

## Test

    cargo test

The card tests are ignored by default and need a PC/SC service, a reader and a card. CI runs them on Linux with
`.github/card-tests.sh`: `pcscd`, vsmartcard's `vpcd` reader and, as the card,
[fakecard](https://github.com/b1tninja-labs/fakecard). The script needs root and no `pcscd` already running (Debian:
`pcscd`, `vsmartcard-vpcd`, `libpcsclite-dev`, `yubico-piv-tool`), and checkouts of `fakecard` and `cardkit` beside
this one. With a card of your own:

    PCSCKIT_READER="Virtual PCD 00 00" cargo test -p pcsckit --test card -- --ignored --test-threads=1

`PCSCKIT_TEST_PIN` adds the test that verifies a PIN; set it only for a test card. The `context` tests take the same
variable and are written for `pcsc-lite` with `vpcd`. On Windows, `cargo test -p pcsckit --test winscard -- --ignored`
needs no card.
