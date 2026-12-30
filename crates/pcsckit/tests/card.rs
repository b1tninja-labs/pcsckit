//! Against a running PC/SC service and a real or virtual PIV card. Ignored by default.
//!
//! Set `PCSCKIT_READER` to the name of the reader, then
//! `cargo test -p pcsckit --test card -- --ignored --test-threads=1`. With `PCSCKIT_TEST_PIN` set
//! to the PIN of a **test card**, the disposition test also verifies it; a wrong value uses up a
//! try.

use std::ffi::CString;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use pcsckit::{Card, Disposition, Error, PinChange, PinEntry, list_readers};

/// SELECT of the PIV application (SP 800-73-5 Part 2).
const SELECT: [u8; 17] = [0, 0xA4, 4, 0, 11, 0xA0, 0, 0, 3, 8, 0, 0, 0x10, 0, 1, 0, 0];

fn reader() -> CString {
    let wanted = std::env::var("PCSCKIT_READER").expect("PCSCKIT_READER is not set");
    list_readers()
        .expect("the PC/SC service")
        .into_iter()
        .find(|name| name.to_string_lossy() == wanted)
        .unwrap_or_else(|| panic!("no reader named {wanted}"))
}

/// The status word that ends `response`.
fn status(response: &[u8]) -> u16 {
    let tail = &response[response.len() - 2..];
    u16::from_be_bytes([tail[0], tail[1]])
}

/// One command's status word.
fn run(card: &mut Card, command: &[u8]) -> u16 {
    let mut response = [0; 258];
    let length = card.transmit(command, &mut response).expect("transmit");
    status(&response[..length])
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a PIV card"]
fn a_command_and_its_response_cross_inside_and_outside_a_transaction() {
    let mut card = Card::connect(&reader()).expect("connect");
    assert_eq!(card.atr().expect("atr").first().copied(), Some(0x3B));

    let mut held = card.transaction().expect("transaction");
    let mut response = [0; 258];
    let length = held.transmit(&SELECT, &mut response).expect("transmit");
    // The application property template, tag 61, then 9000.
    assert_eq!(response[0], 0x61);
    assert_eq!(status(&response[..length]), 0x9000);
    held.end(Disposition::LeaveCard).expect("end");

    assert_eq!(run(&mut card, &SELECT), 0x9000);
}

/// The transport resolves nothing: a `61xx` reaches the caller. The card must hold a certificate
/// for slot 9A of more than 256 bytes.
#[test]
#[ignore = "needs a PC/SC service, a reader and a PIV card with a 9A certificate"]
fn more_data_is_reported_to_the_caller() {
    let mut card = Card::connect(&reader()).expect("connect");
    let mut held = card.transaction().expect("transaction");
    let mut response = [0; 258];
    held.transmit(&SELECT, &mut response).expect("select");
    let get = [0, 0xCB, 0x3F, 0xFF, 5, 0x5C, 3, 0x5F, 0xC1, 0x05, 0];
    let length = held.transmit(&get, &mut response).expect("get data");
    assert_eq!(length, 258);
    assert_eq!(response[256], 0x61);
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn a_transaction_keeps_another_connection_waiting() {
    let name = reader();
    let mut card = Card::connect(&name).expect("connect");
    let held = card.transaction().expect("transaction");

    let (done, waiting) = mpsc::channel();
    let other = thread::spawn(move || {
        let mut second = Card::connect(&name).expect("second connect");
        drop(second.transaction().expect("second transaction"));
        done.send(()).unwrap();
    });
    assert!(
        waiting.recv_timeout(Duration::from_secs(2)).is_err(),
        "the second transaction started while the first was held"
    );
    drop(held);
    waiting
        .recv_timeout(Duration::from_secs(10))
        .expect("the second transaction never started");
    other.join().unwrap();
}

/// `disconnect(LeaveCard)` keeps a verified PIN; dropping the connection resets the card.
#[test]
#[ignore = "needs a test PIV card and PCSCKIT_TEST_PIN"]
fn leaving_the_card_keeps_the_pin_and_dropping_resets_it() {
    let Ok(pin) = std::env::var("PCSCKIT_TEST_PIN") else {
        return;
    };
    let name = reader();
    let mut verify = vec![0, 0x20, 0, 0x80, 8];
    verify.extend(pin.as_bytes());
    verify.resize(13, 0xFF);
    let ask = [0, 0x20, 0, 0x80];

    let mut card = Card::connect(&name).expect("connect");
    assert_eq!(run(&mut card, &SELECT), 0x9000);
    assert_eq!(run(&mut card, &verify), 0x9000);
    card.disconnect(Disposition::LeaveCard).expect("disconnect");

    let mut card = Card::connect(&name).expect("connect");
    assert_eq!(run(&mut card, &ask), 0x9000, "LeaveCard lost the PIN");
    drop(card);

    let mut card = Card::connect(&name).expect("connect");
    assert_eq!(run(&mut card, &SELECT), 0x9000);
    assert_eq!(
        run(&mut card, &ask) & 0xFFF0,
        0x63C0,
        "drop did not reset the card"
    );
}

/// For a reader with no keypad, such as a virtual one: the feature list is asked for and nothing is sent
/// to the card.
#[test]
#[ignore = "needs a PC/SC service and a card in a reader without a keypad"]
fn a_reader_without_a_keypad_says_so() {
    let mut card = Card::connect(&reader()).expect("connect");
    let mut held = card.transaction().expect("transaction");
    let mut response = [0; 258];
    let verify = [0, 0x20, 0, 0x80, 8, 255, 255, 255, 255, 255, 255, 255, 255];
    let entry = PinEntry::ascii(6, 8, 8);
    assert_eq!(
        held.verify_on_reader(&entry, &verify, &mut response),
        Ok(None)
    );
    let mut change = vec![0, 0x24, 0, 0x80, 16];
    change.resize(21, 0xFF);
    assert_eq!(
        held.change_pin_on_reader(&PinChange::ascii(6, 8, 8), &change, &mut response),
        Ok(None)
    );
    let length = held.transmit(&SELECT, &mut response).expect("select");
    assert_eq!(status(&response[..length]), 0x9000);
    held.end(Disposition::LeaveCard).expect("end");
    assert_eq!(card.pin_properties(), Ok(None));
    assert_eq!(card.reader_properties(), Ok(None));
}

#[test]
#[ignore = "needs a PC/SC service"]
fn a_reader_that_is_not_there_is_an_error() {
    let name = CString::new("no such reader").unwrap();
    assert!(matches!(Card::connect(&name), Err(Error::UNKNOWN_READER)));
}
