//! Contexts: the calls that concern readers rather than one connection to a card.

use std::ffi::{CStr, CString};
use std::sync::Arc;
use std::time::Duration;
use std::vec::Vec;

use pcsckit_sys as sys;

use crate::buffer::read_sized;
use crate::names::{first, join, split};
use crate::{AtrMask, Card, Error, ProtocolMask, ReaderState, Scope, ShareMode};

/// The handle, released when the last clone and the last card connected through it are gone.
pub(crate) struct Handle(pub(crate) sys::Handle);

impl Drop for Handle {
    fn drop(&mut self) {
        // Nothing can be done about a failure here.
        let _ = sys::release_context(self.0);
    }
}

/// A connection to the PC/SC service (`SCardEstablishContext`).
///
/// Clones share one context, so that one thread can [`cancel`](Self::cancel) the wait another is
/// in. A [`Card`] connected through it keeps it alive.
///
/// **`pcsc-lite` runs the calls on one context one at a time**, `cancel` apart: while a thread is
/// in [`get_status_change`](Self::get_status_change), any other call on this context, or on a
/// [`Card`] connected through it, waits for that to end. Give a long wait a context of its own.
/// `WinSCard` answers the other calls at once.
///
/// A transaction waiting for another to end is not such a call: on `pcsc-lite` 2.3.3 the card that
/// holds the transaction goes on working, on the same context too.
#[derive(Clone)]
pub struct Context(pub(crate) Arc<Handle>);

impl Context {
    /// A context in `scope`.
    ///
    /// # Errors
    ///
    /// The service's error, for example [`Error::NO_SERVICE`].
    pub fn establish(scope: Scope) -> Result<Self, Error> {
        let handle = sys::establish_context(scope as u32).map_err(Error)?;
        Ok(Self(Arc::new(Handle(handle))))
    }

    fn handle(&self) -> sys::Handle {
        self.0.0
    }

    /// Whether the service still knows the context (`SCardIsValidContext`).
    ///
    /// # Errors
    ///
    /// The service's error, [`Error::INVALID_HANDLE`] when it does not.
    pub fn is_valid(&self) -> Result<(), Error> {
        sys::is_valid_context(self.handle()).map_err(Error)
    }

    /// Ends the [`get_status_change`](Self::get_status_change) calls outstanding on this context,
    /// which then return [`Error::CANCELLED`] (`SCardCancel`).
    ///
    /// On `pcsc-lite` a cancel that arrives before the wait has begun does nothing. A caller that
    /// must not miss one waits with a timeout and looks for its own request to stop in between.
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn cancel(&self) -> Result<(), Error> {
        sys::cancel(self.handle()).map_err(Error)
    }

    /// The names of the readers, empty when there are none (`SCardListReaders`).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn list_readers(&self) -> Result<Vec<CString>, Error> {
        self.list_readers_in(&[])
    }

    /// The names of the readers in any of `groups`, or all of them when `groups` is empty.
    /// `pcsc-lite` has one group and ignores the argument.
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn list_readers_in(&self, groups: &[&CStr]) -> Result<Vec<CString>, Error> {
        let wanted = (!groups.is_empty()).then(|| join(groups));
        list(read_sized(|names| {
            sys::list_readers(self.handle(), wanted.as_deref(), names)
        }))
    }

    /// The names of the reader groups (`SCardListReaderGroups`).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn list_reader_groups(&self) -> Result<Vec<CString>, Error> {
        list(read_sized(|names| {
            sys::list_reader_groups(self.handle(), names)
        }))
    }

    /// Waits until some reader's state differs from the one its entry holds, for at most
    /// `timeout`, or without limit when `None` (`SCardGetStatusChange`). Each entry's
    /// [`event_state`](ReaderState::event_state) then says what the reader is like now.
    ///
    /// The reader name `\\?PnP?\Notification` stands for readers arriving and leaving.
    ///
    /// # Errors
    ///
    /// The service's error, among them [`Error::TIMEOUT`] and [`Error::CANCELLED`].
    pub fn get_status_change(
        &self,
        timeout: Option<Duration>,
        readers: &mut [ReaderState<'_>],
    ) -> Result<(), Error> {
        sys::get_status_change(self.handle(), milliseconds(timeout), readers).map_err(Error)
    }

    /// Connects to `reader` through this context (`SCardConnect`).
    ///
    /// # Errors
    ///
    /// The service's error: no such reader, no card in it, or another application holding it
    /// exclusively.
    pub fn connect(
        &self,
        reader: &CStr,
        share: ShareMode,
        protocols: impl Into<ProtocolMask>,
    ) -> Result<Card, Error> {
        Card::open(self.clone(), reader, share, protocols.into())
    }

    /// Creates a reader group (`SCardIntroduceReaderGroup`). `WinSCard` only, as are the group and
    /// reader calls below: elsewhere they return [`Error::UNSUPPORTED_FEATURE`].
    ///
    /// # Errors
    ///
    /// The service's error; usually the caller needs administrator rights.
    pub fn introduce_reader_group(&self, group: &CStr) -> Result<(), Error> {
        sys::introduce_reader_group(self.handle(), group).map_err(Error)
    }

    /// Removes a reader group (`SCardForgetReaderGroup`).
    ///
    /// # Errors
    ///
    /// As [`introduce_reader_group`](Self::introduce_reader_group).
    pub fn forget_reader_group(&self, group: &CStr) -> Result<(), Error> {
        sys::forget_reader_group(self.handle(), group).map_err(Error)
    }

    /// Gives the device `device` the reader name `reader` (`SCardIntroduceReader`).
    ///
    /// # Errors
    ///
    /// As [`introduce_reader_group`](Self::introduce_reader_group).
    pub fn introduce_reader(&self, reader: &CStr, device: &CStr) -> Result<(), Error> {
        sys::introduce_reader(self.handle(), reader, device).map_err(Error)
    }

    /// Removes a reader name (`SCardForgetReader`).
    ///
    /// # Errors
    ///
    /// As [`introduce_reader_group`](Self::introduce_reader_group).
    pub fn forget_reader(&self, reader: &CStr) -> Result<(), Error> {
        sys::forget_reader(self.handle(), reader).map_err(Error)
    }

    /// Adds `reader` to `group` (`SCardAddReaderToGroup`).
    ///
    /// # Errors
    ///
    /// As [`introduce_reader_group`](Self::introduce_reader_group).
    pub fn add_reader_to_group(&self, reader: &CStr, group: &CStr) -> Result<(), Error> {
        sys::add_reader_to_group(self.handle(), reader, group).map_err(Error)
    }

    /// Takes `reader` out of `group` (`SCardRemoveReaderFromGroup`).
    ///
    /// # Errors
    ///
    /// As [`introduce_reader_group`](Self::introduce_reader_group).
    pub fn remove_reader_from_group(&self, reader: &CStr, group: &CStr) -> Result<(), Error> {
        sys::remove_reader_from_group(self.handle(), reader, group).map_err(Error)
    }

    /// The names of the card types in the smart card database whose ATR `atr` matches, or any
    /// when `None`, and that support every one of `interfaces` (`SCardListCards`, `WinSCard`
    /// only; PC/SC Part 5 §3.2.3.2, `ListCardTypes`). `atr` is at most 33 octets. A GUID here and
    /// below is its sixteen octets as they are in memory.
    ///
    /// # Errors
    ///
    /// The service's error, or [`Error::INVALID_PARAMETER`] for a longer `atr`.
    pub fn list_cards(
        &self,
        atr: Option<&[u8]>,
        interfaces: &[[u8; 16]],
    ) -> Result<Vec<CString>, Error> {
        list(read_sized(|names| {
            sys::list_cards(self.handle(), atr, interfaces, names)
        }))
    }

    /// The interfaces the card type `card` was introduced with (`SCardListInterfaces`, `WinSCard`
    /// only; PC/SC Part 5 §3.2.3.2).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn list_interfaces(&self, card: &CStr) -> Result<Vec<[u8; 16]>, Error> {
        read_sized(|interfaces| sys::list_interfaces(self.handle(), card, interfaces))
    }

    /// The primary service provider of the card type `card` (`SCardGetProviderId`, `WinSCard`
    /// only; PC/SC Part 5 §3.2.3.2).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn provider_id(&self, card: &CStr) -> Result<[u8; 16], Error> {
        sys::provider_id(self.handle(), card).map_err(Error)
    }

    /// The name of one of the providers of the card type `card`
    /// (`SCardGetCardTypeProviderName`, `WinSCard` only). `provider` is `SCARD_PROVIDER_PRIMARY`
    /// (1, the GUID as text), `..._CSP` (2) or `..._KSP` (3). `0x8000_0001`, which `winscard.h`
    /// does not name, is where Windows keeps a card type's card module.
    ///
    /// # Errors
    ///
    /// The service's error: for a card type it does not know, `Error(2)` (`ERROR_FILE_NOT_FOUND`)
    /// rather than [`Error::UNKNOWN_CARD`].
    pub fn card_type_provider_name(&self, card: &CStr, provider: u32) -> Result<CString, Error> {
        let name =
            read_sized(|name| sys::card_type_provider_name(self.handle(), card, provider, name))?;
        Ok(first(&name))
    }

    /// Names a provider of the card type `card` (`SCardSetCardTypeProviderName`, `WinSCard`
    /// only), with `provider` as in [`card_type_provider_name`](Self::card_type_provider_name).
    /// This changes the smart card database.
    ///
    /// # Errors
    ///
    /// The service's error; usually the caller needs rights over the database.
    pub fn set_card_type_provider_name(
        &self,
        card: &CStr,
        provider: u32,
        name: &CStr,
    ) -> Result<(), Error> {
        sys::set_card_type_provider_name(self.handle(), card, provider, name).map_err(Error)
    }

    /// Adds the card type `card`, recognised by the Answer-to-Reset `atr`, to the smart card
    /// database (`SCardIntroduceCardType`, `WinSCard` only; PC/SC Part 5 §3.2.2.2).
    ///
    /// # Errors
    ///
    /// As [`set_card_type_provider_name`](Self::set_card_type_provider_name).
    pub fn introduce_card_type(
        &self,
        card: &CStr,
        atr: &AtrMask,
        primary_provider: Option<[u8; 16]>,
        interfaces: &[[u8; 16]],
    ) -> Result<(), Error> {
        sys::introduce_card_type(self.handle(), card, atr, primary_provider, interfaces)
            .map_err(Error)
    }

    /// Removes the card type `card` from the smart card database (`SCardForgetCardType`,
    /// `WinSCard` only; PC/SC Part 5 §3.2.2.2).
    ///
    /// # Errors
    ///
    /// As [`set_card_type_provider_name`](Self::set_card_type_provider_name).
    pub fn forget_card_type(&self, card: &CStr) -> Result<(), Error> {
        sys::forget_card_type(self.handle(), card).map_err(Error)
    }

    /// The device instance identifier of the device behind `reader`
    /// (`SCardGetReaderDeviceInstanceId`, `WinSCard` only).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn reader_device_instance_id(&self, reader: &CStr) -> Result<CString, Error> {
        let instance =
            read_sized(|instance| sys::reader_device_instance_id(self.handle(), reader, instance))?;
        Ok(first(&instance))
    }

    /// The names of the readers of the device with the instance identifier `instance`
    /// (`SCardListReadersWithDeviceInstanceId`, `WinSCard` only).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn list_readers_with_device_instance_id(
        &self,
        instance: &CStr,
    ) -> Result<Vec<CString>, Error> {
        list(read_sized(|names| {
            sys::list_readers_with_device_instance_id(self.handle(), instance, names)
        }))
    }

    /// Sets [`ReaderState::ATRMATCH`] in the entries of `readers` whose card is one of those
    /// named in `cards` (`SCardLocateCards`, `WinSCard` only).
    ///
    /// # Errors
    ///
    /// The service's error, for example [`Error::UNKNOWN_CARD`].
    pub fn locate_cards(
        &self,
        cards: &[&CStr],
        readers: &mut [ReaderState<'_>],
    ) -> Result<(), Error> {
        sys::locate_cards(self.handle(), &join(cards), readers).map_err(Error)
    }

    /// [`locate_cards`](Self::locate_cards) by Answer-to-Reset (`SCardLocateCardsByATR`).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn locate_cards_by_atr(
        &self,
        masks: &[AtrMask],
        readers: &mut [ReaderState<'_>],
    ) -> Result<(), Error> {
        sys::locate_cards_by_atr(self.handle(), masks, readers).map_err(Error)
    }

    /// The entry `name` the smart card cache holds for the card `card`, if it is as fresh as
    /// `freshness` (`SCardReadCache`, `WinSCard` only). `card` is the GUID's sixteen octets as
    /// they are in memory.
    ///
    /// # Errors
    ///
    /// The service's error, for example [`Error::CACHE_ITEM_NOT_FOUND`].
    pub fn read_cache(
        &self,
        card: [u8; 16],
        freshness: u32,
        name: &CStr,
    ) -> Result<Vec<u8>, Error> {
        read_sized(|data| sys::read_cache(self.handle(), card, freshness, name, data))
    }

    /// Stores an entry [`read_cache`](Self::read_cache) returns (`SCardWriteCache`).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn write_cache(
        &self,
        card: [u8; 16],
        freshness: u32,
        name: &CStr,
        data: &[u8],
    ) -> Result<(), Error> {
        sys::write_cache(self.handle(), card, freshness, name, data).map_err(Error)
    }

    /// The icon of `reader` (`SCardGetReaderIcon`, `WinSCard` only).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn reader_icon(&self, reader: &CStr) -> Result<Vec<u8>, Error> {
        read_sized(|buffer| sys::reader_icon(self.handle(), reader, buffer))
    }

    /// What kind of device `reader` is (`SCardGetDeviceTypeId`, `WinSCard` only).
    ///
    /// # Errors
    ///
    /// The service's error.
    pub fn device_type_id(&self, reader: &CStr) -> Result<u32, Error> {
        sys::device_type_id(self.handle(), reader).map_err(Error)
    }
}

/// Waits for the smart card service to be running, for at most `timeout`, or without limit when
/// `None` (`SCardAccessStartedEvent`, `WinSCard` only: elsewhere
/// [`Error::UNSUPPORTED_FEATURE`]).
///
/// # Errors
///
/// [`Error::TIMEOUT`], or [`Error::NO_SERVICE`] when the event cannot be waited on.
pub fn wait_for_service(timeout: Option<Duration>) -> Result<(), Error> {
    sys::wait_for_service(milliseconds(timeout)).map_err(Error)
}

/// The names of the readers the PC/SC service knows, empty when there are none.
///
/// Each name can be passed back to [`Card::connect`]. On Windows they are UTF-8; on Linux they are
/// the service's own bytes, so use `CStr::to_string_lossy` to show one.
///
/// # Errors
///
/// The service's error, for example [`Error::NO_SERVICE`].
pub fn list_readers() -> Result<Vec<CString>, Error> {
    Context::establish(Scope::User)?.list_readers()
}

/// A multi-string read, where the service's "no readers" is an empty list.
fn list(read: Result<Vec<u8>, Error>) -> Result<Vec<CString>, Error> {
    match read {
        Ok(names) => Ok(split(&names)),
        Err(Error::NO_READERS_AVAILABLE) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// `timeout` as `dwTimeout`, where `0xFFFF_FFFF` (`INFINITE`) is for ever. A longer wait than
/// that can hold is the longest finite one, and part of a millisecond counts as one.
fn milliseconds(timeout: Option<Duration>) -> u32 {
    let Some(timeout) = timeout else {
        return u32::MAX;
    };
    let whole = timeout.as_nanos().div_ceil(1_000_000);
    u32::try_from(whole).unwrap_or(u32::MAX).min(u32::MAX - 1)
}

#[cfg(test)]
mod tests {
    use super::milliseconds;
    use std::time::Duration;

    #[test]
    fn only_no_timeout_is_for_ever() {
        assert_eq!(milliseconds(None), u32::MAX);
        assert_eq!(milliseconds(Some(Duration::ZERO)), 0);
        assert_eq!(milliseconds(Some(Duration::from_micros(1))), 1);
        assert_eq!(milliseconds(Some(Duration::from_secs(2))), 2000);
        assert_eq!(milliseconds(Some(Duration::MAX)), u32::MAX - 1);
    }
}
