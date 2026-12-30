//! PIN entry and PIN change on a reader's keypad: the feature list, the `PIN_VERIFY` and
//! `PIN_MODIFY` structures and the reader's properties of PC/SC Part 10.

use std::string::String;
use std::vec::Vec;

use crate::Error;

/// `CM_IOCTL_GET_FEATURE_REQUEST`'s function number (PC/SC Part 10 §2.2).
pub(crate) const GET_FEATURE_REQUEST: u32 = 3400;

/// The tag of `FEATURE_VERIFY_PIN_DIRECT` (PC/SC Part 10 §2.3; `reader.h`).
pub(crate) const VERIFY_PIN_DIRECT: u8 = 0x06;

/// The tag of `FEATURE_MODIFY_PIN_DIRECT` (PC/SC Part 10 §2.3; `reader.h`).
pub(crate) const MODIFY_PIN_DIRECT: u8 = 0x07;

/// The tag of `FEATURE_IFD_PIN_PROPERTIES` (PC/SC Part 10 §2.3; `reader.h`).
pub(crate) const IFD_PIN_PROPERTIES: u8 = 0x0A;

/// The tag of `FEATURE_GET_TLV_PROPERTIES` (PC/SC Part 10 §2.3; `reader.h`).
pub(crate) const GET_TLV_PROPERTIES: u8 = 0x12;

/// Whether `status` says the driver does not know the control code, so it has no feature list:
/// `ERROR_INVALID_FUNCTION`, `ERROR_NOT_SUPPORTED` and `SCARD_E_UNSUPPORTED_FEATURE`
/// (`winerror.h`), and `pcsc-lite`'s own value for the last (`pcsclite.h`), which on Windows
/// means `SCARD_E_UNEXPECTED` and so stays an error there.
pub(crate) const fn unsupported(status: u32) -> bool {
    matches!(status, 1 | 50 | 0x8010_0022) || (!cfg!(windows) && status == 0x8010_001F)
}

/// The control code a reader gave for `tag`: the list is tag, length `4`, and the code big endian
/// (PC/SC Part 10 §2.2). `None` when the tag is absent or the list is not of that shape.
pub(crate) fn feature(mut list: &[u8], tag: u8) -> Option<u32> {
    while let [found, 4, a, b, c, d, rest @ ..] = list {
        if *found == tag {
            return Some(u32::from_be_bytes([*a, *b, *c, *d]));
        }
        list = rest;
    }
    None
}

/// Asks the reader for its feature list and, when `tag` is in it, sends `input` under that
/// feature's control code. `control` is `SCardControl` on one connection. `Ok(None)` when the
/// reader has no such feature; `input` has then not been sent.
pub(crate) fn run_feature(
    mut control: impl FnMut(u32, &[u8], &mut [u8]) -> Result<usize, u32>,
    tag: u8,
    input: &[u8],
    response: &mut [u8],
) -> Result<Option<usize>, Error> {
    let mut features = [0; 256];
    let request = pcsckit_sys::control_code(GET_FEATURE_REQUEST);
    let written = match control(request, &[], &mut features) {
        Ok(written) => written,
        Err(status) if unsupported(status) => return Ok(None),
        Err(status) => return Err(Error(status)),
    };
    let Some(code) = feature(&features[..written], tag) else {
        return Ok(None);
    };
    control(code, input, response).map(Some).map_err(Error)
}

/// How the reader is to take the PIN and place it in the command: the fields of `PIN_VERIFY`
/// (PC/SC Part 10 §2.5.2), whose values are those of CCID 1.1 §6.1.11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinEntry {
    /// Seconds to wait for the entry; `0` is the reader's default.
    pub timeout: u8,
    /// Seconds to wait after the first key; `0` is the reader's default.
    pub timeout_after_key: u8,
    /// `bmFormatString` (CCID 1.1 §6.1.11.4).
    pub format: u8,
    /// `bmPINBlockString` (CCID 1.1 §6.1.11.5).
    pub pin_block: u8,
    /// `bmPINLengthFormat` (CCID 1.1 §6.1.11.6).
    pub length_format: u8,
    /// Fewest digits accepted.
    pub min_digits: u8,
    /// Most digits accepted.
    pub max_digits: u8,
    /// `bEntryValidationCondition`: `1` maximum reached, `2` validation key, `4` timeout.
    pub validation: u8,
    /// Number of messages the reader shows.
    pub messages: u8,
    /// Language of the messages.
    pub language: u16,
    /// Index of the message.
    pub message_index: u8,
}

impl PinEntry {
    /// ASCII digits, written from the start of a data field of `field` bytes (at most 15) whose
    /// unused bytes are already the padding, with no length inserted, ended by the validation key.
    /// One message, language `0409h` (United States English).
    ///
    /// Source: CCID 1.1 §6.1.11.4 (`82h`: unit byte, position 0, left, ASCII), §6.1.11.5,
    /// §6.1.11.6.
    ///
    /// # Panics
    ///
    /// When `field` is more than 15, which the structure cannot say.
    #[must_use]
    pub const fn ascii(min_digits: u8, max_digits: u8, field: u8) -> Self {
        assert!(field <= 15, "a PIN block is at most 15 bytes");
        Self {
            timeout: 0,
            timeout_after_key: 0,
            format: 0x82,
            pin_block: field,
            length_format: 0,
            min_digits,
            max_digits,
            validation: 0x02,
            messages: 1,
            language: 0x0409,
            message_index: 0,
        }
    }

    /// The structure followed by `command`. Multi-byte fields are in the machine's byte order
    /// (PC/SC Part 10 §2.5.1), and the T=1 prologue is zero.
    pub(crate) fn encode(&self, command: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(19 + command.len());
        out.extend([
            self.timeout,
            self.timeout_after_key,
            self.format,
            self.pin_block,
            self.length_format,
        ]);
        let digits = (u16::from(self.min_digits) << 8) | u16::from(self.max_digits);
        out.extend(digits.to_ne_bytes());
        out.extend([self.validation, self.messages]);
        out.extend(self.language.to_ne_bytes());
        out.extend([self.message_index, 0, 0, 0]);
        let length = u32::try_from(command.len()).unwrap_or(u32::MAX);
        out.extend(length.to_ne_bytes());
        out.extend(command);
        out
    }
}

/// How the reader is to take a PIN change and place the PINs in the command: the fields of
/// `PIN_MODIFY` (PC/SC Part 10 §2.5.3), whose values are those of CCID 1.1 §6.1.11.7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinChange {
    /// Seconds to wait for the entry; `0` is the reader's default.
    pub timeout: u8,
    /// Seconds to wait after the first key; `0` is the reader's default.
    pub timeout_after_key: u8,
    /// `bmFormatString` (CCID 1.1 §6.1.11.4), for both PINs.
    pub format: u8,
    /// `bmPINBlockString` (CCID 1.1 §6.1.11.5).
    pub pin_block: u8,
    /// `bmPINLengthFormat` (CCID 1.1 §6.1.11.6).
    pub length_format: u8,
    /// `bInsertionOffsetOld`: where in the data field the current PIN goes, in bytes. Not used
    /// when `confirm` asks for no current PIN.
    pub old_offset: u8,
    /// `bInsertionOffsetNew`: where in the data field the new PIN goes, in bytes.
    pub new_offset: u8,
    /// Fewest digits accepted.
    pub min_digits: u8,
    /// Most digits accepted.
    pub max_digits: u8,
    /// `bConfirmPIN`, bits of: `1` the new PIN is entered twice, `2` the current PIN is entered.
    pub confirm: u8,
    /// `bEntryValidationCondition`: `1` maximum reached, `2` validation key, `4` timeout.
    pub validation: u8,
    /// `bNumberMessage`: `0` none, `FFh` the reader's own, else how many of `message_indices` it
    /// shows, which follows from `confirm`: `1` for neither bit, `2` for one, `3` for both.
    pub messages: u8,
    /// Language of the messages.
    pub language: u16,
    /// `bMsgIndex1` to `bMsgIndex3`, in the order shown. The reader's first messages are `0` the
    /// PIN prompt, `1` the new PIN prompt and `2` the confirmation prompt (CCID 1.1 §6.1.11.3).
    pub message_indices: [u8; 3],
}

impl PinChange {
    /// The current PIN, then the new one twice, as ASCII digits in a data field of two blocks of
    /// `field` bytes (at most 15) whose unused bytes are already the padding: the current PIN at
    /// the start of the first and the new PIN at the start of the second. No length is inserted,
    /// the validation key ends each entry and three messages are shown, language `0409h`.
    ///
    /// The other values are those of [`PinEntry::ascii`].
    ///
    /// # Panics
    ///
    /// When `field` is more than 15, as [`PinEntry::ascii`].
    #[must_use]
    pub const fn ascii(min_digits: u8, max_digits: u8, field: u8) -> Self {
        let entry = PinEntry::ascii(min_digits, max_digits, field);
        Self {
            timeout: entry.timeout,
            timeout_after_key: entry.timeout_after_key,
            format: entry.format,
            pin_block: entry.pin_block,
            length_format: entry.length_format,
            old_offset: 0,
            new_offset: entry.pin_block,
            min_digits,
            max_digits,
            confirm: 0x03,
            validation: entry.validation,
            messages: 3,
            language: entry.language,
            message_indices: [0, 1, 2],
        }
    }

    /// The structure followed by `command`. Multi-byte fields are in the machine's byte order
    /// (PC/SC Part 10 §2.5.1), and the T=1 prologue is zero.
    pub(crate) fn encode(&self, command: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(24 + command.len());
        out.extend([
            self.timeout,
            self.timeout_after_key,
            self.format,
            self.pin_block,
            self.length_format,
            self.old_offset,
            self.new_offset,
        ]);
        let digits = (u16::from(self.min_digits) << 8) | u16::from(self.max_digits);
        out.extend(digits.to_ne_bytes());
        out.extend([self.confirm, self.validation, self.messages]);
        out.extend(self.language.to_ne_bytes());
        out.extend(self.message_indices);
        out.extend([0, 0, 0]);
        let length = u32::try_from(command.len()).unwrap_or(u32::MAX);
        out.extend(length.to_ne_bytes());
        out.extend(command);
        out
    }
}

/// What a reader's keypad does, as `PIN_PROPERTIES` gives it (PC/SC Part 10 §2.5.5). The values
/// are the reader's, unchecked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PinProperties {
    /// `wLcdLayout`: the display's lines in the high byte and characters per line in the low
    /// byte; `0` is no display (CCID 1.1 §5.1; PC/SC Part 10 §2.6.8).
    pub lcd_layout: u16,
    /// `bEntryValidationCondition`, the conditions the reader supports, bits of: `1` maximum
    /// reached, `2` validation key, `4` timeout.
    pub validation: u8,
    /// `bTimeOut2`: `1` the reader distinguishes `bTimeOut` from `bTimeOut2`, `0` it does not.
    pub time_out_2: u8,
}

impl PinProperties {
    /// The four bytes of the structure, in the machine's byte order (PC/SC Part 10 §2.5.1).
    /// Anything after them is ignored; `None` when there are fewer.
    fn parse(reply: &[u8]) -> Option<Self> {
        let [a, b, validation, time_out_2, ..] = *reply else {
            return None;
        };
        Some(Self {
            lcd_layout: u16::from_ne_bytes([a, b]),
            validation,
            time_out_2,
        })
    }
}

/// The properties a reader lists as tag, length and value (PC/SC Part 10 §2.6.14, with the tag
/// numbers of `reader.h`). A field is `None` when the reader did not give it, or gave it with a
/// length other than the table's. The values are the reader's, unchecked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReaderProperties {
    /// Tag `01`, `wLcdLayout`: as [`PinProperties::lcd_layout`].
    pub lcd_layout: Option<u16>,
    /// Tag `02`, `bEntryValidationCondition`: as [`PinProperties::validation`].
    pub validation: Option<u8>,
    /// Tag `03`, `bTimeOut2`: as [`PinProperties::time_out_2`].
    pub time_out_2: Option<u8>,
    /// Tag `04`, `wLcdMaxCharacters`: most characters on one line of the display.
    pub lcd_max_characters: Option<u16>,
    /// Tag `05`, `wLcdMaxLines`: most lines of the display that can be used.
    pub lcd_max_lines: Option<u16>,
    /// Tag `06`, `bMinPINSize`: the shortest PIN the reader accepts.
    pub min_pin_size: Option<u8>,
    /// Tag `07`, `bMaxPINSize`: the longest PIN the reader accepts.
    pub max_pin_size: Option<u8>,
    /// Tag `08`, `sFirmwareID`: also `None` when it is not UTF-8.
    pub firmware_id: Option<String>,
    /// Tag `09`, `bPPDUSupport`, bits of: `1` pseudo-APDUs over `SCardControl`, `2` over
    /// `SCardTransmit`.
    pub ppdu_support: Option<u8>,
    /// Tag `0A`, `dwMaxAPDUDataSize`: `0` short APDUs only, else the most data bytes of a short
    /// or extended APDU, from 257 to 65536; other values are reserved or invalid.
    pub max_apdu_data_size: Option<u32>,
    /// Tag `0B`, `wIdVendor`: the USB vendor id.
    pub vendor_id: Option<u16>,
    /// Tag `0C`, `wIdProduct`: the USB product id.
    pub product_id: Option<u16>,
}

impl ReaderProperties {
    /// Tag and length are one byte each and integers are little endian (PC/SC Part 10 §2.6.14).
    /// Unknown tags are skipped, a repeated tag's last value stands, and reading stops at an entry
    /// that runs past the end.
    fn parse(mut list: &[u8]) -> Self {
        let byte = |value: &[u8]| value.try_into().ok().map(u8::from_le_bytes);
        let short = |value: &[u8]| value.try_into().ok().map(u16::from_le_bytes);
        let long = |value: &[u8]| value.try_into().ok().map(u32::from_le_bytes);
        let mut found = Self::default();
        while let [tag, length, rest @ ..] = list {
            let Some((value, rest)) = rest.split_at_checked(usize::from(*length)) else {
                break;
            };
            match tag {
                0x01 => found.lcd_layout = short(value),
                0x02 => found.validation = byte(value),
                0x03 => found.time_out_2 = byte(value),
                0x04 => found.lcd_max_characters = short(value),
                0x05 => found.lcd_max_lines = short(value),
                0x06 => found.min_pin_size = byte(value),
                0x07 => found.max_pin_size = byte(value),
                0x08 => found.firmware_id = String::from_utf8(value.to_vec()).ok(),
                0x09 => found.ppdu_support = byte(value),
                0x0A => found.max_apdu_data_size = long(value),
                0x0B => found.vendor_id = short(value),
                0x0C => found.product_id = short(value),
                _ => {}
            }
            list = rest;
        }
        found
    }
}

/// [`run_feature`] with `FEATURE_IFD_PIN_PROPERTIES`, which takes no input (PC/SC Part 10
/// §2.6.8). A reply shorter than the structure is [`Error::INVALID_VALUE`].
pub(crate) fn pin_properties(
    control: impl FnMut(u32, &[u8], &mut [u8]) -> Result<usize, u32>,
) -> Result<Option<PinProperties>, Error> {
    let mut reply = [0; 256];
    let Some(written) = run_feature(control, IFD_PIN_PROPERTIES, &[], &mut reply)? else {
        return Ok(None);
    };
    PinProperties::parse(&reply[..written])
        .map(Some)
        .ok_or(Error::INVALID_VALUE)
}

/// [`run_feature`] with `FEATURE_GET_TLV_PROPERTIES`, which takes no input (PC/SC Part 10
/// §2.6.14).
pub(crate) fn reader_properties(
    control: impl FnMut(u32, &[u8], &mut [u8]) -> Result<usize, u32>,
) -> Result<Option<ReaderProperties>, Error> {
    let mut reply = [0; 1024];
    let written = run_feature(control, GET_TLV_PROPERTIES, &[], &mut reply)?;
    Ok(written.map(|written| ReaderProperties::parse(&reply[..written])))
}

#[cfg(test)]
mod tests {
    use super::{
        MODIFY_PIN_DIRECT, PinChange, PinEntry, PinProperties, ReaderProperties, VERIFY_PIN_DIRECT,
        feature, pin_properties, reader_properties, run_feature, unsupported,
    };
    use crate::Error;

    /// A constructed feature list: tag `01`, then tag `06`.
    #[test]
    fn the_control_code_is_read_big_endian_from_the_matching_tag() {
        let list = [1, 4, 0, 0, 0, 1, 6, 4, 0x42, 0, 0x0D, 0x48];
        assert_eq!(feature(&list, VERIFY_PIN_DIRECT), Some(0x4200_0D48));
        assert_eq!(feature(&list[..6], VERIFY_PIN_DIRECT), None);
        assert_eq!(feature(&list[..11], VERIFY_PIN_DIRECT), None);
        assert_eq!(feature(&[], VERIFY_PIN_DIRECT), None);
    }

    #[test]
    fn only_an_unknown_control_code_means_no_feature() {
        assert!(unsupported(0x8010_0022));
        assert_eq!(unsupported(0x8010_001F), !cfg!(windows));
        // SCARD_W_REMOVED_CARD: a fault, not a missing keypad.
        assert!(!unsupported(0x8010_0069));
    }

    #[test]
    #[should_panic = "at most 15"]
    fn a_block_too_long_to_say_is_refused() {
        let _ = PinChange::ascii(6, 8, 16);
    }

    /// Constructed from the field table, for a little-endian machine.
    #[cfg(target_endian = "little")]
    #[test]
    fn the_structure_has_the_fields_at_their_offsets() {
        let entry = PinEntry {
            timeout: 30,
            timeout_after_key: 5,
            ..PinEntry::ascii(6, 8, 8)
        };
        let encoded = entry.encode(&[0xAA, 0xBB]);
        assert_eq!(
            encoded,
            [
                30, 5, 0x82, 8, 0, 8, 6, 2, 1, 9, 4, 0, 0, 0, 0, 2, 0, 0, 0, 0xAA, 0xBB
            ]
        );
    }

    /// Every field a different value, at the offsets of PC/SC Part 10 §2.5.3, for a little-endian
    /// machine.
    #[cfg(target_endian = "little")]
    #[test]
    fn the_change_structure_has_the_fields_at_their_offsets() {
        let change = PinChange {
            timeout: 30,
            timeout_after_key: 5,
            format: 0x89,
            pin_block: 0x47,
            length_format: 0x14,
            old_offset: 0x0B,
            new_offset: 0x13,
            min_digits: 4,
            max_digits: 12,
            confirm: 0x01,
            validation: 0x06,
            messages: 0xFF,
            language: 0x040C,
            message_indices: [0x21, 0x22, 0x23],
        };
        #[rustfmt::skip]
        let expected = [
            30,                     //  0 bTimeOut
            5,                      //  1 bTimeOut2
            0x89,                   //  2 bmFormatString
            0x47,                   //  3 bmPINBlockString
            0x14,                   //  4 bmPINLengthFormat
            0x0B,                   //  5 bInsertionOffsetOld
            0x13,                   //  6 bInsertionOffsetNew
            12, 4,                  //  7 wPINMaxExtraDigit
            0x01,                   //  9 bConfirmPIN
            0x06,                   // 10 bEntryValidationCondition
            0xFF,                   // 11 bNumberMessage
            0x0C, 0x04,             // 12 wLangId
            0x21,                   // 14 bMsgIndex1
            0x22,                   // 15 bMsgIndex2
            0x23,                   // 16 bMsgIndex3
            0, 0, 0,                // 17 bTeoPrologue
            2, 0, 0, 0,             // 20 ulDataLength
            0xAA, 0xBB,             // 24 abData
        ];
        assert_eq!(change.encode(&[0xAA, 0xBB]), expected);
    }

    /// The values of CCID 1.1 §6.1.11.7 for the current PIN and a confirmed new one, two blocks of
    /// eight bytes.
    #[cfg(target_endian = "little")]
    #[test]
    fn an_ascii_change_asks_for_the_current_pin_and_the_new_one_twice() {
        assert_eq!(
            PinChange::ascii(6, 8, 8).encode(&[]),
            [
                0, 0, 0x82, 8, 0, 0, 8, 8, 6, 3, 2, 3, 9, 4, 0, 1, 2, 0, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    /// Control calls as (control code, input).
    type Calls = std::vec::Vec<(u32, std::vec::Vec<u8>)>;

    /// The calls `run_feature` makes against a reader that answers the
    /// feature request with `list` and any other call with two bytes.
    fn calls(list: Result<&[u8], u32>, tag: u8) -> (Result<Option<usize>, Error>, Calls) {
        let request = pcsckit_sys::control_code(super::GET_FEATURE_REQUEST);
        let mut made = std::vec::Vec::new();
        let result = run_feature(
            |code, input, output| {
                made.push((code, input.to_vec()));
                if code != request {
                    return Ok(2);
                }
                list.map(|list| {
                    output[..list.len()].copy_from_slice(list);
                    list.len()
                })
            },
            tag,
            &[0xAA],
            &mut [0; 2],
        );
        (result, made)
    }

    #[test]
    fn a_reader_without_the_feature_is_sent_nothing() {
        let request = pcsckit_sys::control_code(super::GET_FEATURE_REQUEST);
        let asked = std::vec![(request, std::vec![])];
        // Verification only, no features, and a driver that does not know the request.
        let verify_only: &[u8] = &[VERIFY_PIN_DIRECT, 4, 0, 0, 0, 1];
        for list in [Ok(verify_only), Ok(&[][..]), Err(0x8010_0022)] {
            assert_eq!(calls(list, MODIFY_PIN_DIRECT), (Ok(None), asked.clone()));
        }
        // SCARD_W_REMOVED_CARD stays an error.
        assert_eq!(
            calls(Err(0x8010_0069), MODIFY_PIN_DIRECT),
            (Err(Error(0x8010_0069)), asked)
        );
    }

    /// The offsets of PC/SC Part 10 §2.5.5, for a little-endian machine.
    #[cfg(target_endian = "little")]
    #[test]
    fn the_pin_properties_are_read_from_their_offsets() {
        #[rustfmt::skip]
        let reply = [
            0x10, 0x02, // 0 wLcdLayout: two lines of sixteen
            0x07,       // 2 bEntryValidationCondition
            0x01,       // 3 bTimeOut2
        ];
        let expected = PinProperties {
            lcd_layout: 0x0210,
            validation: 0x07,
            time_out_2: 0x01,
        };
        assert_eq!(PinProperties::parse(&reply), Some(expected));
        let longer = [0x10, 0x02, 0x07, 0x01, 0xEE];
        assert_eq!(PinProperties::parse(&longer), Some(expected));
        for short in 0..reply.len() {
            assert_eq!(PinProperties::parse(&reply[..short]), None);
        }
    }

    /// Every tag of PC/SC Part 10 §2.6.14 at its length, each with a different value.
    #[test]
    fn each_tag_is_read_little_endian_into_its_field() {
        #[rustfmt::skip]
        let list = [
            0x01, 2, 0x10, 0x02,                // wLcdLayout
            0x02, 1, 0x07,                      // bEntryValidationCondition
            0x03, 1, 0x01,                      // bTimeOut2
            0x04, 2, 0x14, 0x01,                // wLcdMaxCharacters
            0x05, 2, 0x04, 0x02,                // wLcdMaxLines
            0x06, 1, 4,                         // bMinPINSize
            0x07, 1, 12,                        // bMaxPINSize
            0x08, 3, b'v', 0xC2, 0xB5,          // sFirmwareID
            0x09, 1, 0x03,                      // bPPDUSupport
            0x0A, 4, 0x04, 0x03, 0x01, 0x00,    // dwMaxAPDUDataSize
            0x0B, 2, 0xE6, 0x08,                // wIdVendor
            0x0C, 2, 0x37, 0x34,                // wIdProduct
        ];
        let expected = ReaderProperties {
            lcd_layout: Some(0x0210),
            validation: Some(0x07),
            time_out_2: Some(0x01),
            lcd_max_characters: Some(0x0114),
            lcd_max_lines: Some(0x0204),
            min_pin_size: Some(4),
            max_pin_size: Some(12),
            firmware_id: Some("v\u{B5}".into()),
            ppdu_support: Some(0x03),
            max_apdu_data_size: Some(0x0001_0304),
            vendor_id: Some(0x08E6),
            product_id: Some(0x3437),
        };
        assert_eq!(ReaderProperties::parse(&list), expected);
    }

    #[test]
    fn unknown_and_misshapen_entries_are_passed_over() {
        let none = ReaderProperties::default();
        #[rustfmt::skip]
        let list = [
            0x00, 1, 0xAA,          // reserved
            0x0D, 0,                // reserved, empty
            0xFF, 2, 0x06, 1,       // unknown, its value shaped like an entry
            0x01, 1, 0x10,          // wLcdLayout one byte short
            0x02, 2, 0x07, 0x00,    // bEntryValidationCondition one byte long
            0x0A, 2, 0x00, 0x01,    // dwMaxAPDUDataSize two bytes short
            0x08, 1, 0xFF,          // sFirmwareID not UTF-8
            0x07, 1, 8,             // bMaxPINSize, after all of those
        ];
        let expected = ReaderProperties {
            max_pin_size: Some(8),
            ..none.clone()
        };
        assert_eq!(ReaderProperties::parse(&list), expected);
        // A value cut short, a tag with no length, and nothing at all.
        let cut = [0x07, 1, 8, 0x07, 2, 9];
        assert_eq!(ReaderProperties::parse(&cut), expected);
        assert_eq!(ReaderProperties::parse(&[0x07, 1, 8, 0x0B]), expected);
        assert_eq!(ReaderProperties::parse(&[]), none);
    }

    /// A reader that lists `tag` under control code 2 and answers it with `reply`, and every
    /// control call made of it.
    fn answering<T>(
        tag: u8,
        reply: &[u8],
        ask: impl FnOnce(&mut dyn FnMut(u32, &[u8], &mut [u8]) -> Result<usize, u32>) -> T,
    ) -> (T, Calls) {
        let request = pcsckit_sys::control_code(super::GET_FEATURE_REQUEST);
        let mut made = std::vec::Vec::new();
        let result = ask(&mut |code, input, output| {
            made.push((code, input.to_vec()));
            let list = [tag, 4, 0, 0, 0, 2];
            let answer: &[u8] = if code == request { &list } else { reply };
            output[..answer.len()].copy_from_slice(answer);
            Ok(answer.len())
        });
        (result, made)
    }

    #[test]
    fn the_properties_are_asked_for_under_their_tags_with_no_input() {
        let request = pcsckit_sys::control_code(super::GET_FEATURE_REQUEST);
        let asked = std::vec![(request, std::vec![]), (2, std::vec![])];
        let (pin, made) = answering(0x0A, &[0, 0, 0x02, 0], |control| pin_properties(control));
        assert_eq!(pin.map(|p| p.map(|p| p.validation)), Ok(Some(0x02)));
        assert_eq!(made, asked);
        let (all, made) = answering(0x12, &[0x06, 1, 4], |control| reader_properties(control));
        assert_eq!(all.map(|p| p.and_then(|p| p.min_pin_size)), Ok(Some(4)));
        assert_eq!(made, asked);
    }

    #[test]
    fn a_reader_without_the_properties_says_so_and_a_short_structure_is_an_error() {
        // Only the other property feature is listed.
        let (pin, made) = answering(0x12, &[], |control| pin_properties(control));
        assert_eq!((pin, made.len()), (Ok(None), 1));
        let (all, made) = answering(0x0A, &[], |control| reader_properties(control));
        assert_eq!((all, made.len()), (Ok(None), 1));
        let (pin, _) = answering(0x0A, &[0, 0, 0x02], |control| pin_properties(control));
        assert_eq!(pin, Err(Error::INVALID_VALUE));
        let (all, _) = answering(0x12, &[], |control| reader_properties(control));
        assert_eq!(all, Ok(Some(ReaderProperties::default())));
    }

    #[test]
    fn a_change_is_sent_under_the_code_of_tag_07() {
        let list = [6, 4, 0, 0, 0, 1, 7, 4, 0, 0, 0, 2];
        let (result, made) = calls(Ok(&list), MODIFY_PIN_DIRECT);
        assert_eq!(result, Ok(Some(2)));
        assert_eq!(made.len(), 2);
        assert_eq!(made[1], (2, std::vec![0xAA]));
    }
}
