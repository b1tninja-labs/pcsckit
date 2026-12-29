//! The ten system PC/SC functions `pcsckit` calls, behind safe signatures.
//!
//! Windows links `winscard.dll`; Linux links `pcsc-lite`'s `libpcsclite`. Other targets are not
//! supported and fail to compile.
//!
//! The declarations follow `winscard.h` and `winsmcrd.h` of the Windows SDK 10.0.26100.0, and
//! `winscard.h`, `pcsclite.h` and `wintypes.h` of pcsc-lite's development package. The meaning of
//! the calls is that of the PC/SC Workgroup specification, Part 5 §3.2.5.2.
//!
//! Every function returns the service's status code as an unsigned 32-bit value: zero is success.

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("pcsckit supports Windows and Linux; no other system's header has been read");

mod ffi;

pub use ffi::{
    Handle, begin_transaction, connect, control, control_code, disconnect, end_transaction,
    establish_context, list_readers, release_context, status, transmit,
};
