//! The system PC/SC service: `WinSCard` on Windows, `pcsc-lite` on Linux.
//!
//! List readers, connect to a card, send it command APDUs, hold a transaction and have a reader
//! with a keypad take a PIN. It carries bytes and does not interpret them. The system calls are in
//! the `pcsckit-sys` crate; nothing here is `unsafe`.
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

mod card;
mod error;
mod names;
mod pin_pad;

pub use card::{Card, Disposition, Protocols, ShareMode, Transaction, list_readers};
pub use error::Error;
pub use pin_pad::PinEntry;
