//! The calls only `WinSCard` has: reader and group management, the card type database, card search,
//! the smart card cache and reader properties. `pcsc-lite` exports none of them.
//!
//! `winscard.h` also declares `SCardCancelTransaction`, which `winscard.dll` does not export.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};
use std::ptr;

use crate::ffi::{
    AtrMask, Dword, Handle, INVALID_PARAMETER, Long, RawState, ReaderState, code, length,
    names_out, narrow, output, system_list, system_name, with_states, written,
};

/// A `UUID`: 16 octets, aligned as the `DWORD` it starts with.
#[repr(C, align(4))]
#[derive(Clone, Copy)]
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
    #[link_name = "SCardListCardsW"]
    fn cards(
        context: Handle,
        atr: *const u8,
        interfaces: *const Uuid,
        interface_count: Dword,
        names: *mut u16,
        length: *mut Dword,
    ) -> Long;
    #[link_name = "SCardListInterfacesW"]
    fn interfaces_of(
        context: Handle,
        card: *const u16,
        interfaces: *mut Uuid,
        count: *mut Dword,
    ) -> Long;
    #[link_name = "SCardGetProviderIdW"]
    fn primary_provider(context: Handle, card: *const u16, id: *mut Uuid) -> Long;
    #[link_name = "SCardGetCardTypeProviderNameW"]
    fn provider_name(
        context: Handle,
        card: *const u16,
        provider: Dword,
        name: *mut u16,
        length: *mut Dword,
    ) -> Long;
    #[link_name = "SCardSetCardTypeProviderNameW"]
    fn set_provider_name(
        context: Handle,
        card: *const u16,
        provider: Dword,
        name: *const u16,
    ) -> Long;
    #[link_name = "SCardIntroduceCardTypeW"]
    fn introduce_card(
        context: Handle,
        card: *const u16,
        primary: *const Uuid,
        interfaces: *const Uuid,
        interface_count: Dword,
        atr: *const u8,
        mask: *const u8,
        atr_length: Dword,
    ) -> Long;
    #[link_name = "SCardForgetCardTypeW"]
    fn forget_card(context: Handle, card: *const u16) -> Long;
    #[link_name = "SCardGetReaderDeviceInstanceIdW"]
    fn instance_of(
        context: Handle,
        reader: *const u16,
        instance: *mut u16,
        length: *mut Dword,
    ) -> Long;
    #[link_name = "SCardListReadersWithDeviceInstanceIdW"]
    fn readers_of(
        context: Handle,
        instance: *const u16,
        names: *mut u16,
        length: *mut Dword,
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

/// Room for the Answer-to-Reset `SCardListCards` is given. It takes no length, so the service
/// reads as far as the octets themselves say: after at most [`LONGEST_ATR`] given ones the zeros
/// end the chain of interface bytes within four octets, and at most fifteen historical ones follow.
const ATR_ROOM: usize = 64;

/// The longest Answer-to-Reset ISO/IEC 7816-3 allows.
const LONGEST_ATR: usize = 33;

/// `atr` followed by zeros.
fn padded(atr: &[u8]) -> Result<[u8; ATR_ROOM], u32> {
    if atr.len() > LONGEST_ATR {
        return Err(INVALID_PARAMETER);
    }
    let mut room = [0; ATR_ROOM];
    room[..atr.len()].copy_from_slice(atr);
    Ok(room)
}

/// `guids` aligned as the system's `GUID` is.
fn uuids(guids: &[[u8; 16]]) -> Vec<Uuid> {
    guids.iter().copied().map(Uuid).collect()
}

/// The pointer to `guids`, null when there are none.
fn uuids_pointer(guids: &[Uuid]) -> *const Uuid {
    if guids.is_empty() {
        ptr::null()
    } else {
        guids.as_ptr()
    }
}

/// `SCardListCards`: the card types that match `atr` (any when `None`) and support every one of
/// `interfaces`, as a multi-string with the buffer convention of
/// [`list_readers`](crate::list_readers).
///
/// # Errors
///
/// The service's status code, or `SCARD_E_INVALID_PARAMETER` when `atr` is longer than 33 octets.
pub fn list_cards(
    context: Handle,
    atr: Option<&[u8]>,
    interfaces: &[[u8; 16]],
    names: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let atr = atr.map(padded).transpose()?;
    let atr = atr.as_ref().map_or(ptr::null(), |room| room.as_ptr());
    let interfaces = uuids(interfaces);
    let (result, length) = names_out(names, |pointer, size| {
        // SAFETY: `atr` is null or a padded copy, alive here (see `ATR_ROOM`); `interfaces` is
        // passed with its own length; `pointer` is null or points at `size` writable characters.
        code(unsafe {
            cards(
                context,
                atr,
                uuids_pointer(&interfaces),
                length(interfaces.len()),
                pointer,
                size,
            )
        })
    });
    result.map(|()| length)
}

/// `SCardListInterfaces`: writes the interfaces of the card type `card` and returns their number.
/// With `interfaces` of `None` returns the number there are.
///
/// # Errors
///
/// The service's status code.
pub fn list_interfaces(
    context: Handle,
    card: &CStr,
    interfaces: Option<&mut [[u8; 16]]>,
) -> Result<usize, u32> {
    let card = system_name(card)?;
    let mut guids = vec![Uuid([0; 16]); interfaces.as_ref().map_or(0, |out| out.len())];
    let mut count = length(guids.len());
    let pointer = match interfaces {
        Some(_) => guids.as_mut_ptr(),
        None => ptr::null_mut(),
    };
    // SAFETY: `card` is NUL-terminated; `pointer` is null or points at `count` GUIDs.
    code(unsafe { interfaces_of(context, card.as_ptr(), pointer, &raw mut count) })?;
    let Some(interfaces) = interfaces else {
        return Ok(usize::try_from(count).unwrap_or(usize::MAX));
    };
    let count = written(count, interfaces.len());
    for (to, from) in interfaces.iter_mut().zip(&guids[..count]) {
        *to = from.0;
    }
    Ok(count)
}

/// `SCardGetProviderId`: the GUID of the primary service provider of the card type `card`.
///
/// # Errors
///
/// The service's status code.
pub fn provider_id(context: Handle, card: &CStr) -> Result<[u8; 16], u32> {
    let card = system_name(card)?;
    let mut id = Uuid([0; 16]);
    // SAFETY: `card` is NUL-terminated and `id` is a live local of the size of a `GUID`.
    code(unsafe { primary_provider(context, card.as_ptr(), &raw mut id) })?;
    Ok(id.0)
}

/// `SCardGetCardTypeProviderName`: the name of the provider of kind `provider` of the card type
/// `card`, with its NUL, with the buffer convention of [`list_readers`](crate::list_readers).
///
/// # Errors
///
/// The service's status code.
pub fn card_type_provider_name(
    context: Handle,
    card: &CStr,
    provider: u32,
    name: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let card = system_name(card)?;
    let (result, length) = names_out(name, |pointer, size| {
        // SAFETY: `card` is NUL-terminated; `pointer` is null or points at `size` writable
        // characters.
        code(unsafe { provider_name(context, card.as_ptr(), provider, pointer, size) })
    });
    result.map(|()| length)
}

/// `SCardSetCardTypeProviderName`.
///
/// # Errors
///
/// The service's status code.
pub fn set_card_type_provider_name(
    context: Handle,
    card: &CStr,
    provider: u32,
    name: &CStr,
) -> Result<(), u32> {
    let (card, name) = (system_name(card)?, system_name(name)?);
    // SAFETY: both strings are NUL-terminated.
    code(unsafe { set_provider_name(context, card.as_ptr(), provider, name.as_ptr()) })
}

/// `SCardIntroduceCardType`.
///
/// # Errors
///
/// The service's status code.
pub fn introduce_card_type(
    context: Handle,
    card: &CStr,
    atr: &AtrMask,
    primary: Option<[u8; 16]>,
    interfaces: &[[u8; 16]],
) -> Result<(), u32> {
    let card = system_name(card)?;
    let primary = primary.map(Uuid);
    let primary = primary.as_ref().map_or(ptr::null(), ptr::from_ref);
    let interfaces = uuids(interfaces);
    let (atr, mask) = atr.parts();
    // SAFETY: `card` is NUL-terminated; `primary` is null or a live GUID; `interfaces` is passed
    // with its own length; `atr` and `mask` are both of the length given.
    code(unsafe {
        introduce_card(
            context,
            card.as_ptr(),
            primary,
            uuids_pointer(&interfaces),
            length(interfaces.len()),
            atr.as_ptr(),
            mask.as_ptr(),
            length(atr.len()),
        )
    })
}

/// `SCardForgetCardType`.
///
/// # Errors
///
/// The service's status code.
pub fn forget_card_type(context: Handle, card: &CStr) -> Result<(), u32> {
    let card = system_name(card)?;
    // SAFETY: `card` is NUL-terminated.
    code(unsafe { forget_card(context, card.as_ptr()) })
}

/// `SCardGetReaderDeviceInstanceId`: the device instance identifier of `reader`, with its NUL,
/// with the buffer convention of [`list_readers`](crate::list_readers).
///
/// # Errors
///
/// The service's status code.
pub fn reader_device_instance_id(
    context: Handle,
    reader: &CStr,
    instance: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let reader = system_name(reader)?;
    let (result, length) = names_out(instance, |pointer, size| {
        // SAFETY: `reader` is NUL-terminated; `pointer` is null or points at `size` writable
        // characters.
        code(unsafe { instance_of(context, reader.as_ptr(), pointer, size) })
    });
    result.map(|()| length)
}

/// `SCardListReadersWithDeviceInstanceId`: the readers of the device `instance`, as a
/// multi-string with the buffer convention of [`list_readers`](crate::list_readers).
///
/// # Errors
///
/// The service's status code.
pub fn list_readers_with_device_instance_id(
    context: Handle,
    instance: &CStr,
    names: Option<&mut [u8]>,
) -> Result<usize, u32> {
    let instance = system_name(instance)?;
    let (result, length) = names_out(names, |pointer, size| {
        // SAFETY: `instance` is NUL-terminated; `pointer` is null or points at `size` writable
        // characters.
        code(unsafe { readers_of(context, instance.as_ptr(), pointer, size) })
    });
    result.map(|()| length)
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

#[cfg(test)]
mod tests {
    use super::{ATR_ROOM, LONGEST_ATR, padded};
    use crate::ffi::INVALID_PARAMETER;

    #[test]
    fn an_answer_to_reset_is_given_with_zeros_after_it() {
        let room = padded(&[0xF0; LONGEST_ATR]).unwrap();
        assert_eq!(room[..LONGEST_ATR], [0xF0; LONGEST_ATR]);
        assert_eq!(room[LONGEST_ATR..], [0; ATR_ROOM - LONGEST_ATR]);
        assert_eq!(padded(&[0; LONGEST_ATR + 1]), Err(INVALID_PARAMETER));
    }
}
