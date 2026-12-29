//! PIN entry on a reader's keypad: the feature list and the `PIN_VERIFY` structure of PC/SC
//! Part 10.

use std::vec::Vec;

/// `CM_IOCTL_GET_FEATURE_REQUEST`'s function number (PC/SC Part 10 §2.2).
pub(crate) const GET_FEATURE_REQUEST: u32 = 3400;

/// The tag of `FEATURE_VERIFY_PIN_DIRECT` (PC/SC Part 10 §2.3; `reader.h`).
pub(crate) const VERIFY_PIN_DIRECT: u8 = 0x06;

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
    #[must_use]
    pub const fn ascii(min_digits: u8, max_digits: u8, field: u8) -> Self {
        Self {
            timeout: 0,
            timeout_after_key: 0,
            format: 0x82,
            pin_block: field & 0x0F,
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

#[cfg(test)]
mod tests {
    use super::{PinEntry, VERIFY_PIN_DIRECT, feature, unsupported};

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
}
