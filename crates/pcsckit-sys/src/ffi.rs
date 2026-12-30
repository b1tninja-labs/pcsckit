//! The calls both systems have. The only `unsafe` in the workspace is in this module and `windows`. Each block passes
//! pointers that come from a live reference or slice, with the length taken from that same slice.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};
use std::ptr;

#[cfg(windows)]
use crate::wide;

/// `LONG`, `DWORD` and the handle types: 32-bit values and pointer-sized handles on Windows, C
/// `long` on Linux, and 32-bit values and handles on macOS (`wintypes.h`, `pcsclite.h`).
#[cfg(windows)]
mod types {
    /// `LONG`.
    pub type Long = i32;
    /// `DWORD`.
    pub type Dword = u32;
    /// `SCARDCONTEXT` and `SCARDHANDLE`.
    pub type Handle = usize;
}
#[cfg(target_os = "macos")]
mod types {
    /// `LONG`.
    pub type Long = i32;
    /// `DWORD`.
    pub type Dword = u32;
    /// `SCARDCONTEXT` and `SCARDHANDLE`.
    pub type Handle = i32;
}
#[cfg(not(any(windows, target_os = "macos")))]
mod types {
    /// `LONG`.
    pub type Long = std::ffi::c_long;
    /// `DWORD`.
    pub type Dword = std::ffi::c_ulong;
    /// `SCARDCONTEXT` and `SCARDHANDLE`.
    pub type Handle = std::ffi::c_long;
}

pub use types::Handle;
pub(crate) use types::{Dword, Long};

/// The room for an Answer-to-Reset in a reader state: `rgbAtr[36]` in `winscard.h`,
/// `MAX_ATR_SIZE` (33) in `pcsclite.h`.
pub const STATE_ATR_SIZE: usize = if cfg!(windows) { 36 } else { 33 };

/// `ERROR_INSUFFICIENT_BUFFER`'s PC/SC twin, `SCARD_E_INSUFFICIENT_BUFFER`.
pub(crate) const INSUFFICIENT_BUFFER: u32 = 0x8010_0008;

/// `SCARD_E_INVALID_PARAMETER`.
pub(crate) const INVALID_PARAMETER: u32 = 0x8010_0004;

/// The character of the names the system takes: UTF-16 on Windows, where the `W` functions are
/// called.
#[cfg(windows)]
pub(crate) type Char = u16;
/// The character of the names the system takes.
#[cfg(not(windows))]
pub(crate) type Char = std::ffi::c_char;

/// `name` as the system takes it, kept alive by the caller for as long as the pointer is used.
///
/// # Errors
///
/// On Windows, `SCARD_E_INVALID_PARAMETER` when `name` is not UTF-8.
#[cfg(windows)]
pub(crate) fn system_name(name: &CStr) -> Result<Vec<u16>, u32> {
    wide::name(name)
}
/// `name` as the system takes it: as it is.
#[cfg(not(windows))]
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn system_name(name: &CStr) -> Result<&CStr, u32> {
    Ok(name)
}

/// The multi-string `list` as the system takes it.
///
/// # Errors
///
/// `SCARD_E_INVALID_PARAMETER` when `list` does not end in two NULs, or on Windows is not UTF-8.
#[cfg(windows)]
pub(crate) fn system_list(list: &[u8]) -> Result<Vec<u16>, u32> {
    wide::list(multi_string(list)?)
}
/// The multi-string `list` as the system takes it: as it is.
#[cfg(not(windows))]
pub(crate) fn system_list(list: &[u8]) -> Result<&[Char], u32> {
    let list = multi_string(list)?;
    // SAFETY: `c_char` has the size and alignment of `u8`, and the length is the same.
    Ok(unsafe { std::slice::from_raw_parts(list.as_ptr().cast(), list.len()) })
}

/// Has `call` write a multi-string of names, and gives it to the caller in `names` as bytes. `call`
/// takes a buffer and its length in characters, null and zero to ask for the length. Returns what
/// `call` did and the length in bytes written, or with no buffer the room to offer.
#[cfg(not(windows))]
fn names_out(
    names: Option<&mut [u8]>,
    call: impl FnOnce(*mut Char, *mut Dword) -> Result<(), u32>,
) -> (Result<(), u32>, usize) {
    let capacity = names.as_ref().map(|names| names.len());
    let (pointer, mut size) = output::<Char>(names);
    let result = call(pointer, &raw mut size);
    let needed = usize::try_from(size).unwrap_or(usize::MAX);
    (
        result,
        capacity.map_or(needed, |capacity| needed.min(capacity)),
    )
}
/// As above, from UTF-16 to UTF-8. With no buffer the room to offer is the most the names can take,
/// and a buffer is only sure to do when it is that large.
#[cfg(windows)]
pub(crate) fn names_out(
    names: Option<&mut [u8]>,
    call: impl FnOnce(*mut Char, *mut Dword) -> Result<(), u32>,
) -> (Result<(), u32>, usize) {
    let Some(names) = names else {
        let mut size = 0;
        let result = call(ptr::null_mut(), &raw mut size);
        let needed = usize::try_from(size).unwrap_or(usize::MAX);
        return (result, wide::utf8_room(needed));
    };
    let mut units = vec![0; wide::units_for(names.len())];
    let mut size = length(units.len());
    let outcome = call(units.as_mut_ptr(), &raw mut size)
        .and_then(|()| wide::utf8_into(&units[..written(size, units.len())], names));
    match outcome {
        Ok(count) => (Ok(()), count),
        Err(status) => (Err(status), 0),
    }
}

/// `SCARD_READERSTATE` (`SCARD_READERSTATEW` on Windows). macOS packs it to one byte
/// (`#pragma pack(1)` in the framework's `pcsclite.h`).
#[cfg_attr(not(target_os = "macos"), repr(C))]
#[cfg_attr(target_os = "macos", repr(C, packed))]
pub(crate) struct RawState {
    name: *const Char,
    user_data: *mut c_void,
    current: Dword,
    event: Dword,
    atr_length: Dword,
    atr: [u8; STATE_ATR_SIZE],
}

/// One reader in a status change or card search.
///
/// The system's structure is built from it for each call, so that the name it points to is one that
/// lives as long as the call.
pub struct ReaderState<'a> {
    name: &'a CStr,
    current: Dword,
    event: Dword,
    atr_length: Dword,
    atr: [u8; STATE_ATR_SIZE],
}

/// Builds the system's structures for `states`, has `call` use them and copies back what it wrote,
/// whether or not it succeeded.
///
/// # Errors
///
/// The status `call` returns, or without calling it that of a name [`system_name`] rejects.
pub(crate) fn with_states(
    states: &mut [ReaderState<'_>],
    call: impl FnOnce(&mut [RawState]) -> Long,
) -> Result<(), u32> {
    let names = states
        .iter()
        .map(|state| system_name(state.name))
        .collect::<Result<Vec<_>, _>>()?;
    let mut raw: Vec<RawState> = states
        .iter()
        .zip(&names)
        .map(|(state, name)| RawState {
            name: name.as_ptr(),
            user_data: ptr::null_mut(),
            current: state.current,
            event: state.event,
            atr_length: state.atr_length,
            atr: state.atr,
        })
        .collect();
    let result = code(call(&mut raw));
    for (state, raw) in states.iter_mut().zip(raw) {
        state.current = raw.current;
        state.event = raw.event;
        state.atr_length = raw.atr_length;
        state.atr = raw.atr;
    }
    result
}

impl<'a> ReaderState<'a> {
    /// `SCARD_STATE_UNAWARE`: the caller does not know the state.
    pub const UNAWARE: u32 = 0;
    /// `SCARD_STATE_IGNORE`.
    pub const IGNORE: u32 = 0x0001;
    /// `SCARD_STATE_CHANGED`.
    pub const CHANGED: u32 = 0x0002;
    /// `SCARD_STATE_UNKNOWN`: no such reader.
    pub const UNKNOWN: u32 = 0x0004;
    /// `SCARD_STATE_UNAVAILABLE`.
    pub const UNAVAILABLE: u32 = 0x0008;
    /// `SCARD_STATE_EMPTY`: no card.
    pub const EMPTY: u32 = 0x0010;
    /// `SCARD_STATE_PRESENT`: a card.
    pub const PRESENT: u32 = 0x0020;
    /// `SCARD_STATE_ATRMATCH`.
    pub const ATRMATCH: u32 = 0x0040;
    /// `SCARD_STATE_EXCLUSIVE`.
    pub const EXCLUSIVE: u32 = 0x0080;
    /// `SCARD_STATE_INUSE`.
    pub const INUSE: u32 = 0x0100;
    /// `SCARD_STATE_MUTE`.
    pub const MUTE: u32 = 0x0200;
    /// `SCARD_STATE_UNPOWERED`.
    pub const UNPOWERED: u32 = 0x0400;

    /// A reader named `name` whose state the caller believes to be `current`. The bits above the
    /// low sixteen count the card's insertions and removals.
    #[must_use]
    pub fn new(name: &'a CStr, current: u32) -> Self {
        Self {
            name,
            current: Dword::from(current),
            event: 0,
            atr_length: 0,
            atr: [0; STATE_ATR_SIZE],
        }
    }

    /// The reader's name.
    #[must_use]
    pub fn name(&self) -> &'a CStr {
        self.name
    }

    /// `dwCurrentState`.
    #[must_use]
    pub fn current_state(&self) -> u32 {
        narrow(self.current)
    }

    /// Sets `dwCurrentState` for the next call.
    pub fn set_current_state(&mut self, state: u32) {
        self.current = Dword::from(state);
    }

    /// `dwEventState`: the state the service last reported.
    #[must_use]
    pub fn event_state(&self) -> u32 {
        narrow(self.event)
    }

    /// Sets `dwEventState`, which a caller relaying another program's structure passes in.
    pub fn set_event_state(&mut self, state: u32) {
        self.event = Dword::from(state);
    }

    /// The Answer-to-Reset, `cbAtr` octets of `rgbAtr`.
    #[must_use]
    pub fn atr(&self) -> &[u8] {
        let length = usize::try_from(self.atr_length).unwrap_or(usize::MAX);
        &self.atr[..length.min(STATE_ATR_SIZE)]
    }

    /// Sets the Answer-to-Reset; octets past [`STATE_ATR_SIZE`] are dropped.
    pub fn set_atr(&mut self, atr: &[u8]) {
        let count = atr.len().min(STATE_ATR_SIZE);
        self.atr = [0; STATE_ATR_SIZE];
        self.atr[..count].copy_from_slice(&atr[..count]);
        self.atr_length = length(count);
    }
}

/// `SCARD_ATRMASK` of `winscard.h`: an ATR and the bits of it that must match.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AtrMask {
    length: Dword,
    atr: [u8; 36],
    mask: [u8; 36],
}

impl AtrMask {
    /// The ATR and the mask, each of the length given to [`new`](Self::new).
    #[cfg(windows)]
    pub(crate) fn parts(&self) -> (&[u8], &[u8]) {
        let length = written(self.length, self.atr.len());
        (&self.atr[..length], &self.mask[..length])
    }

    /// `None` when `atr` and `mask` differ in length or exceed 36 octets.
    #[must_use]
    pub fn new(atr: &[u8], mask: &[u8]) -> Option<Self> {
        if atr.len() != mask.len() || atr.len() > 36 {
            return None;
        }
        let mut entry = Self {
            length: length(atr.len()),
            atr: [0; 36],
            mask: [0; 36],
        };
        entry.atr[..atr.len()].copy_from_slice(atr);
        entry.mask[..mask.len()].copy_from_slice(mask);
        Some(entry)
    }
}

/// `SCARD_IO_REQUEST`: two `DWORD`s.
#[repr(C)]
struct IoRequest {
    protocol: Dword,
    length: Dword,
}

/// Declares one function under its name on each system.
macro_rules! system {
    ($(fn $name:ident = $windows:literal / $other:literal ($($arg:ident: $ty:ty),*);)*) => {
        #[cfg(windows)]
        #[link(name = "winscard")]
        unsafe extern "system" {
            $(#[link_name = $windows] fn $name($($arg: $ty),*) -> Long;)*
        }
        #[cfg(not(windows))]
        #[cfg_attr(target_os = "linux", link(name = "pcsclite"))]
        #[cfg_attr(target_os = "macos", link(name = "PCSC", kind = "framework"))]
        unsafe extern "C" {
            $(#[link_name = $other] fn $name($($arg: $ty),*) -> Long;)*
        }
    };
}

system! {
    fn establish = "SCardEstablishContext" / "SCardEstablishContext"
        (scope: Dword, first: *const c_void, second: *const c_void, context: *mut Handle);
    fn release = "SCardReleaseContext" / "SCardReleaseContext" (context: Handle);
    fn valid = "SCardIsValidContext" / "SCardIsValidContext" (context: Handle);
    fn stop = "SCardCancel" / "SCardCancel" (context: Handle);
    fn groups = "SCardListReaderGroupsW" / "SCardListReaderGroups"
        (context: Handle, names: *mut Char, length: *mut Dword);
    fn status_change = "SCardGetStatusChangeW" / "SCardGetStatusChange"
        (context: Handle, timeout: Dword, states: *mut RawState, count: Dword);
    fn reopen = "SCardReconnect" / "SCardReconnect"
        (card: Handle, share: Dword, protocols: Dword, initialization: Dword, active: *mut Dword);
    fn attribute = "SCardGetAttrib" / "SCardGetAttrib"
        (card: Handle, id: Dword, value: *mut u8, length: *mut Dword);
    fn change_attribute = "SCardSetAttrib" / "SCardSetAttrib"
        (card: Handle, id: Dword, value: *const u8, length: Dword);
    fn readers = "SCardListReadersW" / "SCardListReaders"
        (context: Handle, groups: *const Char, names: *mut Char, length: *mut Dword);
    fn open = "SCardConnectW" / "SCardConnect"
        (context: Handle, reader: *const Char, share: Dword, protocols: Dword,
         card: *mut Handle, active: *mut Dword);
    fn close = "SCardDisconnect" / "SCardDisconnect" (card: Handle, disposition: Dword);
    fn begin = "SCardBeginTransaction" / "SCardBeginTransaction" (card: Handle);
    fn end = "SCardEndTransaction" / "SCardEndTransaction" (card: Handle, disposition: Dword);
    fn exchange = "SCardTransmit" / "SCardTransmit"
        (card: Handle, send_pci: *const IoRequest, send: *const u8, send_length: Dword,
         receive_pci: *mut IoRequest, receive: *mut u8, receive_length: *mut Dword);
    fn card_status = "SCardStatusW" / "SCardStatus"
        (card: Handle, names: *mut Char, names_length: *mut Dword, state: *mut Dword,
         protocol: *mut Dword, atr: *mut u8, atr_length: *mut Dword);
}

// Apart from the others because macOS has a third name for it: `SCardControl` there is the old
// call without a control code, and the header renames `SCardControl` to `SCardControl132`.
#[cfg_attr(windows, link(name = "winscard"))]
#[cfg_attr(target_os = "linux", link(name = "pcsclite"))]
#[cfg_attr(target_os = "macos", link(name = "PCSC", kind = "framework"))]
unsafe extern "system" {
    #[cfg_attr(target_os = "macos", link_name = "SCardControl132")]
    #[cfg_attr(not(target_os = "macos"), link_name = "SCardControl")]
    fn command(
        card: Handle,
        code: Dword,
        send: *const c_void,
        send_length: Dword,
        receive: *mut c_void,
        receive_length: Dword,
        returned: *mut Dword,
    ) -> Long;
}

/// `SCARD_CTL_CODE`: the control code of function `function`. On Windows it is
/// `CTL_CODE(FILE_DEVICE_SMARTCARD, function, METHOD_BUFFERED, FILE_ANY_ACCESS)` (`winsmcrd.h`,
/// `winioctl.h`); `pcsc-lite` adds the function to `0x42000000` (`reader.h`). The macOS framework
/// has no `reader.h`, and `pcsc-lite`'s value is used there.
#[must_use]
pub const fn control_code(function: u32) -> u32 {
    if cfg!(windows) {
        (0x31 << 16) | (function << 2)
    } else {
        0x4200_0000 + function
    }
}

/// `SCardControl`: sends `send` to the reader's driver and returns the length written into
/// `receive`.
///
/// # Errors
///
/// The service's status code.
pub fn control(card: Handle, code_: u32, send: &[u8], receive: &mut [u8]) -> Result<usize, u32> {
    let mut returned = 0;
    // SAFETY: `send` and `receive` are passed with their own lengths and `returned` is a live local.
    code(unsafe {
        command(
            card,
            Dword::from(code_),
            send.as_ptr().cast::<c_void>(),
            length(send.len()),
            receive.as_mut_ptr().cast::<c_void>(),
            length(receive.len()),
            &raw mut returned,
        )
    })?;
    Ok(usize::try_from(returned)
        .unwrap_or(usize::MAX)
        .min(receive.len()))
}

/// The status code as the 32-bit value the headers write it as.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn code(status: Long) -> Result<(), u32> {
    match status as u32 {
        0 => Ok(()),
        other => Err(other),
    }
}

/// A slice length as a `DWORD`. A longer slice is offered as one less than the largest `DWORD`,
/// which is `SCARD_AUTOALLOCATE`: it would have the service write a pointer into the buffer.
pub(crate) fn length(bytes: usize) -> Dword {
    Dword::try_from(bytes)
        .unwrap_or(Dword::MAX)
        .min(Dword::MAX - 1)
}

/// A `DWORD` the service wrote, which holds a 32-bit quantity on every system.
#[allow(clippy::unnecessary_cast, clippy::cast_possible_truncation)]
pub(crate) fn narrow(value: Dword) -> u32 {
    value as u32
}

/// A length the service wrote, never more than the buffer it was given.
pub(crate) fn written(length: Dword, capacity: usize) -> usize {
    usize::try_from(length).unwrap_or(usize::MAX).min(capacity)
}

/// The pointer and length of an optional output buffer: null and zero ask for the length needed.
pub(crate) fn output<T>(buffer: Option<&mut [u8]>) -> (*mut T, Dword) {
    match buffer {
        Some(buffer) => (buffer.as_mut_ptr().cast::<T>(), length(buffer.len())),
        None => (ptr::null_mut(), 0),
    }
}

/// A PC/SC "multi-string" must end in two NULs, or the service reads past it.
fn multi_string(list: &[u8]) -> Result<&[u8], u32> {
    if list.ends_with(&[0, 0]) {
        Ok(list)
    } else {
        Err(INVALID_PARAMETER)
    }
}

/// `SCardEstablishContext` with `scope` (`SCARD_SCOPE_USER` 0, `TERMINAL` 1, `SYSTEM` 2).
///
/// # Errors
///
/// The service's status code.
pub fn establish_context(scope: u32) -> Result<Handle, u32> {
    let mut context = 0;
    // SAFETY: the two reserved pointers are null and `context` is a live local.
    code(unsafe {
        establish(
            Dword::from(scope),
            ptr::null(),
            ptr::null(),
            &raw mut context,
        )
    })?;
    Ok(context)
}

/// `SCardReleaseContext`.
///
/// # Errors
///
/// The service's status code.
pub fn release_context(context: Handle) -> Result<(), u32> {
    // SAFETY: passes a handle by value; the service rejects one it did not issue.
    code(unsafe { release(context) })
}

/// `SCardIsValidContext`.
///
/// # Errors
///
/// The service's status code.
pub fn is_valid_context(context: Handle) -> Result<(), u32> {
    // SAFETY: passes a handle by value.
    code(unsafe { valid(context) })
}

/// `SCardCancel`: ends the blocking calls outstanding on `context`.
///
/// # Errors
///
/// The service's status code.
pub fn cancel(context: Handle) -> Result<(), u32> {
    // SAFETY: passes a handle by value.
    code(unsafe { stop(context) })
}

/// `SCardListReaderGroups`, with the buffer convention of [`list_readers`].
///
/// # Errors
///
/// The service's status code.
pub fn list_reader_groups(context: Handle, names: Option<&mut [u8]>) -> Result<usize, u32> {
    let (result, length) = names_out(names, |pointer, size| {
        // SAFETY: `pointer` is null, asking for the size, or points at `size` writable characters.
        code(unsafe { groups(context, pointer, size) })
    });
    result.map(|()| length)
}

/// `SCardListReaders` for `wanted` groups, a multi-string, or every group when `None`. With
/// `names` of `None` returns the length needed; otherwise fills `names` with NUL-terminated names
/// ending in an empty one, and returns the length written.
///
/// # Errors
///
/// The service's status code, or `SCARD_E_INVALID_PARAMETER` when `wanted` does not end in two
/// NULs.
pub fn list_readers(
    context: Handle,
    wanted: Option<&[u8]>,
    names: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let wanted = wanted.map(system_list).transpose()?;
    let wanted = match &wanted {
        Some(list) => list.as_ptr(),
        None => ptr::null(),
    };
    let (result, length) = names_out(names, |pointer, size| {
        // SAFETY: `wanted` is null or points at a list, alive here, that ends in two NULs;
        // `pointer` is null or points at `size` writable characters.
        code(unsafe { readers(context, wanted, pointer, size) })
    });
    result.map(|()| length)
}

/// `SCardGetStatusChange`: waits up to `timeout` milliseconds (`0xFFFF_FFFF` is for ever) until a
/// reader's state differs from its `current_state`.
///
/// # Errors
///
/// The service's status code, among them `SCARD_E_TIMEOUT` and `SCARD_E_CANCELLED`.
pub fn get_status_change(
    context: Handle,
    timeout: u32,
    states: &mut [ReaderState<'_>],
) -> Result<(), u32> {
    with_states(states, |raw| {
        let count = length(raw.len());
        // SAFETY: `raw` holds `count` structures of the C layout, each naming a live string.
        unsafe { status_change(context, Dword::from(timeout), raw.as_mut_ptr(), count) }
    })
}

/// `SCardConnect`. Returns the card handle and the active protocol.
///
/// # Errors
///
/// The service's status code.
pub fn connect(
    context: Handle,
    reader: &CStr,
    share: u32,
    protocols: u32,
) -> Result<(Handle, u32), u32> {
    let reader = system_name(reader)?;
    let mut card = 0;
    let mut active = 0;
    // SAFETY: `reader` is NUL-terminated and both outputs are live locals.
    code(unsafe {
        open(
            context,
            reader.as_ptr(),
            Dword::from(share),
            Dword::from(protocols),
            &raw mut card,
            &raw mut active,
        )
    })?;
    #[allow(clippy::unnecessary_cast, clippy::cast_possible_truncation)]
    Ok((card, active as u32))
}

/// `SCardDisconnect`.
///
/// # Errors
///
/// The service's status code.
pub fn disconnect(card: Handle, disposition: u32) -> Result<(), u32> {
    // SAFETY: passes values only.
    code(unsafe { close(card, Dword::from(disposition)) })
}

/// `SCardReconnect`. Returns the active protocol.
///
/// # Errors
///
/// The service's status code.
pub fn reconnect(
    card: Handle,
    share: u32,
    protocols: u32,
    initialization: u32,
) -> Result<u32, u32> {
    let mut active = 0;
    // SAFETY: passes values and a live local for the protocol.
    code(unsafe {
        reopen(
            card,
            Dword::from(share),
            Dword::from(protocols),
            Dword::from(initialization),
            &raw mut active,
        )
    })?;
    Ok(narrow(active))
}

/// `SCardBeginTransaction`; blocks while another connection holds one.
///
/// # Errors
///
/// The service's status code.
pub fn begin_transaction(card: Handle) -> Result<(), u32> {
    // SAFETY: passes a handle by value.
    code(unsafe { begin(card) })
}

/// `SCardEndTransaction`.
///
/// # Errors
///
/// The service's status code.
pub fn end_transaction(card: Handle, disposition: u32) -> Result<(), u32> {
    // SAFETY: passes values only.
    code(unsafe { end(card, Dword::from(disposition)) })
}

/// The receive protocol structure of a `SCardTransmit`.
pub struct ReceivePci<'a> {
    /// `dwProtocol`, in and out.
    pub protocol: u32,
    /// Room for the octets that follow the structure.
    pub extra: &'a mut [u8],
    /// Set to the number of octets of `extra` the service says follow the structure.
    pub extra_length: usize,
}

/// A `SCARD_IO_REQUEST` followed by `extra`, held as `DWORD`s so it is aligned.
fn pci(protocol: u32, extra: &[u8]) -> Vec<Dword> {
    const WORD: usize = size_of::<Dword>();
    let header = size_of::<IoRequest>() / WORD;
    let mut words = vec![0; header + extra.len().div_ceil(WORD)];
    words[0] = Dword::from(protocol);
    words[1] = length(size_of::<IoRequest>() + extra.len());
    for (word, chunk) in words[header..].iter_mut().zip(extra.chunks(WORD)) {
        let mut bytes = [0; WORD];
        bytes[..chunk.len()].copy_from_slice(chunk);
        *word = Dword::from_ne_bytes(bytes);
    }
    words
}

/// `SCardTransmit` under `protocol` (the value `connect` returned), with `send_extra` after the
/// send structure. Writes the response into `receive` and returns its length.
///
/// # Errors
///
/// The service's status code.
pub fn transmit(
    card: Handle,
    protocol: u32,
    send_extra: &[u8],
    send: &[u8],
    receive_pci: Option<&mut ReceivePci<'_>>,
    receive: &mut [u8],
) -> Result<usize, u32> {
    let request = pci(protocol, send_extra);
    let mut answer = receive_pci
        .as_ref()
        .map(|wanted| pci(wanted.protocol, &vec![0; wanted.extra.len()]));
    let answer_pointer = answer.as_mut().map_or(ptr::null_mut(), |words| {
        words.as_mut_ptr().cast::<IoRequest>()
    });
    let mut received = length(receive.len());
    // SAFETY: `send` and `receive` are passed with their own lengths; `request` and `answer` are
    // live, `DWORD`-aligned buffers that begin with a `SCARD_IO_REQUEST` whose `cbPciLength` does
    // not exceed the buffer.
    code(unsafe {
        exchange(
            card,
            request.as_ptr().cast::<IoRequest>(),
            send.as_ptr(),
            length(send.len()),
            answer_pointer,
            receive.as_mut_ptr(),
            &raw mut received,
        )
    })?;
    if let (Some(wanted), Some(words)) = (receive_pci, answer) {
        let header = size_of::<IoRequest>();
        wanted.protocol = narrow(words[0]);
        wanted.extra_length = written(words[1], header + wanted.extra.len()).saturating_sub(header);
        let tail = words[header / size_of::<Dword>()..]
            .iter()
            .flat_map(|word| word.to_ne_bytes());
        for (to, from) in wanted.extra.iter_mut().zip(tail) {
            *to = from;
        }
    }
    Ok(written(received, receive.len()))
}

/// What `SCardStatus` wrote.
#[derive(Clone, Copy, Debug)]
pub struct Status {
    /// The length of the reader names, or the length needed when none were asked for.
    pub names_length: usize,
    /// `dwState`, in the system's own values.
    pub state: u32,
    /// `dwProtocol`, in the system's own values.
    pub protocol: u32,
    /// The length of the Answer-to-Reset.
    pub atr_length: usize,
}

/// `SCardStatus`: the reader's names as a multi-string (`None` asks only for their length), the
/// state, the protocol and the Answer-to-Reset.
///
/// # Errors
///
/// The service's status code, among them `SCARD_E_INSUFFICIENT_BUFFER` when `names` is too short.
pub fn status(card: Handle, names: Option<&mut [u8]>, atr: &mut [u8]) -> Result<Status, u32> {
    let asking = names.is_none();
    let mut state = 0;
    let mut protocol = 0;
    let mut atr_length = length(atr.len());
    let (result, names_length) = names_out(names, |pointer, size| {
        // SAFETY: `pointer` is null, with a zero length, or points at `size` writable characters;
        // `atr` is passed with its own length and the other outputs are live locals.
        code(unsafe {
            card_status(
                card,
                pointer,
                size,
                &raw mut state,
                &raw mut protocol,
                atr.as_mut_ptr(),
                &raw mut atr_length,
            )
        })
    });
    match result {
        // Asking with no buffer: some versions of the service call that too short.
        Err(INSUFFICIENT_BUFFER) if asking => {}
        other => other?,
    }
    Ok(Status {
        names_length,
        state: narrow(state),
        protocol: narrow(protocol),
        atr_length: written(atr_length, atr.len()),
    })
}

/// `SCardGetAttrib`: the value of attribute `id`. With `value` of `None` returns the length needed.
///
/// # Errors
///
/// The service's or the driver's status code.
pub fn get_attribute(card: Handle, id: u32, value: Option<&mut [u8]>) -> Result<usize, u32> {
    let capacity = value.as_ref().map(|value| value.len());
    let (pointer, mut size) = output::<u8>(value);
    // SAFETY: `pointer` is null, asking for the size, or points at `size` writable bytes.
    code(unsafe { attribute(card, Dword::from(id), pointer, &raw mut size) })?;
    let needed = usize::try_from(size).unwrap_or(usize::MAX);
    Ok(capacity.map_or(needed, |capacity| needed.min(capacity)))
}

/// `SCardSetAttrib`.
///
/// # Errors
///
/// The service's or the driver's status code.
pub fn set_attribute(card: Handle, id: u32, value: &[u8]) -> Result<(), u32> {
    // SAFETY: `value` is passed with its own length.
    code(unsafe { change_attribute(card, Dword::from(id), value.as_ptr(), length(value.len())) })
}

#[cfg(test)]
mod tests {
    use super::{Char, Dword, IoRequest, RawState, ReaderState, length, pci, with_states};

    /// The name a structure points to, up to its NUL.
    fn named(state: &RawState) -> Vec<Char> {
        (0..256)
            // SAFETY: the name is NUL-terminated and alive during the call that is reading it.
            .map(|at| unsafe { *state.name.add(at) })
            .take_while(|&unit| unit != 0)
            .collect()
    }

    #[test]
    fn each_call_is_given_the_names_and_what_it_wrote_comes_back() {
        let mut states = [
            ReaderState::new(c"one", 1),
            ReaderState::new(c"lecteur \u{e9}", 2),
        ];
        let result = with_states(&mut states, |raw| {
            #[cfg(windows)]
            let expected: Vec<Char> = "lecteur \u{e9}".encode_utf16().collect();
            #[cfg(not(windows))]
            let expected: Vec<Char> = c"lecteur \u{e9}"
                .to_bytes()
                .iter()
                .map(|&byte| Char::from_ne_bytes([byte]))
                .collect();
            assert_eq!(named(&raw[1]), expected);
            assert_eq!({ raw[1].current }, 2);
            raw[1].event = 0x22;
            raw[1].atr_length = 2;
            raw[1].atr[..2].copy_from_slice(&[0x3B, 0x80]);
            // A failure, after which the entries still say what was wrong with each.
            -1
        });
        assert_eq!(result, Err(u32::MAX));
        assert_eq!(states[1].event_state(), 0x22);
        assert_eq!(states[1].atr(), [0x3B, 0x80]);
        assert_eq!(states[1].current_state(), 2);
        assert_eq!(states[0].event_state(), 0);
        assert_eq!(states[0].name(), c"one");
    }

    #[cfg(windows)]
    #[test]
    fn a_reader_state_is_laid_out_as_the_header_has_it() {
        assert_eq!(
            std::mem::offset_of!(RawState, atr),
            2 * size_of::<usize>() + 12
        );
        assert_eq!(
            size_of::<RawState>(),
            if size_of::<usize>() == 8 { 64 } else { 56 }
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_reader_state_is_packed_as_the_header_has_it() {
        assert_eq!(
            std::mem::offset_of!(RawState, atr),
            2 * size_of::<usize>() + 12
        );
        assert_eq!(size_of::<RawState>(), 2 * size_of::<usize>() + 12 + 33);
    }

    #[cfg(windows)]
    #[test]
    fn a_name_that_is_not_utf_8_is_refused_before_the_call() {
        let mut states = [ReaderState::new(c"\xE9", 0)];
        let result = with_states(&mut states, |_| panic!("called"));
        assert_eq!(result, Err(super::INVALID_PARAMETER));
    }

    /// A service that writes `list`, or says how long it is.
    #[cfg(windows)]
    fn service(list: &str) -> impl FnOnce(*mut Char, *mut Dword) -> Result<(), u32> {
        let units: Vec<u16> = list.encode_utf16().collect();
        move |pointer, size| {
            // SAFETY: `size` is live, and `pointer`, when not null, has room for `*size` units.
            unsafe {
                if !pointer.is_null() {
                    if (*size as usize) < units.len() {
                        return Err(super::INSUFFICIENT_BUFFER);
                    }
                    std::ptr::copy_nonoverlapping(units.as_ptr(), pointer, units.len());
                }
                *size = length(units.len());
            }
            Ok(())
        }
    }

    /// Characters of three octets each, the most one unit can take.
    #[cfg(windows)]
    #[test]
    fn the_room_asked_for_holds_the_longest_names() {
        let list = "\u{65e5}\u{672c}\0\0";
        let (result, room) = super::names_out(None, service(list));
        assert_eq!(result, Ok(()));
        let mut names = vec![0xFF; room];
        let (result, written) = super::names_out(Some(&mut names), service(list));
        assert_eq!(result, Ok(()));
        assert_eq!(&names[..written], list.as_bytes());
        let (result, written) = super::names_out(Some(&mut [0; 3]), service(list));
        assert_eq!((result, written), (Err(super::INSUFFICIENT_BUFFER), 0));
    }

    #[test]
    fn no_length_is_the_request_to_allocate() {
        assert_eq!(length(usize::MAX), Dword::MAX - 1);
        assert_eq!(length(7), 7);
    }

    #[test]
    fn extra_octets_follow_the_structure_and_are_counted_exactly() {
        let header = size_of::<IoRequest>();
        let words = pci(2, &[1, 2, 3, 4, 5]);
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
        assert_eq!(words[0], 2);
        assert_eq!(words[1], Dword::try_from(header + 5).unwrap());
        assert_eq!(&bytes[header..header + 5], [1, 2, 3, 4, 5]);
        assert!(bytes.len() >= header + 5);
        assert_eq!(pci(1, &[]).len() * size_of::<Dword>(), header);
    }
}
