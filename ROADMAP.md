# pcsckit ROADMAP

`[ok]` is tested and the test was seen to fail; `[unread]` is built but not confirmed; `[open]` is not built. The card
tests are ignored by default and were run on 2026-12-29 against `pcsc-lite` with vsmartcard's `vpcd` reader, with
[fakecard](https://github.com/b1tninja-labs/fakecard) as the card. The `winscard` tests were run on 2026-12-29 against `WinSCard` on Windows 11,
with no card connected.

| Status | Obligation | Anchor | Test |
|---|---|---|---|
| [ok] | One `transmit` carries one command and returns the whole response | PC/SC Part 5 §3.2.5.2 | card::a_command_and_its_response_cross_inside_and_outside_a_transaction |
| [ok] | A `61xx` reaches the caller | PC/SC Part 3 §3.1.2.1.2 | card::more_data_is_reported_to_the_caller |
| [ok] | A transaction keeps a second connection waiting until it is dropped | PC/SC Part 5 §3.2.5.2 | card::a_transaction_keeps_another_connection_waiting |
| [ok] | `disconnect(LeaveCard)` keeps a verified PIN; dropping resets the card (runs only with `PCSCKIT_TEST_PIN`; passes without testing otherwise) | PC/SC Part 5 §3.2.5.2 | card::leaving_the_card_keeps_the_pin_and_dropping_resets_it |
| [ok] | A reader with no keypad answers `None` | PC/SC Part 10 §2.2 | card::a_reader_without_a_keypad_says_so |
| [unread] | Keypad PIN entry: the `PIN_VERIFY` bytes are checked only against the field table | PC/SC Part 10 §2.5.2 | pin_pad unit tests; no keypad reader used |
| [open] | Card tests against a physical reader and `WinSCard` | none | none |
| [unread] | Keypad PIN change: the `PIN_MODIFY` bytes are checked only against the field table | PC/SC Part 10 §2.5.3 | pin_pad unit tests; no keypad reader used |
| [ok] | A reader without the PIN change feature is sent nothing under it | PC/SC Part 10 §2.2 | pin_pad::a_reader_without_the_feature_is_sent_nothing, card::a_reader_without_a_keypad_says_so |
| [unread] | Keypad properties: `PIN_PROPERTIES` and the property list are parsed as the tables say; no reader has sent either. The tag numbers are `reader.h`'s, the table's tag column not reading row by row | PC/SC Part 10 §2.5.5, §2.6.14 | pin_pad unit tests; no keypad reader used |
| [unread] | A reader without the property features answers `None`: added to the card test after it was last run | PC/SC Part 10 §2.2 | card::a_reader_without_a_keypad_says_so |
| [open] | The other Part 10 features | PC/SC Part 10 §2.3 | none |
| [ok] | A status change reports the card and its ATR, and times out when nothing changes | PC/SC Part 5 §3.2.4.2 | context::a_status_change_reports_the_card_and_then_times_out |
| [ok] | `cancel` ends a wait another thread is in | PC/SC Part 5 §3.2.4.2 | context::cancel_ends_a_wait_in_another_thread |
| [ok] | `reconnect` recovers a connection whose card another one reset | PC/SC Part 5 §3.2.5.2 | context::reconnect_recovers_a_connection_another_one_reset |
| [ok] | Status and the ATR attribute agree with the Answer-to-Reset | PC/SC Part 5 §3.2.5.2 | context::status_and_attributes_agree_with_the_answer_to_reset |
| [ok] | A transaction begun by hand holds until ended | PC/SC Part 5 §3.2.5.2 | context::a_transaction_begun_by_hand_holds_until_ended |
| [ok] | A command crosses with protocol structures the caller gave, and the received protocol is written back | PC/SC Part 5 §3.2.5.2 | context::a_command_crosses_with_the_callers_protocol_structures |
| [unread] | Extra octets of a protocol structure reaching a driver or coming back: their layout is unit tested, `pcsc-lite` writes none | `pcsclite.h` | ffi unit test |
| [ok] | On `pcsc-lite` a status wait holds up other calls on its context and not on another | `pcsc-lite` 2.3.3, observed | context::a_wait_holds_up_other_calls_on_its_context_and_no_other |
| [ok] | On `pcsc-lite` a transaction waiting for another on the same context does not hold up the card that has it | `pcsc-lite` 2.3.3, observed | context::a_second_transaction_on_one_context_does_not_stop_the_first |
| [ok] | Reader groups are listed | PC/SC Part 5 §3.2.2.2 | context::a_context_is_valid_and_lists_its_groups |
| [ok] | The calls `pcsc-lite` lacks return `UNSUPPORTED_FEATURE` | `pcsclite.h` | context::the_calls_pcsc_lite_lacks_say_so |
| [ok] | `WinSCard`'s cache returns a fresh entry and says when one is missing or stale | `winscard.h` | winscard::the_cache_gives_back_what_was_written_while_it_is_fresh |
| [ok] | `WinSCard` card search and reader properties refuse unknown names | PC/SC Part 5 §3.2.4.2 | winscard::a_card_name_nobody_introduced_is_unknown, winscard::a_reader_that_is_not_there_has_no_device_or_icon |
| [unread] | Card search finding a card: it needs a reader and an introduced card type | PC/SC Part 5 §3.2.4.2 | none |
| [unread] | Listing only the readers of a group: `pcsc-lite` ignores the groups, and Windows had no reader | PC/SC Part 5 §3.2.2.2 | none |
| [unread] | A direct connection and `control`: `vpcd` has no control codes to answer | PC/SC Part 10 §2.2 | context::a_direct_connection_controls_the_reader |
| [unread] | On `WinSCard`: status, reconnect, attributes, `SCardState`, transmit count, receive structures | `winscard.h` | need a card |
| [unread] | Reader and group management: declared, never run (needs rights and changes the system) | PC/SC Part 5 §3.2.2.2 | none |
| [unread] | `set_attribute`: no reader here has a writable attribute | PC/SC Part 5 §3.2.5.2 | none |
| [ok] | Card types are listed, by Answer-to-Reset and by interface too, and their provider names read | PC/SC Part 5 §3.2.3.2 | winscard::the_card_types_are_listed_with_their_interfaces_and_providers |
| [ok] | An unknown card type has no interfaces or providers; a reader that is not there has no device instance, and a device that is not there no readers | PC/SC Part 5 §3.2.3.2, `winscard.h` | winscard::an_unknown_card_type_has_no_interfaces_or_providers, winscard::a_reader_that_is_not_there_has_no_device_instance |
| [unread] | A card type's interfaces or primary provider read back: none of the 96 types on the machine has either | PC/SC Part 5 §3.2.3.2 | none; needs an introduced card type |
| [unread] | The device instance id of a reader, and the readers of a device: no reader was present | `winscard.h` | need a reader |
| [unread] | Card type database writes (introduce, forget, set a provider name): declared, never run (changes the system) | PC/SC Part 5 §3.2.2.2 | none |
| [open] | `SCardCancelTransaction`: `winscard.h` declares it, but neither `winscard.dll` nor `WinSCard.lib` of SDK 10.0.26100.0 has it, so declaring it would break linking | PC/SC Part 5 §3.2.5.2 | none |
| [open] | Not declared, as `rdpkit` asks for none: the selection dialogs | `winscard.h` | none |
| [ok] | Names on Windows cross through the `W` functions, UTF-8 outside and UTF-16 inside; seen with a cache lookup name | `winscard.h` | winscard::a_name_outside_ascii_crosses_as_utf_16, wide and ffi unit tests |
| [unread] | A reader, group or card whose name is outside ASCII: none was present to list, watch or connect to | `winscard.h` | need one |
| [unread] | macOS: the `PCSC` framework, declarations from the headers of SDK 26.5; no card or reader has been used | the framework's `pcsclite.h` | the `macos` job, ffi unit test |
| [unread] | Control codes on macOS follow `pcsc-lite`'s `reader.h`; the framework has no such header, so keypad features there are unproven | pcsc-lite `reader.h` | none |
| [unread] | CI runs the card tests against `fakecard`: the job passed on 2026-12-29; it has not been seen to fail | none | the `card` job |
| [ok] | The `cli` feature's argument parsing and change reports | none | pcsckit binary unit tests |
| [unread] | `pcsckit readers`, `atr` and `send` against a card: passed in the card script locally; `watch` was tried by hand and has no test | none | `.github/card-tests.sh` |
