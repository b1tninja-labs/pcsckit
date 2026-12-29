//! The values a connection and a context take (PC/SC Part 5 §3.2.5; `pcsclite.h`, `winscard.h`).

use std::vec::Vec;

/// Whether other applications may use the card too (PC/SC Part 5 §3.2.5.2, `Connect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareMode {
    /// Only this connection.
    Exclusive = 1,
    /// Alongside other connections.
    Shared = 2,
    /// The reader itself, with or without a card in it, for [`Card::control`](crate::Card::control).
    Direct = 3,
}

/// The protocols a connection will accept (PC/SC Part 5 §3.2.5.2, `Connect`). For any other set,
/// give a [`ProtocolMask`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocols {
    /// T=0 only.
    T0 = 1,
    /// T=1 only.
    T1 = 2,
    /// Either.
    Any = 3,
}

/// A set of protocols as the system writes it: `dwPreferredProtocols` and `dwProtocol`.
///
/// The bits for T=0 and T=1 are the same on both systems. [`RAW`](Self::RAW) is not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProtocolMask(pub u32);

impl ProtocolMask {
    /// No protocol, as after connecting [`ShareMode::Direct`].
    pub const UNDEFINED: Self = Self(0);
    /// T=0.
    pub const T0: Self = Self(1);
    /// T=1.
    pub const T1: Self = Self(2);
    /// Raw: `0x0001_0000` on Windows (`winsmcrd.h`), 4 on `pcsc-lite` (`pcsclite.h`).
    pub const RAW: Self = Self(if cfg!(windows) { 0x0001_0000 } else { 4 });

    /// Both sets.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl From<Protocols> for ProtocolMask {
    fn from(protocols: Protocols) -> Self {
        Self(protocols as u32)
    }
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

/// The reach of a [`Context`](crate::Context): `dwScope` (`winscard.h`, `pcsclite.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// This user's.
    User = 0,
    /// This terminal session's.
    Terminal = 1,
    /// The whole system's.
    System = 2,
}

/// A protocol control information structure: `SCARD_IO_REQUEST` and the octets after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pci {
    /// `dwProtocol`.
    pub protocol: ProtocolMask,
    /// The octets that follow the structure.
    pub extra: Vec<u8>,
}

/// What [`Card::status`](crate::Card::status) reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The names the reader is known by.
    pub reader_names: Vec<std::ffi::CString>,
    /// `dwState` in the system's own values: `WinSCard` gives one number from `SCARD_UNKNOWN` (0)
    /// to `SCARD_SPECIFIC` (6), `pcsc-lite` a set of bits from `SCARD_UNKNOWN` (1) to
    /// `SCARD_SPECIFIC` (0x40).
    pub state: u32,
    /// The protocol in use.
    pub protocol: ProtocolMask,
    /// The Answer-to-Reset.
    pub atr: Vec<u8>,
}

/// What [`Card::state`](crate::Card::state) reports (`SCardState`, `WinSCard` only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardState {
    /// `dwState`, `SCARD_UNKNOWN` (0) to `SCARD_SPECIFIC` (6).
    pub state: u32,
    /// The protocol in use.
    pub protocol: ProtocolMask,
    /// The Answer-to-Reset.
    pub atr: Vec<u8>,
}
