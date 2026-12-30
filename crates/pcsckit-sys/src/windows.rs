//! The calls only `WinSCard` has: reader and group management, card search, the smart card cache
//! and reader properties. `pcsc-lite` exports none of them.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};

use crate::ffi::{
    AtrMask, Dword, Handle, Long, RawState, ReaderState, code, length, narrow, output, system_list,
    system_name, with_states, written,
};

/// A `UUID`: 16 octets, aligned as the `DWORD` it starts with.
#[repr(C, align(4))]
struct Uuid([u8; 16]);

#[link(name = "winscard")]
unsafe extern "system" {
    #[link_name = "SCardIntroduceReaderGroupW"]
    fn introduce_group(context: Handle, group: *const u16) -> Long;
    #[link_name = "SCardForgetReaderGroupW"]
    fn forget_group(context: Handle, group: *const u16) -> Long;
    #[link_name = "SCardIntroduceReaderW"]
    fn introduce(context: Handle, reader: *const u16, device: *const u16) -> Long;
    #[link_name = "SCardForgetReaderW"]
    fn forget(context: Handle, reader: *const u16) -> Long;
    #[link_name = "SCardAddReaderToGroupW"]
    fn add_to_group(context: Handle, reader: *const u16, group: *const u16) -> Long;
    #[link_name = "SCardRemoveReaderFromGroupW"]
    fn remove_from_group(context: Handle, reader: *const u16, group: *const u16) -> Long;
    #[link_name = "SCardLocateCardsW"]
    fn locate(context: Handle, cards: *const u16, states: *mut RawState, count: Dword) -> Long;
    #[link_name = "SCardLocateCardsByATRW"]
    fn locate_by_atr(
        context: Handle,
        masks: *const AtrMask,
        mask_count: Dword,
        states: *mut RawState,
        count: Dword,
    ) -> Long;
    #[link_name = "SCardState"]
    fn card_state(
        card: Handle,
        state: *mut Dword,
        protocol: *mut Dword,
        atr: *mut u8,
        atr_length: *mut Dword,
    ) -> Long;
    #[link_name = "SCardGetTransmitCount"]
    fn count_transmits(card: Handle, count: *mut Dword) -> Long;
    #[link_name = "SCardReadCacheW"]
    fn read(
        context: Handle,
        card: *mut Uuid,
        freshness: Dword,
        name: *mut u16,
        data: *mut u8,
        length: *mut Dword,
    ) -> Long;
    #[link_name = "SCardWriteCacheW"]
    fn write(
        context: Handle,
        card: *mut Uuid,
        freshness: Dword,
        name: *mut u16,
        data: *const u8,
        length: Dword,
    ) -> Long;
    #[link_name = "SCardGetReaderIconW"]
    fn icon(context: Handle, reader: *const u16, icon: *mut u8, length: *mut Dword) -> Long;
    #[link_name = "SCardGetDeviceTypeIdW"]
    fn device_type(context: Handle, reader: *const u16, id: *mut Dword) -> Long;
    #[link_name = "SCardAccessStartedEvent"]
    fn started_event() -> *mut c_void;
    #[link_name = "SCardReleaseStartedEvent"]
    fn release_started_event();
}

#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "WaitForSingleObject"]
    fn wait(handle: *mut c_void, milliseconds: u32) -> u32;
}

/// `SCardIntroduceReaderGroup`.
///
/// # Errors
///
/// The service's status code.
pub fn introduce_reader_group(context: Handle, group: &CStr) -> Result<(), u32> {
    let group = system_name(group)?;
    // SAFETY: `group` is NUL-terminated.
    code(unsafe { introduce_group(context, group.as_ptr()) })
}

/// `SCardForgetReaderGroup`.
///
/// # Errors
///
/// The service's status code.
pub fn forget_reader_group(context: Handle, group: &CStr) -> Result<(), u32> {
    let group = system_name(group)?;
    // SAFETY: `group` is NUL-terminated.
    code(unsafe { forget_group(context, group.as_ptr()) })
}

/// `SCardIntroduceReader`.
///
/// # Errors
///
/// The service's status code.
pub fn introduce_reader(context: Handle, reader: &CStr, device: &CStr) -> Result<(), u32> {
    let (reader, device) = (system_name(reader)?, system_name(device)?);
    // SAFETY: both strings are NUL-terminated.
    code(unsafe { introduce(context, reader.as_ptr(), device.as_ptr()) })
}

/// `SCardForgetReader`.
///
/// # Errors
///
/// The service's status code.
pub fn forget_reader(context: Handle, reader: &CStr) -> Result<(), u32> {
    let reader = system_name(reader)?;
    // SAFETY: `reader` is NUL-terminated.
    code(unsafe { forget(context, reader.as_ptr()) })
}

/// `SCardAddReaderToGroup`.
///
/// # Errors
///
/// The service's status code.
pub fn add_reader_to_group(context: Handle, reader: &CStr, group: &CStr) -> Result<(), u32> {
    let (reader, group) = (system_name(reader)?, system_name(group)?);
    // SAFETY: both strings are NUL-terminated.
    code(unsafe { add_to_group(context, reader.as_ptr(), group.as_ptr()) })
}

/// `SCardRemoveReaderFromGroup`.
///
/// # Errors
///
/// The service's status code.
pub fn remove_reader_from_group(context: Handle, reader: &CStr, group: &CStr) -> Result<(), u32> {
    let (reader, group) = (system_name(reader)?, system_name(group)?);
    // SAFETY: both strings are NUL-terminated.
    code(unsafe { remove_from_group(context, reader.as_ptr(), group.as_ptr()) })
}

/// `SCardLocateCards` for the card names in the multi-string `cards`.
///
/// # Errors
///
/// The service's status code, or `SCARD_E_INVALID_PARAMETER` when `cards` does not end in two
/// NULs.
pub fn locate_cards(
    context: Handle,
    cards: &[u8],
    states: &mut [ReaderState<'_>],
) -> Result<(), u32> {
    let cards = system_list(cards)?;
    with_states(states, |raw| {
        let count = length(raw.len());
        // SAFETY: `cards` ends in two NULs and `raw` holds `count` structures.
        unsafe { locate(context, cards.as_ptr(), raw.as_mut_ptr(), count) }
    })
}

/// `SCardLocateCardsByATR`.
///
/// # Errors
///
/// The service's status code.
pub fn locate_cards_by_atr(
    context: Handle,
    masks: &[AtrMask],
    states: &mut [ReaderState<'_>],
) -> Result<(), u32> {
    let mask_count = length(masks.len());
    with_states(states, |raw| {
        let count = length(raw.len());
        // SAFETY: both slices are passed with their own lengths; the masks are input only.
        unsafe { locate_by_atr(context, masks.as_ptr(), mask_count, raw.as_mut_ptr(), count) }
    })
}

/// `SCardState`: writes the Answer-to-Reset into `atr` and returns the state, the protocol and the
/// length written.
///
/// # Errors
///
/// The service's status code.
pub fn state(card: Handle, atr: &mut [u8]) -> Result<(u32, u32, usize), u32> {
    let mut state = 0;
    let mut protocol = 0;
    let mut atr_length = length(atr.len());
    // SAFETY: `atr` is passed with its own length and the other outputs are live locals.
    code(unsafe {
        card_state(
            card,
            &raw mut state,
            &raw mut protocol,
            atr.as_mut_ptr(),
            &raw mut atr_length,
        )
    })?;
    Ok((
        narrow(state),
        narrow(protocol),
        written(atr_length, atr.len()),
    ))
}

/// `SCardGetTransmitCount`.
///
/// # Errors
///
/// The service's status code.
pub fn transmit_count(card: Handle) -> Result<u32, u32> {
    let mut count = 0;
    // SAFETY: `count` is a live local.
    code(unsafe { count_transmits(card, &raw mut count) })?;
    Ok(narrow(count))
}

/// `SCardReadCache`: the entry `name` of the card `card`, as old as `freshness`. With `data` of
/// `None` returns the length needed.
///
/// # Errors
///
/// The service's status code, among them `SCARD_W_CACHE_ITEM_NOT_FOUND` and `..._STALE`.
pub fn read_cache(
    context: Handle,
    card: [u8; 16],
    freshness: u32,
    name: &CStr,
    data: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let mut card = Uuid(card);
    let mut name = system_name(name)?;
    let capacity = data.as_ref().map(|data| data.len());
    let (pointer, mut size) = output::<u8>(data);
    // SAFETY: `card` and `name` are live copies; `pointer` is null or points at `size` bytes.
    code(unsafe {
        read(
            context,
            &raw mut card,
            Dword::from(freshness),
            name.as_mut_ptr(),
            pointer,
            &raw mut size,
        )
    })?;
    let needed = usize::try_from(size).unwrap_or(usize::MAX);
    Ok(capacity.map_or(needed, |capacity| needed.min(capacity)))
}

/// `SCardWriteCache`.
///
/// # Errors
///
/// The service's status code.
pub fn write_cache(
    context: Handle,
    card: [u8; 16],
    freshness: u32,
    name: &CStr,
    data: &[u8],
) -> Result<(), u32> {
    let mut card = Uuid(card);
    let mut name = system_name(name)?;
    // SAFETY: `card` and `name` are live copies and `data` is passed with its own length.
    code(unsafe {
        write(
            context,
            &raw mut card,
            Dword::from(freshness),
            name.as_mut_ptr(),
            data.as_ptr(),
            length(data.len()),
        )
    })
}

/// `SCardGetReaderIcon`. With `buffer` of `None` returns the length needed.
///
/// # Errors
///
/// The service's status code.
pub fn reader_icon(
    context: Handle,
    reader: &CStr,
    buffer: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let reader = system_name(reader)?;
    let capacity = buffer.as_ref().map(|buffer| buffer.len());
    let (pointer, mut size) = output::<u8>(buffer);
    // SAFETY: `reader` is NUL-terminated; `pointer` is null or points at `size` bytes.
    code(unsafe { icon(context, reader.as_ptr(), pointer, &raw mut size) })?;
    let needed = usize::try_from(size).unwrap_or(usize::MAX);
    Ok(capacity.map_or(needed, |capacity| needed.min(capacity)))
}

/// `SCardGetDeviceTypeId`.
///
/// # Errors
///
/// The service's status code.
pub fn device_type_id(context: Handle, reader: &CStr) -> Result<u32, u32> {
    let reader = system_name(reader)?;
    let mut id = 0;
    // SAFETY: `reader` is NUL-terminated and `id` is a live local.
    code(unsafe { device_type(context, reader.as_ptr(), &raw mut id) })?;
    Ok(narrow(id))
}

/// Waits up to `milliseconds` for the event `SCardAccessStartedEvent` gives, which is signalled
/// while the smart card service runs.
///
/// # Errors
///
/// `SCARD_E_TIMEOUT` when it is not signalled in time, `SCARD_E_NO_SERVICE` when there is no event
/// or the wait fails.
pub fn wait_for_service(milliseconds: u32) -> Result<(), u32> {
    // SAFETY: takes no argument.
    let event = unsafe { started_event() };
    if event.is_null() {
        return Err(0x8010_001D);
    }
    // SAFETY: `event` is the handle just given, released only below.
    let outcome = unsafe { wait(event, milliseconds) };
    // SAFETY: pairs the successful `SCardAccessStartedEvent` above.
    unsafe { release_started_event() };
    match outcome {
        0 => Ok(()),
        // `WAIT_TIMEOUT`.
        0x102 => Err(0x8010_000A),
        _ => Err(0x8010_001D),
    }
}
