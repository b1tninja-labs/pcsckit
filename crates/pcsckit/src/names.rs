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

/// The string up to the first NUL, empty when there is none.
pub(crate) fn first(bytes: &[u8]) -> CString {
    CStr::from_bytes_until_nul(bytes)
        .map(CStr::to_owned)
        .unwrap_or_default()
}

/// The multi-string of `names`: each with its NUL, then an empty one. An empty name would end
/// the list early, so it is left out.
pub(crate) fn join(names: &[&CStr]) -> Vec<u8> {
    let mut list = Vec::new();
    for name in names.iter().filter(|name| !name.is_empty()) {
        list.extend_from_slice(name.to_bytes_with_nul());
    }
    if list.is_empty() {
        list.push(0);
    }
    list.push(0);
    list
}

#[cfg(test)]
mod tests {
    use super::{first, join, split};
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

    #[test]
    fn a_string_ends_at_its_nul() {
        assert_eq!(first(b"one\0two\0"), c"one".to_owned());
        assert_eq!(first(b"cut"), c"".to_owned());
    }

    #[test]
    fn a_joined_list_ends_in_two_nuls() {
        assert_eq!(join(&[c"one", c"", c"two"]), b"one\0two\0\0");
        assert_eq!(join(&[]), b"\0\0");
    }
}
