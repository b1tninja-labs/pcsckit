//! The only `unsafe` in the workspace is in this module. Each block passes pointers that come from a live reference
//! or slice, with the length taken from that same slice.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_void};
use std::ptr;

/// `LONG`, `DWORD` and the handle types: 32-bit values and pointer-sized handles on Windows, C
/// `long` on Linux (`wintypes.h`, `pcsclite.h`).
#[cfg(windows)]
mod types {
    /// `LONG`.
    pub type Long = i32;
    /// `DWORD`.
    pub type Dword = u32;
    /// `SCARDCONTEXT` and `SCARDHANDLE`.
    pub type Handle = usize;
}
#[cfg(not(windows))]
mod types {
    /// `LONG`.
    pub type Long = std::ffi::c_long;
    /// `DWORD`.
    pub type Dword = std::ffi::c_ulong;
    /// `SCARDCONTEXT` and `SCARDHANDLE`.
    pub type Handle = std::ffi::c_long;
}

pub use types::Handle;
use types::{Dword, Long};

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
        #[link(name = "pcsclite")]
        unsafe extern "C" {
            $(#[link_name = $other] fn $name($($arg: $ty),*) -> Long;)*
        }
    };
}

system! {
    fn establish = "SCardEstablishContext" / "SCardEstablishContext"
        (scope: Dword, first: *const c_void, second: *const c_void, context: *mut Handle);
    fn release = "SCardReleaseContext" / "SCardReleaseContext" (context: Handle);
    fn readers = "SCardListReadersA" / "SCardListReaders"
        (context: Handle, groups: *const c_char, names: *mut c_char, length: *mut Dword);
    fn open = "SCardConnectA" / "SCardConnect"
        (context: Handle, reader: *const c_char, share: Dword, protocols: Dword,
         card: *mut Handle, active: *mut Dword);
    fn close = "SCardDisconnect" / "SCardDisconnect" (card: Handle, disposition: Dword);
    fn begin = "SCardBeginTransaction" / "SCardBeginTransaction" (card: Handle);
    fn end = "SCardEndTransaction" / "SCardEndTransaction" (card: Handle, disposition: Dword);
    fn exchange = "SCardTransmit" / "SCardTransmit"
        (card: Handle, send_pci: *const IoRequest, send: *const u8, send_length: Dword,
         receive_pci: *mut IoRequest, receive: *mut u8, receive_length: *mut Dword);
    fn card_status = "SCardStatusA" / "SCardStatus"
        (card: Handle, names: *mut c_char, names_length: *mut Dword, state: *mut Dword,
         protocol: *mut Dword, atr: *mut u8, atr_length: *mut Dword);
    fn command = "SCardControl" / "SCardControl"
        (card: Handle, code: Dword, send: *const c_void, send_length: Dword,
         receive: *mut c_void, receive_length: Dword, returned: *mut Dword);
}

/// `SCARD_CTL_CODE`: the control code of function `function`. On Windows it is
/// `CTL_CODE(FILE_DEVICE_SMARTCARD, function, METHOD_BUFFERED, FILE_ANY_ACCESS)` (`winsmcrd.h`,
/// `winioctl.h`); `pcsc-lite` adds the function to `0x42000000` (`reader.h`).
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
fn code(status: Long) -> Result<(), u32> {
    match status as u32 {
        0 => Ok(()),
        other => Err(other),
    }
}

/// A slice length as a `DWORD`; a longer slice is offered as the largest `DWORD`.
fn length(bytes: usize) -> Dword {
    Dword::try_from(bytes).unwrap_or(Dword::MAX)
}

/// `SCardEstablishContext` in user scope (`SCARD_SCOPE_USER`, 0).
///
/// # Errors
///
/// The service's status code.
pub fn establish_context() -> Result<Handle, u32> {
    let mut context = 0;
    // SAFETY: the two reserved pointers are null and `context` is a live local.
    code(unsafe { establish(0, ptr::null(), ptr::null(), &raw mut context) })?;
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

/// `SCardListReaders` for every group. With `names` of `None` returns the length needed; otherwise
/// fills `names` with NUL-terminated names ending in an empty one, and returns the length written.
///
/// # Errors
///
/// The service's status code.
pub fn list_readers(context: Handle, names: Option<&mut [u8]>) -> Result<usize, u32> {
    let (pointer, mut size) = match names {
        Some(names) => (names.as_mut_ptr().cast::<c_char>(), length(names.len())),
        None => (ptr::null_mut(), 0),
    };
    // SAFETY: `pointer` is null, asking for the size, or points at `size` writable bytes.
    code(unsafe { readers(context, ptr::null(), pointer, &raw mut size) })?;
    Ok(usize::try_from(size).unwrap_or(usize::MAX))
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

/// `SCardTransmit` under `protocol` (the value `connect` returned). Writes the response into
/// `receive` and returns its length.
///
/// # Errors
///
/// The service's status code.
pub fn transmit(
    card: Handle,
    protocol: u32,
    send: &[u8],
    receive: &mut [u8],
) -> Result<usize, u32> {
    let pci = IoRequest {
        protocol: Dword::from(protocol),
        #[allow(clippy::cast_possible_truncation)]
        length: size_of::<IoRequest>() as Dword,
    };
    let mut received = length(receive.len());
    // SAFETY: `send` and `receive` are passed with their own lengths, `pci` is a live
    // `SCARD_IO_REQUEST`, and no receive protocol structure is asked for.
    code(unsafe {
        exchange(
            card,
            &raw const pci,
            send.as_ptr(),
            length(send.len()),
            ptr::null_mut(),
            receive.as_mut_ptr(),
            &raw mut received,
        )
    })?;
    Ok(usize::try_from(received)
        .unwrap_or(usize::MAX)
        .min(receive.len()))
}

/// `SCardStatus`, for the Answer-to-Reset only: writes it into `atr` and returns its length.
///
/// # Errors
///
/// The service's status code.
pub fn status(card: Handle, atr: &mut [u8]) -> Result<usize, u32> {
    let mut names_length = 0;
    let mut state = 0;
    let mut protocol = 0;
    let mut atr_length = length(atr.len());
    // SAFETY: the reader name is not asked for (null, with a zero length); `atr` is passed with its
    // own length and the other outputs are live locals.
    code(unsafe {
        card_status(
            card,
            ptr::null_mut(),
            &raw mut names_length,
            &raw mut state,
            &raw mut protocol,
            atr.as_mut_ptr(),
            &raw mut atr_length,
        )
    })?;
    Ok(usize::try_from(atr_length)
        .unwrap_or(usize::MAX)
        .min(atr.len()))
}
