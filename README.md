# pcsckit

The system PC/SC service (`WinSCard` on Windows, `pcsc-lite` on Linux) from Rust, with no third-party code: list
readers, connect, send command APDUs, hold transactions, read the Answer-to-Reset and have a reader with a keypad take
a PIN. The system calls are declared in `pcsckit-sys`, the only crate with `unsafe`. macOS is not supported: its header
has not been read.

It carries bytes and does not interpret them. [cardkit](https://github.com/b1tninja-labs/cardkit)'s `apdu-exchange`
implements its `Transmit` trait over this crate behind its `pcsc` feature, which adds chaining and GET RESPONSE.

Building on Debian needs `libpcsclite-dev`. Not published to crates.io. Minimum Rust: 1.85.

## Test

    cargo test

The card tests are ignored by default and need a PC/SC service, a reader and a card:

    PCSCKIT_READER="Virtual PCD 00 00" cargo test -p pcsckit --test card -- --ignored --test-threads=1

`PCSCKIT_TEST_PIN` adds the test that verifies a PIN; set it only for a test card.
