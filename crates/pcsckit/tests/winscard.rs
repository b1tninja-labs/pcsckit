//! The calls only `WinSCard` has, against the running service. They connect to no card and need no
//! reader. Ignored by default.
#![cfg(windows)]

use std::time::Duration;

use pcsckit::{AtrMask, Context, Error, ReaderState, Scope, wait_for_service};

fn context() -> Context {
    Context::establish(Scope::User).expect("the smart card service")
}

#[test]
#[ignore = "needs the Windows smart card service"]
fn the_cache_gives_back_what_was_written_while_it_is_fresh() {
    // Starts the service if it is stopped, which the wait below relies on.
    let context = context();
    assert_eq!(wait_for_service(Some(Duration::from_secs(10))), Ok(()));
    // A card identifier no card has: this process's number among fixed octets.
    let mut card = *b"pcsckit-test\0\0\0\0";
    card[12..].copy_from_slice(&std::process::id().to_le_bytes());
    let name = c"pcsckit-test-entry";
    assert_eq!(
        context.read_cache(card, 1, name),
        Err(Error::CACHE_ITEM_NOT_FOUND)
    );
    context
        .write_cache(card, 1, name, b"twelve bytes")
        .expect("write");
    assert_eq!(
        context.read_cache(card, 1, name).expect("read"),
        b"twelve bytes"
    );
    assert_eq!(
        context.read_cache(card, 2, name),
        Err(Error::CACHE_ITEM_STALE)
    );
}

/// The lookup name is one of the strings that cross as UTF-16.
#[test]
#[ignore = "needs the Windows smart card service"]
fn a_name_outside_ascii_crosses_as_utf_16() {
    let context = context();
    assert_eq!(wait_for_service(Some(Duration::from_secs(10))), Ok(()));
    let mut card = *b"pcsckit-wide\0\0\0\0";
    card[12..].copy_from_slice(&std::process::id().to_le_bytes());
    // Two, three and four octets of UTF-8 each.
    let name = c"pcsckit-\u{e9}-\u{65e5}-\u{1f0a1}";
    context.write_cache(card, 1, name, b"wide").expect("write");
    assert_eq!(context.read_cache(card, 1, name).expect("read"), b"wide");
    // Another name, though a conversion that lost what is outside ASCII would call it the same.
    assert_eq!(
        context.read_cache(card, 1, c"pcsckit-\u{e8}-\u{672c}-\u{1f0a2}"),
        Err(Error::CACHE_ITEM_NOT_FOUND)
    );
    // The `A` functions take any octets; the conversion to UTF-16 does not.
    assert_eq!(
        context.read_cache(card, 1, c"pcsckit-\xE9"),
        Err(Error(0x8010_0004))
    );
}

#[test]
#[ignore = "needs the Windows smart card service"]
fn a_card_name_nobody_introduced_is_unknown() {
    let context = context();
    let mut readers = [ReaderState::new(
        c"pcsckit no such reader",
        ReaderState::UNAWARE,
    )];
    assert_eq!(
        context.locate_cards(&[c"pcsckit no such card"], &mut readers),
        Err(Error::UNKNOWN_CARD)
    );
    // By ATR the entry itself says what is wrong with the reader.
    let mask = AtrMask::new(&[0x3B], &[0xFF]).expect("mask");
    let outcome = context.locate_cards_by_atr(&[mask], &mut readers);
    assert_eq!(outcome, Err(Error::UNKNOWN_READER));
}

#[test]
#[ignore = "needs the Windows smart card service"]
fn a_reader_that_is_not_there_has_no_device_or_icon() {
    let context = context();
    let name = c"pcsckit no such reader";
    assert_eq!(context.device_type_id(name), Err(Error::UNKNOWN_READER));
    assert_eq!(context.reader_icon(name), Err(Error::UNKNOWN_READER));
}
