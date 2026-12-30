# Sources

| What | Source |
|---|---|
| Contexts | PC/SC Workgroup Specification Part 5 §3.2.1.2 |
| Reader and group management | Part 5 §3.2.2.2 |
| Card search, status change, cancel | Part 5 §3.2.4.2 |
| Connect, reconnect, disconnect, transactions, transmit, control | Part 5 §3.2.5.2 |
| What a reader subsystem does with an APDU | Part 3 §3.1.2 |
| Keypad PIN entry: feature list, `PIN_VERIFY`, `FEATURE_VERIFY_PIN_DIRECT` | Part 10 §2.2, §2.5.2, §2.6.4 |
| Keypad PIN change: `PIN_MODIFY`, `FEATURE_MODIFY_PIN_DIRECT`, result codes | Part 10 §2.3, §2.5.3, §2.6.3, §2.6.4 |
| Keypad properties: `PIN_PROPERTIES`, `FEATURE_IFD_PIN_PROPERTIES`, `FEATURE_GET_TLV_PROPERTIES` | Part 10 §2.3, §2.5.1, §2.5.5, §2.6.8, §2.6.14; tag numbers of the property list from `reader.h` |
| PIN format bytes | USB CCID 1.1 §6.1.11 |
| `wLcdLayout` | USB CCID 1.1 §5.1 |
| Declarations and numeric values | `winscard.h`, `winsmcrd.h`, `winerror.h` of Windows SDK 10.0.26100.0; `winscard.h`, `pcsclite.h`, `wintypes.h`, `reader.h`, `ifdhandler.h` of pcsc-lite 2.3.3; `winscard.h`, `pcsclite.h`, `wintypes.h` of the `PCSC` framework, macOS SDK 26.5 |

The specifications were read through the `primarysource` `pcsc` collection on 2026-12-29.
