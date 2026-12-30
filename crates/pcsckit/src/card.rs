//! Readers, connections and transactions.
//!
//! The behaviour relied on is that of the PC/SC Workgroup Interoperability Specification: Part 5
//! §3.2.5.2 (`Connect`, `Disconnect`, `BeginTransaction`, `EndTransaction`, `Transmit`) and Part 3
//! §3.1.2.1 (what a reader subsystem does with an APDU). The numeric values are those of
//! `pcsclite.h`, `winscard.h` and `winsmcrd.h`.

use std::ffi::CStr;
use std::vec;
use std::vec::Vec;

use pcsckit_sys as sys;

use crate::buffer::read_sized;
use crate::names::split;
use crate::pin_pad::{self, PinChange, PinEntry, PinProperties, ReaderProperties};
use crate::{
    CardState, Context, Disposition, Error, Pci, ProtocolMask, Protocols, Scope, ShareMode, Status,
};

/// ISO/IEC 7816-3 allows 33 octets of Answer-to-Reset; `winscard.h` callers commonly offer 36.
const ATR_ROOM: usize = 36;

/// A connection to the card in one reader.
///
/// [`connect`](Self::connect) gives it a context of its own;
/// [`Context::connect`](crate::Context::connect) shares one.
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
        Self::open(
            Context::establish(Scope::User)?,
            reader,
            share,
            protocols.into(),
        )
    }

    pub(crate) fn open(
        context: Context,
        reader: &CStr,
        share: ShareMode,
        protocols: ProtocolMask,
    ) -> Result<Self, Error> {
        let (handle, protocol) =
            sys::connect(context.0.0, reader, share as u32, protocols.0).map_err(Error)?;
        Ok(Self {
            handle,
            protocol,
            on_drop: Some(Disposition::ResetCard),
            _context: context,
        })
    }

    /// The protocol the connection is using.
    #[must_use]
    pub fn active_protocol(&self) -> ProtocolMask {
        ProtocolMask(self.protocol)
    }

    /// Renews the connection, after [`Error::RESET_CARD`] or to change how the card is shared,
    /// doing `initialization` to the card (`SCardReconnect`). Returns the protocol now in use.
    ///
    /// # Errors
    ///
    /// The service's error. Nothing is promised about the card then: `initialization` may already have been done to it.
    pub fn reconnect(
        &mut self,
        share: ShareMode,
        protocols: impl Into<ProtocolMask>,
        initialization: Disposition,
    ) -> Result<ProtocolMask, Error> {
        self.protocol = sys::reconnect(
            self.handle,
            share as u32,
            protocols.into().0,
            initialization as u32,
        )
        .map_err(Error)?;
        Ok(ProtocolMask(self.protocol))
    }

    /// The reader's names, the card's state, the protocol and the Answer-to-Reset
    /// (`SCardStatus`).
    ///
    /// # Errors
    ///
    /// The service's error, for example when the card was removed or reset.
    pub fn status(&self) -> Result<Status, Error> {
        let mut atr = [0; ATR_ROOM];
        let mut tries = 0;
        loop {
            let needed = sys::status(self.handle, None, &mut atr)
                .map_err(Error)?
                .names_length;
            let mut names = vec![0; needed];
            tries += 1;
            match sys::status(self.handle, Some(&mut names), &mut atr).map_err(Error) {
                Ok(status) => {
                    names.truncate(status.names_length);
                    return Ok(Status {
                        reader_names: split(&names),
                        state: status.state,
                        protocol: ProtocolMask(status.protocol),
                        atr: atr[..status.atr_length].to_vec(),
                    });
                }
                Err(Error::INSUFFICIENT_BUFFER) if tries < 3 => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// The card's state, protocol and Answer-to-Reset as `SCardState` gives them. `WinSCard`
    /// only; [`status`](Self::status) works on both systems.
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn state(&self) -> Result<CardState, Error> {
        let mut atr = [0; ATR_ROOM];
        let (state, protocol, written) = sys::state(self.handle, &mut atr).map_err(Error)?;
        Ok(CardState {
            state,
            protocol: ProtocolMask(protocol),
            atr: atr[..written].to_vec(),
        })
    }

    /// The value of the reader or card attribute `id`, one of `SCARD_ATTR_*` (`SCardGetAttrib`).
    /// The octets are the service's or driver's, unconverted: of the Windows name attributes, the
    /// `_W` ones are UTF-16 and the `_A` ones are in the ANSI code page (`winsmcrd.h`).
    ///
    /// # Errors
    ///
    /// The service's or the driver's error, for an attribute the reader does not have.
    pub fn attribute(&self, id: u32) -> Result<Vec<u8>, Error> {
        read_sized(|value| sys::get_attribute(self.handle, id, value))
    }

    /// Sets the attribute `id` (`SCardSetAttrib`).
    ///
    /// # Errors
    ///
    /// The service's or the driver's error.
    pub fn set_attribute(&mut self, id: u32, value: &[u8]) -> Result<(), Error> {
        sys::set_attribute(self.handle, id, value).map_err(Error)
    }

    /// Sends `input` to the reader's driver under `code` and writes its answer into `output`,
    /// returning the length (`SCardControl`). [`control_code`](crate::control_code) builds a code.
    ///
    /// # Errors
    ///
    /// The service's or the driver's error.
    pub fn control(&mut self, code: u32, input: &[u8], output: &mut [u8]) -> Result<usize, Error> {
        sys::control(self.handle, code, input, output).map_err(Error)
    }

    /// How many commands have been sent to the card since the reader was plugged in
    /// (`SCardGetTransmitCount`, `WinSCard` only).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn transmit_count(&self) -> Result<u32, Error> {
        sys::transmit_count(self.handle).map_err(Error)
    }

    /// Starts a transaction and leaves it to the caller to end, for one that outlives a borrow of
    /// the card. [`transaction`](Self::transaction) ends it by itself.
    ///
    /// # Errors
    ///
    /// As [`transaction`](Self::transaction).
    pub fn begin_transaction(&mut self) -> Result<(), Error> {
        sys::begin_transaction(self.handle).map_err(Error)
    }

    /// Ends the transaction [`begin_transaction`](Self::begin_transaction) started, doing to the
    /// card what `disposition` says.
    ///
    /// # Errors
    ///
    /// The service's error, for example [`Error::NOT_TRANSACTED`].
    pub fn end_transaction(&mut self, disposition: Disposition) -> Result<(), Error> {
        sys::end_transaction(self.handle, disposition as u32).map_err(Error)
    }

    /// The card's Answer-to-Reset.
    ///
    /// # Errors
    ///
    /// The service's error, for example when the card was removed or reset.
    pub fn atr(&self) -> Result<Vec<u8>, Error> {
        let mut atr = [0; ATR_ROOM];
        let status = sys::status(self.handle, None, &mut atr).map_err(Error)?;
        Ok(atr[..status.atr_length].to_vec())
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
        self.run_feature(pin_pad::VERIFY_PIN_DIRECT, &entry.encode(command), response)
    }

    /// Has the reader collect the current and the new PIN on its own keypad, put them into
    /// `command` (a CHANGE REFERENCE DATA APDU, `INS` 24h, with a placeholder data field) and send
    /// that to the card. The PINs never reach this computer. A reader takes only `INS` 20h or
    /// 24h here (CCID 1.1 §6.1.11.7).
    ///
    /// Writes the card's response into `response` and returns its length, or `None` when the
    /// reader offers no such feature; nothing has then been sent to the card. A response of
    /// `64 00` means the entry timed out, `64 01` that it was cancelled, `64 02` that the two
    /// entries of the new PIN differ and `6B 80` that a PIN's length was out of range (PC/SC
    /// Part 10 §2.6.3); those come from the reader, not the card.
    ///
    /// Source: PC/SC Part 10 §2.2 (`GET_FEATURE_REQUEST`), §2.5.3 (`PIN_MODIFY`) and §2.6.4
    /// (`FEATURE_MODIFY_PIN_DIRECT`).
    ///
    /// # Errors
    ///
    /// The service's or the driver's error.
    pub fn change_pin_on_reader(
        &mut self,
        change: &PinChange,
        command: &[u8],
        response: &mut [u8],
    ) -> Result<Option<usize>, Error> {
        self.run_feature(
            pin_pad::MODIFY_PIN_DIRECT,
            &change.encode(command),
            response,
        )
    }

    /// What the reader's keypad supports: its display, the conditions that can end an entry and
    /// whether it has a second timeout. `None` when the reader offers no such feature; a reader
    /// with a keypad is then to be taken as having no display, all three conditions and no second
    /// timeout (PC/SC Part 10 §2.6.8), so `None` does not say there is no keypad. Nothing is sent
    /// to the card.
    ///
    /// Source: PC/SC Part 10 §2.2 (`GET_FEATURE_REQUEST`), §2.5.5 (`PIN_PROPERTIES`) and §2.6.8
    /// (`FEATURE_IFD_PIN_PROPERTIES`).
    ///
    /// # Errors
    ///
    /// The service's or the driver's error, or [`Error::INVALID_VALUE`] when the reader's answer
    /// is shorter than the structure.
    pub fn pin_properties(&mut self) -> Result<Option<PinProperties>, Error> {
        pin_pad::pin_properties(|code, input, output| {
            sys::control(self.handle, code, input, output)
        })
    }

    /// The reader's properties: display, PIN sizes, firmware, USB ids and more. `None` when the
    /// reader offers no such feature. Nothing is sent to the card.
    ///
    /// Source: PC/SC Part 10 §2.2 (`GET_FEATURE_REQUEST`) and §2.6.14
    /// (`FEATURE_GET_TLV_PROPERTIES`).
    ///
    /// # Errors
    ///
    /// The service's or the driver's error.
    pub fn reader_properties(&mut self) -> Result<Option<ReaderProperties>, Error> {
        pin_pad::reader_properties(|code, input, output| {
            sys::control(self.handle, code, input, output)
        })
    }

    fn run_feature(
        &mut self,
        tag: u8,
        input: &[u8],
        response: &mut [u8],
    ) -> Result<Option<usize>, Error> {
        let control =
            |code, input: &[u8], output: &mut [u8]| sys::control(self.handle, code, input, output);
        pin_pad::run_feature(control, tag, input, response)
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
        sys::transmit(self.handle, self.protocol, &[], command, None, response).map_err(Error)
    }

    /// [`transmit`](Self::transmit) with the protocol structures given by the caller: `send_pci`
    /// goes with the command, and when `receive_pci` is given it is offered to the service, with
    /// room for as many extra octets as it holds, and replaced by what the service wrote. Those
    /// octets start as zeros, not as the caller left them, and `pcsc-lite` writes none. Do not
    /// take that protocol for [`active_protocol`](Self::active_protocol): `pcsc-lite` 2.3.3 wrote
    /// 1 for a T=1 exchange.
    ///
    /// # Errors
    ///
    /// As [`transmit`](Self::transmit). `receive_pci` is then unchanged.
    pub fn transmit_with(
        &mut self,
        send_pci: &Pci,
        command: &[u8],
        receive_pci: Option<&mut Pci>,
        response: &mut [u8],
    ) -> Result<usize, Error> {
        let mut extra = receive_pci
            .as_ref()
            .map_or_else(Vec::new, |pci| vec![0; pci.extra.len()]);
        let mut answer = receive_pci.as_ref().map(|pci| sys::ReceivePci {
            protocol: pci.protocol.0,
            extra: &mut extra,
            extra_length: 0,
        });
        let length = sys::transmit(
            self.handle,
            send_pci.protocol.0,
            &send_pci.extra,
            command,
            answer.as_mut(),
            response,
        )
        .map_err(Error)?;
        let written = answer.map(|answer| (answer.protocol, answer.extra_length));
        if let (Some(pci), Some((protocol, count))) = (receive_pci, written) {
            extra.truncate(count);
            pci.protocol = ProtocolMask(protocol);
            pci.extra = extra;
        }
        Ok(length)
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

    /// [`Card::change_pin_on_reader`] inside the transaction.
    ///
    /// # Errors
    ///
    /// As [`Card::change_pin_on_reader`].
    pub fn change_pin_on_reader(
        &mut self,
        change: &PinChange,
        command: &[u8],
        response: &mut [u8],
    ) -> Result<Option<usize>, Error> {
        self.card.change_pin_on_reader(change, command, response)
    }

    /// [`Card::pin_properties`] inside the transaction.
    ///
    /// # Errors
    ///
    /// As [`Card::pin_properties`].
    pub fn pin_properties(&mut self) -> Result<Option<PinProperties>, Error> {
        self.card.pin_properties()
    }

    /// [`Card::reader_properties`] inside the transaction.
    ///
    /// # Errors
    ///
    /// As [`Card::reader_properties`].
    pub fn reader_properties(&mut self) -> Result<Option<ReaderProperties>, Error> {
        self.card.reader_properties()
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
