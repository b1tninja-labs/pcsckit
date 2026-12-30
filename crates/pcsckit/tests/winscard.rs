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

/// Reads the card type database, which Windows ships with entries in, and changes nothing.
#[test]
#[ignore = "needs the Windows smart card service"]
fn the_card_types_are_listed_with_their_interfaces_and_providers() {
    let context = context();
    let cards = context.list_cards(None, &[]).expect("cards");
    assert_ne!(cards.len(), 0);
    let (mut with_interfaces, mut with_provider, mut named) = (0, 0, 0);
    for card in &cards {
        let interfaces = context.list_interfaces(card).expect("interfaces");
        if !interfaces.is_empty() {
            with_interfaces += 1;
            // A card type is among those with all of its interfaces.
            let found = context.list_cards(None, &interfaces).expect("by interface");
            assert!(found.contains(card), "{card:?}");
        }
        with_provider += usize::from(context.provider_id(card).is_ok());
        // Primary, CSP, KSP and card module.
        for provider in [1, 2, 3, 0x8000_0001] {
            if let Ok(name) = context.card_type_provider_name(card, provider) {
                assert!(!name.is_empty());
                named += 1;
            }
        }
    }
    println!(
        "{} card types, {with_interfaces} with interfaces, {with_provider} with a primary provider, {named} provider names",
        cards.len()
    );
    // The ATR Windows 11 has for this card type, so the filter keeps it and drops others.
    let atr = [
        0x3B, 0x8C, 0x80, 0x01, 0x59, 0x75, 0x62, 0x69, 0x6B, 0x65, 0x79, 0x4E, 0x45, 0x4F, 0x72,
        0x33, 0x58,
    ];
    let matching = context.list_cards(Some(&atr), &[]).expect("by ATR");
    assert!(
        matching
            .iter()
            .any(|card| card.as_c_str() == c"PIVKey Yubikey Neo (58)"),
        "{matching:?}"
    );
    assert!(matching.len() < cards.len(), "{matching:?}");
    // An interface nobody has.
    let none = context.list_cards(None, &[*b"pcsckit-no-guid!"]);
    assert_eq!(none, Ok(vec![]));
    assert_eq!(
        context.list_cards(Some(&[0x3B; 34]), &[]),
        Err(Error(0x8010_0004))
    );
}

#[test]
#[ignore = "needs the Windows smart card service"]
fn an_unknown_card_type_has_no_interfaces_or_providers() {
    let context = context();
    let name = c"pcsckit no such card";
    assert_eq!(context.list_interfaces(name), Err(Error::UNKNOWN_CARD));
    assert_eq!(context.provider_id(name), Err(Error::UNKNOWN_CARD));
    // This call alone answers with `ERROR_FILE_NOT_FOUND`.
    assert_eq!(context.card_type_provider_name(name, 2), Err(Error(2)));
}

#[test]
#[ignore = "needs the Windows smart card service"]
fn a_reader_that_is_not_there_has_no_device_instance() {
    let context = context();
    assert_eq!(
        context.reader_device_instance_id(c"pcsckit no such reader"),
        Err(Error::UNKNOWN_READER)
    );
    assert_eq!(
        context.list_readers_with_device_instance_id(c"ROOT\\PCSCKIT\\NONE"),
        Ok(vec![])
    );
}
