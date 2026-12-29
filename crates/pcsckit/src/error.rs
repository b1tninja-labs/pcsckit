use core::fmt;

/// A status code from the PC/SC service.
///
/// The named values are those of `pcsclite.h` and the Windows SDK's `winerror.h`; any other code is
/// carried unchanged.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Error(pub u32);

macro_rules! codes {
    ($($(#[$doc:meta])* $name:ident = $value:literal;)*) => {
        impl Error {
            $($(#[$doc])* pub const $name: Self = Self($value);)*

            /// The constant's name, or `None` for a code this type does not name.
            #[must_use]
            pub const fn name(self) -> Option<&'static str> {
                match self.0 {
                    $($value => Some(stringify!($name)),)*
                    _ => None,
                }
            }
        }
    };
}

codes! {
    /// The buffer for returned data is too small.
    INSUFFICIENT_BUFFER = 0x8010_0008;
    /// The reader name is not recognised.
    UNKNOWN_READER = 0x8010_0009;
    /// Another connection holds the card.
    SHARING_VIOLATION = 0x8010_000B;
    /// No card is in the reader.
    NO_SMARTCARD = 0x8010_000C;
    /// The smart-card service is not running.
    NO_SERVICE = 0x8010_001D;
    /// No reader is available.
    NO_READERS_AVAILABLE = 0x8010_002E;
    /// The card was reset, so state shared with it is gone.
    RESET_CARD = 0x8010_0068;
    /// The card was removed.
    REMOVED_CARD = 0x8010_0069;
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => write!(f, "Error::{name}"),
            None => write!(f, "Error({:#010X})", self.0),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.0;
        match self.name() {
            Some(name) => write!(f, "PC/SC error {name} ({code:#010X})"),
            None => write!(f, "PC/SC error {code:#010X}"),
        }
    }
}

impl core::error::Error for Error {}

#[cfg(test)]
mod tests {
    use crate::Error;
    use std::string::ToString;

    #[test]
    fn a_named_code_and_an_unnamed_one_are_both_shown_in_hex() {
        assert_eq!(
            Error(0x8010_0009).to_string(),
            "PC/SC error UNKNOWN_READER (0x80100009)"
        );
        assert_eq!(Error(0x8010_0001).to_string(), "PC/SC error 0x80100001");
    }
}
