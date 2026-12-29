//! Readers, connections and transactions.
//!
//! The behaviour relied on is that of the PC/SC Workgroup Interoperability Specification: Part 5
//! §3.2.5.2 (`Connect`, `Disconnect`, `BeginTransaction`, `EndTransaction`, `Transmit`) and Part 3
//! §3.1.2.1 (what a reader subsystem does with an APDU). The numeric values are those of
//! `pcsclite.h`, `winscard.h` and `winsmcrd.h`.

use std::ffi::{CStr, CString};
use std::vec;
use std::vec::Vec;

use pcsckit_sys as sys;

use crate::Error;
use crate::names::split;
use crate::pin_pad::{self, PinEntry};

/// Whether other applications may use the card too (PC/SC Part 5 §3.2.5.2, `Connect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareMode {
    /// Only this connection.
    Exclusive = 1,
    /// Alongside other connections.
    Shared = 2,
}

/// The protocols a connection will accept (PC/SC Part 5 §3.2.5.2, `Connect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocols {
    /// T=0 only.
    T0 = 1,
    /// T=1 only.
    T1 = 2,
    /// Either.
    Any = 3,
}

/// What to do to the card when a connection or transaction ends (PC/SC Part 5 §3.2.5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Nothing.
    LeaveCard = 0,
    /// Reset it.
    ResetCard = 1,
    /// Power it down.
    UnpowerCard = 2,
    /// Eject it.
    EjectCard = 3,
}

/// A user-scope context, released when dropped.
struct Context(sys::Handle);

impl Context {
    fn establish() -> Result<Self, Error> {
        sys::establish_context().map(Self).map_err(Error)
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // Nothing can be done about a failure here.
        let _ = sys::release_context(self.0);
    }
}

/// The names of the readers the PC/SC service knows, empty when there are none.
///
/// The names are the service's own bytes, so each can be passed back to [`Card::connect`]; use
/// `CStr::to_string_lossy` to show one.
///
/// # Errors
///
/// The service's error, for example [`Error::NO_SERVICE`].
pub fn list_readers() -> Result<Vec<CString>, Error> {
    let context = Context::establish()?;
    // A reader may arrive between asking for the size and asking for the names.
    let mut tries = 0;
    loop {
        let needed = match sys::list_readers(context.0, None).map_err(Error) {
            Err(Error::NO_READERS_AVAILABLE) => return Ok(Vec::new()),
            other => other?,
        };
        let mut names = vec![0; needed];
        tries += 1;
        match sys::list_readers(context.0, Some(&mut names)).map_err(Error) {
            Ok(written) => {
                names.truncate(written);
                return Ok(split(&names));
            }
            Err(Error::NO_READERS_AVAILABLE) => return Ok(Vec::new()),
            Err(Error::INSUFFICIENT_BUFFER) if tries < 3 => {}
            Err(error) => return Err(error),
        }
    }
}

/// A connection to the card in one reader.
///
/// Dropping it disconnects and **resets the card**, which ends any verified-PIN state on it. Use
/// [`disconnect`](Self::disconnect) to choose otherwise.
pub struct Card {
    handle: sys::Handle,
    protocol: u32,
    /// What `Drop` still has to do; `None` once disconnected.
    on_drop: Option<Disposition>,
    /// Declared last so it is released after the card is disconnected.
    _context: Context,
}

impl Card {
    /// Connects to the card in `reader`, shared with other applications, under T=0 or T=1.
    ///
    /// # Errors
    ///
    /// The service's error: no such reader, no card in it, or another application holding it
    /// exclusively.
    pub fn connect(reader: &CStr) -> Result<Self, Error> {
        Self::connect_with(reader, ShareMode::Shared, Protocols::Any)
    }

    /// Connects with a chosen share mode and set of acceptable protocols.
    ///
    /// # Errors
    ///
    /// As [`connect`](Self::connect).
    pub fn connect_with(
        reader: &CStr,
        share: ShareMode,
        protocols: Protocols,
    ) -> Result<Self, Error> {
        let context = Context::establish()?;
        let (handle, protocol) =
            sys::connect(context.0, reader, share as u32, protocols as u32).map_err(Error)?;
        Ok(Self {
            handle,
            protocol,
            on_drop: Some(Disposition::ResetCard),
            _context: context,
        })
    }

    /// The card's Answer-to-Reset.
    ///
    /// # Errors
    ///
    /// The service's error, for example when the card was removed or reset.
    pub fn atr(&self) -> Result<Vec<u8>, Error> {
        // ISO/IEC 7816-3 allows 33 bytes; `winscard.h` callers commonly offer 36.
        let mut atr = [0; 36];
        let written = sys::status(self.handle, &mut atr).map_err(Error)?;
        Ok(atr[..written].to_vec())
    }

    /// Starts a transaction: until the returned value is dropped, other applications cannot use
    /// the card. Take one around any commands that depend on each other (SELECT and what follows,
    /// VERIFY and the operation it unlocks, a chain, GET RESPONSE).
    ///
    /// The call blocks while another application holds a transaction. Dropping the result ends
    /// the transaction and leaves the card as it is.
    ///
    /// Source: PC/SC Part 5 §3.2.5.2, `BeginTransaction` and `EndTransaction`.
    ///
    /// # Errors
    ///
    /// The service's error, for example [`Error::RESET_CARD`] after another application reset the
    /// card.
    pub fn transaction(&mut self) -> Result<Transaction<'_>, Error> {
        sys::begin_transaction(self.handle).map_err(Error)?;
        Ok(Transaction {
            card: self,
            open: true,
        })
    }

    /// Disconnects, leaving the card as `disposition` says.
    ///
    /// # Errors
    ///
    /// The service's error. The handle is then dropped, which tries again with a reset.
    pub fn disconnect(mut self, disposition: Disposition) -> Result<(), Error> {
        sys::disconnect(self.handle, disposition as u32).map_err(Error)?;
        self.on_drop = None;
        Ok(())
    }

    /// Has the reader collect a PIN on its own keypad, put it into `command` (a VERIFY APDU with
    /// a placeholder data field) and send that to the card. The PIN never reaches this computer.
    ///
    /// Writes the card's response into `response` and returns its length, or `None` when the
    /// reader offers no such feature. A response of `64 00` means the entry timed out, `64 01`
    /// that it was cancelled and `6B 80` that the PIN's length was out of range (PC/SC Part 10
    /// §2.6.3); those come from the reader, not the card.
    ///
    /// Source: PC/SC Part 10 §2.2 (`GET_FEATURE_REQUEST`), §2.5.2 (`PIN_VERIFY`) and §2.6.4
    /// (`FEATURE_VERIFY_PIN_DIRECT`).
    ///
    /// # Errors
    ///
    /// The service's or the driver's error.
    pub fn verify_on_reader(
        &mut self,
        entry: &PinEntry,
        command: &[u8],
        response: &mut [u8],
    ) -> Result<Option<usize>, Error> {
        let mut features = [0; 256];
        let request = sys::control_code(pin_pad::GET_FEATURE_REQUEST);
        let written = match sys::control(self.handle, request, &[], &mut features) {
            Ok(written) => written,
            Err(status) if pin_pad::unsupported(status) => return Ok(None),
            Err(status) => return Err(Error(status)),
        };
        let Some(code) = pin_pad::feature(&features[..written], pin_pad::VERIFY_PIN_DIRECT) else {
            return Ok(None);
        };
        sys::control(self.handle, code, &entry.encode(command), response)
            .map(Some)
            .map_err(Error)
    }

    /// Sends one command APDU and writes the card's response, data and status word, into
    /// `response`, returning its length. It is one `SCardTransmit`: no chaining, no
    /// GET RESPONSE and no retry.
    ///
    /// Source: PC/SC Part 5 §3.2.5.2, `Transmit`.
    ///
    /// # Errors
    ///
    /// The service's error, for example [`Error::INSUFFICIENT_BUFFER`].
    pub fn transmit(&mut self, command: &[u8], response: &mut [u8]) -> Result<usize, Error> {
        sys::transmit(self.handle, self.protocol, command, response).map_err(Error)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        if let Some(disposition) = self.on_drop {
            let _ = sys::disconnect(self.handle, disposition as u32);
        }
    }
}

/// A [`Card`] held in a transaction.
pub struct Transaction<'a> {
    card: &'a mut Card,
    open: bool,
}

impl Transaction<'_> {
    /// [`Card::transmit`] inside the transaction.
    ///
    /// # Errors
    ///
    /// As [`Card::transmit`].
    pub fn transmit(&mut self, command: &[u8], response: &mut [u8]) -> Result<usize, Error> {
        self.card.transmit(command, response)
    }

    /// [`Card::verify_on_reader`] inside the transaction, so that no other application comes
    /// between the verification and what it unlocks.
    ///
    /// # Errors
    ///
    /// As [`Card::verify_on_reader`].
    pub fn verify_on_reader(
        &mut self,
        entry: &PinEntry,
        command: &[u8],
        response: &mut [u8],
    ) -> Result<Option<usize>, Error> {
        self.card.verify_on_reader(entry, command, response)
    }

    /// Ends the transaction, doing to the card what `disposition` says.
    ///
    /// # Errors
    ///
    /// The service's error. The transaction is then dropped, which tries to end it again.
    pub fn end(mut self, disposition: Disposition) -> Result<(), Error> {
        sys::end_transaction(self.card.handle, disposition as u32).map_err(Error)?;
        self.open = false;
        Ok(())
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if self.open {
            let _ = sys::end_transaction(self.card.handle, Disposition::LeaveCard as u32);
        }
    }
}
