use core::fmt;

/// A status code from the PC/SC service.
///
/// The named values are those of `pcsclite.h` and the Windows SDK's `winerror.h`; any other code is
/// carried unchanged.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Error(pub u32);

macro_rules! codes {
    ($($(#[$doc:meta])* $name:ident = $value:expr;)*) => {
        impl Error {
            $($(#[$doc])* pub const $name: Self = Self($value);)*

            /// The constant's name, or `None` for a code this type does not name.
            #[must_use]
            pub const fn name(self) -> Option<&'static str> {
                $(if self.0 == Self::$name.0 {
                    return Some(stringify!($name));
                })*
                None
            }
        }
    };
}

codes! {
    /// An internal check of the service failed.
    INTERNAL_ERROR = 0x8010_0001;
    /// The wait was ended by `SCardCancel`.
    CANCELLED = 0x8010_0002;
    /// The handle is not one the service issued.
    INVALID_HANDLE = 0x8010_0003;
    /// A parameter could not be read.
    INVALID_PARAMETER = 0x8010_0004;
    /// Not enough memory.
    NO_MEMORY = 0x8010_0006;
    /// The buffer for returned data is too small.
    INSUFFICIENT_BUFFER = 0x8010_0008;
    /// The reader name is not recognised.
    UNKNOWN_READER = 0x8010_0009;
    /// The time given ran out.
    TIMEOUT = 0x8010_000A;
    /// Another connection holds the card.
    SHARING_VIOLATION = 0x8010_000B;
    /// No card is in the reader.
    NO_SMARTCARD = 0x8010_000C;
    /// The card name is not recognised.
    UNKNOWN_CARD = 0x8010_000D;
    /// The protocols asked for do not fit the one in use.
    PROTO_MISMATCH = 0x8010_000F;
    /// The reader or card is not ready.
    NOT_READY = 0x8010_0010;
    /// A value could not be read.
    INVALID_VALUE = 0x8010_0011;
    /// There is no transaction to end.
    NOT_TRANSACTED = 0x8010_0016;
    /// The reader is not available.
    READER_UNAVAILABLE = 0x8010_0017;
    /// The smart-card service is not running.
    NO_SERVICE = 0x8010_001D;
    /// The smart-card service stopped.
    SERVICE_STOPPED = 0x8010_001E;
    /// No reader is available.
    NO_READERS_AVAILABLE = 0x8010_002E;
    /// The card does not answer a reset.
    UNRESPONSIVE_CARD = 0x8010_0066;
    /// The card has no power.
    UNPOWERED_CARD = 0x8010_0067;
    /// The card was reset, so state shared with it is gone.
    RESET_CARD = 0x8010_0068;
    /// The card was removed.
    REMOVED_CARD = 0x8010_0069;
    /// The cache has no such entry.
    CACHE_ITEM_NOT_FOUND = 0x8010_0070;
    /// The cache entry is older than asked for.
    CACHE_ITEM_STALE = 0x8010_0071;
    /// The system or the reader does not offer the call. `pcsc-lite` writes it as the number
    /// `WinSCard` calls `SCARD_E_UNEXPECTED`.
    UNSUPPORTED_FEATURE = if cfg!(windows) { 0x8010_0022 } else { 0x8010_001F };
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
        assert_eq!(Error(0x8010_0031).to_string(), "PC/SC error 0x80100031");
    }
}
