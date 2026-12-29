//! `pcsc-lite` exports none of the calls in `windows.rs`. Each has the same signature here and
//! returns its `SCARD_E_UNSUPPORTED_FEATURE`.

use std::ffi::CStr;

use crate::ffi::{AtrMask, Handle, ReaderState};

/// `SCARD_E_UNSUPPORTED_FEATURE` in `pcsclite.h`.
const UNSUPPORTED: u32 = 0x8010_001F;

macro_rules! unsupported {
    ($(fn $name:ident($($arg:ty),*) -> $result:ty;)*) => {
        $(
            /// Not in `pcsc-lite`.
            ///
            /// # Errors
            ///
            /// Always `SCARD_E_UNSUPPORTED_FEATURE`.
            pub fn $name($(_: $arg),*) -> Result<$result, u32> {
                Err(UNSUPPORTED)
            }
        )*
    };
}

unsupported! {
    fn introduce_reader_group(Handle, &CStr) -> ();
    fn forget_reader_group(Handle, &CStr) -> ();
    fn introduce_reader(Handle, &CStr, &CStr) -> ();
    fn forget_reader(Handle, &CStr) -> ();
    fn add_reader_to_group(Handle, &CStr, &CStr) -> ();
    fn remove_reader_from_group(Handle, &CStr, &CStr) -> ();
    fn locate_cards(Handle, &[u8], &mut [ReaderState<'_>]) -> ();
    fn locate_cards_by_atr(Handle, &[AtrMask], &mut [ReaderState<'_>]) -> ();
    fn state(Handle, &mut [u8]) -> (u32, u32, usize);
    fn transmit_count(Handle) -> u32;
    fn read_cache(Handle, [u8; 16], u32, &CStr, Option<&mut [u8]>) -> usize;
    fn write_cache(Handle, [u8; 16], u32, &CStr, &[u8]) -> ();
    fn reader_icon(Handle, &CStr, Option<&mut [u8]>) -> usize;
    fn device_type_id(Handle, &CStr) -> u32;
    fn wait_for_service(u32) -> ();
}
