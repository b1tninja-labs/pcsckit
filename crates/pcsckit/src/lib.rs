//! The system PC/SC service: `WinSCard` on Windows, `pcsc-lite` on Linux, the `PCSC` framework on
//! macOS.
//!
//! List readers, wait for cards, connect to one, send it command APDUs, hold a transaction and
//! have a reader with a keypad take or change a PIN and say what it supports. [`Card`] is enough to talk to a card; [`Context`] has
//! the calls about readers, and what a program relaying another's PC/SC calls needs. It carries
//! bytes and does not interpret them. The system calls are in the `pcsckit-sys` crate; nothing
//! here is `unsafe`.
//!
//! Numbers that go to the system or come from it (control codes, protocols, states, status codes)
//! are the system's own, and `pcsc-lite`'s are not always `WinSCard`'s. See [`ProtocolMask`],
//! [`Status::state`], [`control_code`] and [`Error::UNSUPPORTED_FEATURE`].
//!
//! Names are `CStr`. On Windows they are UTF-8, and a name that is not is
//! [`Error::INVALID_PARAMETER`].
//!
//! ```no_run
//! use pcsckit::{Card, list_readers};
//!
//! # fn main() -> Result<(), pcsckit::Error> {
//! let readers = list_readers()?;
//! let mut card = Card::connect(&readers[0])?;
//! // Hold the card so no other application sends a command between ours.
//! let mut held = card.transaction()?;
//! let mut response = [0; 258];
//! let _length = held.transmit(&[0x00, 0xA4, 0x04, 0x00, 0x00], &mut response)?;
//! # Ok(())
//! # }
//! ```

mod buffer;
mod card;
mod context;
mod error;
mod names;
mod pin_pad;
mod types;

pub use card::{Card, Transaction};
pub use context::{Context, list_readers, wait_for_service};
pub use error::Error;
pub use pcsckit_sys::{AtrMask, ReaderState, control_code};
pub use pin_pad::{PinChange, PinEntry, PinProperties, ReaderProperties};
pub use types::{CardState, Disposition, Pci, ProtocolMask, Protocols, Scope, ShareMode, Status};
