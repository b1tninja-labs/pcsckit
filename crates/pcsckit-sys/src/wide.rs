//! Names between the UTF-8 the crate takes and gives and the UTF-16 of `WinSCard`'s `W` functions.
//! Nothing here is `unsafe`.

use std::ffi::CStr;

use crate::ffi::{INSUFFICIENT_BUFFER, INVALID_PARAMETER};

/// `name` as NUL-terminated UTF-16, or `SCARD_E_INVALID_PARAMETER` when it is not UTF-8.
pub(crate) fn name(name: &CStr) -> Result<Vec<u16>, u32> {
    let name = name.to_str().map_err(|_| INVALID_PARAMETER)?;
    Ok(name.encode_utf16().chain([0]).collect())
}

/// A multi-string, NULs and all, as UTF-16, or `SCARD_E_INVALID_PARAMETER` when it is not UTF-8.
pub(crate) fn list(list: &[u8]) -> Result<Vec<u16>, u32> {
    let list = std::str::from_utf8(list).map_err(|_| INVALID_PARAMETER)?;
    Ok(list.encode_utf16().collect())
}

/// The most octets of UTF-8 `units` of UTF-16 can become: three each, as a pair of surrogates
/// becomes four.
pub(crate) fn utf8_room(units: usize) -> usize {
    units.saturating_mul(3)
}

/// The most units of UTF-16 whose UTF-8 is sure to fit in `octets`.
pub(crate) fn units_for(octets: usize) -> usize {
    octets / 3
}

/// Writes `units` into `out` as UTF-8 and returns the length, or `SCARD_E_INSUFFICIENT_BUFFER`.
/// An unpaired surrogate becomes U+FFFD.
pub(crate) fn utf8_into(units: &[u16], out: &mut [u8]) -> Result<usize, u32> {
    let text = String::from_utf16_lossy(units);
    out.get_mut(..text.len())
        .ok_or(INSUFFICIENT_BUFFER)?
        .copy_from_slice(text.as_bytes());
    Ok(text.len())
}

#[cfg(test)]
mod tests {
    use super::{list, name, units_for, utf8_into, utf8_room};
    use crate::ffi::{INSUFFICIENT_BUFFER, INVALID_PARAMETER};

    /// One, two, three and four octets of UTF-8; the last is a surrogate pair in UTF-16.
    const TEXT: &std::ffi::CStr = c"a\u{e9}\u{65e5}\u{1f0a1}";
    const UNITS: [u16; 5] = [0x61, 0xE9, 0x65E5, 0xD83C, 0xDCA1];

    #[test]
    fn a_name_crosses_both_ways() {
        assert_eq!(name(TEXT).unwrap(), [&UNITS[..], &[0]].concat());
        let mut out = [0; 32];
        let length = utf8_into(&UNITS, &mut out).unwrap();
        assert_eq!(&out[..length], TEXT.to_bytes());
    }

    #[test]
    fn a_list_keeps_its_nuls() {
        assert_eq!(list(b"\xC3\xA9\0b\0\0").unwrap(), [0xE9, 0, 0x62, 0, 0]);
        let mut out = [0xFF; 8];
        assert_eq!(utf8_into(&[0xE9, 0, 0x62, 0, 0], &mut out), Ok(6));
        assert_eq!(&out[..6], b"\xC3\xA9\0b\0\0");
    }

    #[test]
    fn what_is_not_utf_8_is_refused() {
        assert_eq!(name(c"\xE9"), Err(INVALID_PARAMETER));
        assert_eq!(list(b"\xE9\0\0"), Err(INVALID_PARAMETER));
    }

    #[test]
    fn a_short_buffer_and_a_lone_surrogate() {
        assert_eq!(utf8_into(&[0xE9], &mut [0; 1]), Err(INSUFFICIENT_BUFFER));
        let mut out = [0; 3];
        assert_eq!(utf8_into(&[0xD800], &mut out), Ok(3));
        assert_eq!(out, "\u{fffd}".as_bytes());
        assert_eq!((utf8_room(1), units_for(5)), (3, 1));
    }
}
