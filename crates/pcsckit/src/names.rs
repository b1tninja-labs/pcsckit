use std::borrow::ToOwned;
use std::ffi::{CStr, CString};
use std::vec::Vec;

/// Splits the reader list: NUL-terminated names, ended by an empty one (PC/SC "multi-string", as
/// `winscard.h` annotates it: `NullNull_terminated`). A name with no terminator is dropped.
pub(crate) fn split(mut list: &[u8]) -> Vec<CString> {
    let mut names = Vec::new();
    while let Ok(name) = CStr::from_bytes_until_nul(list) {
        if name.is_empty() {
            break;
        }
        list = &list[name.to_bytes_with_nul().len()..];
        names.push(name.to_owned());
    }
    names
}

#[cfg(test)]
mod tests {
    use super::split;
    use std::borrow::ToOwned;

    /// Constructed lists.
    #[test]
    fn names_end_at_the_empty_one_and_an_unterminated_tail_is_dropped() {
        let names = split(b"one\0two words\0\0ignored\0");
        assert_eq!(names, [c"one".to_owned(), c"two words".to_owned()]);
        assert_eq!(split(b"\0").len(), 0);
        assert_eq!(split(b"").len(), 0);
        assert_eq!(split(b"one\0cut"), [c"one".to_owned()]);
    }
}
