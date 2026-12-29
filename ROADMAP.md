# pcsckit ROADMAP

`[ok]` is tested and the test was seen to fail; `[unread]` is built but not confirmed; `[open]` is not built. The card
tests are ignored by default and were run on 2026-12-29 against `pcsc-lite` with vsmartcard's `vpcd` reader and
cardkit's `piv-applet` as the card.

| Status | Obligation | Anchor | Test |
|---|---|---|---|
| [ok] | One `transmit` carries one command and returns the whole response | PC/SC Part 5 §3.2.5.2 | card::a_command_and_its_response_cross_inside_and_outside_a_transaction |
| [ok] | A `61xx` reaches the caller | PC/SC Part 3 §3.1.2.1.2 | card::more_data_is_reported_to_the_caller |
| [ok] | A transaction keeps a second connection waiting until it is dropped | PC/SC Part 5 §3.2.5.2 | card::a_transaction_keeps_another_connection_waiting |
| [ok] | `disconnect(LeaveCard)` keeps a verified PIN; dropping resets the card | PC/SC Part 5 §3.2.5.2 | card::leaving_the_card_keeps_the_pin_and_dropping_resets_it |
| [ok] | A reader with no keypad answers `None` | PC/SC Part 10 §2.2 | card::a_reader_without_a_keypad_says_so |
| [unread] | Keypad PIN entry: the `PIN_VERIFY` bytes are checked only against the field table | PC/SC Part 10 §2.5.2 | pin_pad unit tests; no keypad reader used |
| [open] | Card tests against a physical reader and `WinSCard` | none | none |
| [open] | PIN change on the keypad and the other Part 10 features | PC/SC Part 10 §2.3 | none |
| [open] | The raw calls `rdpkit` smart card redirection needs: status change, reconnect, attributes | PC/SC Part 5 §3.2 | none |
| [open] | macOS: its header has not been read | none | none |
| [open] | CI runs the card tests; it only builds them | none | none |
