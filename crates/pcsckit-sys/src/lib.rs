//! The system PC/SC functions `pcsckit` calls, behind safe signatures.
//!
//! Windows links `winscard.dll`, Linux `pcsc-lite`'s `libpcsclite` and macOS the `PCSC` framework.
//! Other targets are not supported and fail to compile. The calls Windows alone has return
//! `SCARD_E_UNSUPPORTED_FEATURE` on the other two.
//!
//! The declarations follow `winscard.h` and `winsmcrd.h` of the Windows SDK 10.0.26100.0, and
//! `winscard.h`, `pcsclite.h` and `wintypes.h` of pcsc-lite's development package and of the
//! macOS SDK 26.5. The meaning of
//! the calls is that of the PC/SC Workgroup specification, Part 5 §3.2.5.
//!
//! Names are bytes on both systems. On Windows they are UTF-8 and the `W` functions are called; a
//! name that is not UTF-8 is `SCARD_E_INVALID_PARAMETER`, and an unpaired surrogate from the system
//! becomes U+FFFD.
//!
//! Every function returns the service's status code as an unsigned 32-bit value: zero is success.

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
compile_error!("pcsckit supports Windows, Linux and macOS; no other system's header has been read");

mod ffi;
#[cfg(not(windows))]
#[path = "other.rs"]
mod system_only;
#[cfg(windows)]
#[path = "windows.rs"]
mod system_only;
#[cfg(any(windows, test))]
mod wide;

pub use ffi::{
    AtrMask, Handle, ReaderState, ReceivePci, STATE_ATR_SIZE, Status, begin_transaction, cancel,
    connect, control, control_code, disconnect, end_transaction, establish_context, get_attribute,
    get_status_change, is_valid_context, list_reader_groups, list_readers, reconnect,
    release_context, set_attribute, status, transmit,
};
pub use system_only::{
    add_reader_to_group, card_type_provider_name, device_type_id, forget_card_type, forget_reader,
    forget_reader_group, introduce_card_type, introduce_reader, introduce_reader_group, list_cards,
    list_interfaces, list_readers_with_device_instance_id, locate_cards, locate_cards_by_atr,
    provider_id, read_cache, reader_device_instance_id, reader_icon, remove_reader_from_group,
    set_card_type_provider_name, state, transmit_count, wait_for_service, write_cache,
};
