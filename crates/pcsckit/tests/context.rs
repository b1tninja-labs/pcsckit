//! The calls a program relaying PC/SC needs, against a running service and a card. Ignored by
//! default.
//!
//! Set `PCSCKIT_READER` as for `card.rs`. These were written against `pcsc-lite` with vsmartcard's
//! `vpcd`: run them one at a time.

use std::ffi::{CStr, CString};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use pcsckit::{
    Card, Context, Disposition, Error, Pci, ProtocolMask, Protocols, ReaderState, Scope, ShareMode,
    control_code,
};

/// SELECT of the PIV application (SP 800-73-5 Part 2).
const SELECT: [u8; 17] = [0, 0xA4, 4, 0, 11, 0xA0, 0, 0, 3, 8, 0, 0, 0x10, 0, 1, 0, 0];

/// `TAG_IFD_ATR` (`ifdhandler.h`), the attribute `vpcd` gives the Answer-to-Reset under. It does not
/// know `SCARD_ATTR_ATR_STRING`.
const IFD_ATR: u32 = 0x0303;

fn context() -> Context {
    Context::establish(Scope::User).expect("the PC/SC service")
}

fn reader(context: &Context) -> CString {
    let wanted = std::env::var("PCSCKIT_READER").expect("PCSCKIT_READER is not set");
    context
        .list_readers()
        .expect("list readers")
        .into_iter()
        .find(|name| name.to_string_lossy() == wanted)
        .unwrap_or_else(|| panic!("no reader named {wanted}"))
}

fn select(card: &mut Card) -> Result<u16, Error> {
    let mut response = [0; 258];
    let length = card.transmit(&SELECT, &mut response)?;
    Ok(u16::from_be_bytes([
        response[length - 2],
        response[length - 1],
    ]))
}

#[test]
#[ignore = "needs a PC/SC service"]
fn a_context_is_valid_and_lists_its_groups() {
    let context = context();
    assert_eq!(context.is_valid(), Ok(()));
    let groups = context.list_reader_groups().expect("groups");
    assert_ne!(groups.len(), 0);
    let all = context.list_readers().expect("readers");
    let groups: Vec<&CStr> = groups.iter().map(CString::as_c_str).collect();
    assert_eq!(context.list_readers_in(&groups).expect("readers"), all);
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn a_status_change_reports_the_card_and_then_times_out() {
    let context = context();
    let name = reader(&context);
    let mut states = [ReaderState::new(&name, ReaderState::UNAWARE)];
    context
        .get_status_change(Some(Duration::from_secs(5)), &mut states)
        .expect("first report");
    let [state] = &mut states;
    let event = state.event_state();
    assert_ne!(event & ReaderState::CHANGED, 0, "{event:#X}");
    assert_ne!(event & ReaderState::PRESENT, 0, "{event:#X}");
    assert_eq!(state.name(), name.as_c_str());
    let card = context
        .connect(&name, ShareMode::Shared, Protocols::Any)
        .expect("connect");
    assert_eq!(state.atr(), card.atr().expect("atr"));
    card.disconnect(Disposition::LeaveCard).expect("disconnect");

    // Telling the service what we know, it has nothing to add until the time is up.
    let mut states = [ReaderState::new(&name, ReaderState::UNAWARE)];
    context
        .get_status_change(Some(Duration::ZERO), &mut states)
        .expect("a fresh report");
    let now = states[0].event_state() & !ReaderState::CHANGED;
    states[0].set_current_state(now);
    let started = Instant::now();
    assert_eq!(
        context.get_status_change(Some(Duration::from_millis(500)), &mut states),
        Err(Error::TIMEOUT)
    );
    assert!(started.elapsed() >= Duration::from_millis(400));
}

#[test]
#[ignore = "needs a PC/SC service"]
fn cancel_ends_a_wait_in_another_thread() {
    let context = context();
    let waiting = context.clone();
    let (done, result) = mpsc::channel();
    let thread = thread::spawn(move || {
        let pnp = c"\\\\?PnP?\\Notification";
        let mut states = [ReaderState::new(pnp, ReaderState::UNAWARE)];
        waiting
            .get_status_change(Some(Duration::ZERO), &mut states)
            .ok();
        let now = states[0].event_state() & !ReaderState::CHANGED;
        states[0].set_current_state(now);
        done.send(waiting.get_status_change(None, &mut states))
            .unwrap();
    });
    // A cancel that arrives before the wait starts is lost, so it is repeated.
    let started = Instant::now();
    let outcome = loop {
        context.cancel().expect("cancel");
        if let Ok(outcome) = result.recv_timeout(Duration::from_millis(100)) {
            break outcome;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "never ended");
    };
    assert_eq!(outcome, Err(Error::CANCELLED));
    thread.join().unwrap();
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn status_and_attributes_agree_with_the_answer_to_reset() {
    let context = context();
    let name = reader(&context);
    let card = context
        .connect(&name, ShareMode::Shared, Protocols::Any)
        .expect("connect");
    let status = card.status().expect("status");
    assert_eq!(status.reader_names, [name]);
    assert_eq!(status.protocol, card.active_protocol());
    assert_eq!(status.protocol, ProtocolMask::T1);
    assert_ne!(status.state, 0);
    assert_eq!(status.atr, card.atr().expect("atr"));
    assert_ne!(status.atr.len(), 0);
    assert_eq!(card.attribute(IFD_ATR).expect("attribute"), status.atr);
    assert_eq!(card.attribute(0x0007_FFFF), Err(Error::UNSUPPORTED_FEATURE));
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn reconnect_recovers_a_connection_another_one_reset() {
    let context = context();
    let name = reader(&context);
    let mut card = context
        .connect(&name, ShareMode::Shared, Protocols::Any)
        .expect("connect");
    let other = context
        .connect(&name, ShareMode::Shared, Protocols::Any)
        .expect("second connect");
    other
        .disconnect(Disposition::ResetCard)
        .expect("disconnect with a reset");
    assert_eq!(select(&mut card), Err(Error::RESET_CARD));
    let protocol = card
        .reconnect(ShareMode::Shared, Protocols::Any, Disposition::LeaveCard)
        .expect("reconnect");
    assert_eq!(protocol, ProtocolMask::T1);
    assert_eq!(select(&mut card), Ok(0x9000));
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn a_transaction_begun_by_hand_holds_until_ended() {
    let context = context();
    let name = reader(&context);
    let mut card = context
        .connect(&name, ShareMode::Shared, Protocols::Any)
        .expect("connect");
    assert_eq!(
        card.end_transaction(Disposition::LeaveCard),
        Err(Error::NOT_TRANSACTED)
    );
    card.begin_transaction().expect("begin");

    let (done, waiting) = mpsc::channel();
    let second = name.clone();
    let other = thread::spawn(move || {
        let mut card = Card::connect(&second).expect("second connect");
        card.begin_transaction().expect("second begin");
        done.send(()).unwrap();
        card.end_transaction(Disposition::LeaveCard)
            .expect("second end");
    });
    assert!(
        waiting.recv_timeout(Duration::from_secs(2)).is_err(),
        "the second transaction started while the first was held"
    );
    card.end_transaction(Disposition::LeaveCard).expect("end");
    waiting
        .recv_timeout(Duration::from_secs(10))
        .expect("the second transaction never started");
    other.join().unwrap();
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn a_command_crosses_with_the_callers_protocol_structures() {
    let context = context();
    let name = reader(&context);
    let mut card = context
        .connect(&name, ShareMode::Shared, Protocols::Any)
        .expect("connect");
    let send = Pci {
        protocol: card.active_protocol(),
        extra: vec![1, 2, 3],
    };
    let mut receive = Pci {
        protocol: ProtocolMask::UNDEFINED,
        extra: vec![0xEE; 5],
    };
    let mut response = [0; 258];
    let length = card
        .transmit_with(&send, &SELECT, Some(&mut receive), &mut response)
        .expect("transmit");
    assert_eq!(response[0], 0x61);
    assert_eq!(&response[length - 2..length], [0x90, 0]);
    // `pcsc-lite` 2.3.3 writes 1, not the 2 of T=1, here, and hands the length back as offered.
    assert_eq!(receive.protocol, ProtocolMask(1));
    assert_eq!(receive.extra, [0; 5]);
    // The structure given is the one sent: under the protocol not in use the service refuses.
    let other = Pci {
        protocol: ProtocolMask::T0,
        extra: Vec::new(),
    };
    assert_eq!(
        card.transmit_with(&other, &SELECT, None, &mut response),
        Err(Error::PROTO_MISMATCH)
    );
    let length = card
        .transmit_with(&send, &SELECT, None, &mut response)
        .expect("transmit without a receive structure");
    assert_eq!(&response[length - 2..length], [0x90, 0]);
}

#[test]
#[ignore = "needs a PC/SC service and a reader without a keypad"]
fn a_direct_connection_controls_the_reader() {
    let context = context();
    let name = reader(&context);
    let mut card = context
        .connect(&name, ShareMode::Direct, ProtocolMask::UNDEFINED)
        .expect("direct connect");
    // `GET_FEATURE_REQUEST` (PC/SC Part 10 §2.2): `vpcd` has no features.
    let mut features = [0; 256];
    let outcome = card.control(control_code(3400), &[], &mut features);
    assert!(matches!(outcome, Ok(0) | Err(_)), "{outcome:?}");
}

/// What `Context` warns of. `WinSCard` does not do this.
#[cfg(not(windows))]
#[test]
#[ignore = "needs pcsc-lite"]
fn a_wait_holds_up_other_calls_on_its_context_and_no_other() {
    let context = context();
    let waiting = context.clone();
    let thread = thread::spawn(move || {
        let pnp = c"\\\\?PnP?\\Notification";
        let mut states = [ReaderState::new(pnp, ReaderState::UNAWARE)];
        waiting
            .get_status_change(Some(Duration::ZERO), &mut states)
            .ok();
        let now = states[0].event_state() & !ReaderState::CHANGED;
        states[0].set_current_state(now);
        waiting.get_status_change(Some(Duration::from_secs(6)), &mut states)
    });
    thread::sleep(Duration::from_secs(1));

    let started = Instant::now();
    self::context().list_readers().expect("another context");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "another context"
    );
    context.list_readers().expect("the same context");
    assert!(
        started.elapsed() > Duration::from_secs(1),
        "the same context"
    );
    assert_eq!(thread.join().unwrap(), Err(Error::TIMEOUT));
}

#[cfg(not(windows))]
#[test]
#[ignore = "needs a PC/SC service and a card"]
fn the_calls_pcsc_lite_lacks_say_so() {
    let context = context();
    let unsupported = Error::UNSUPPORTED_FEATURE;
    assert_eq!(context.introduce_reader_group(c"g"), Err(unsupported));
    assert_eq!(context.locate_cards(&[c"card"], &mut []), Err(unsupported));
    assert_eq!(context.read_cache([0; 16], 0, c"name"), Err(unsupported));
    assert_eq!(context.reader_icon(c"reader"), Err(unsupported));
    assert_eq!(context.device_type_id(c"reader"), Err(unsupported));
    assert_eq!(context.forget_reader_group(c"g"), Err(unsupported));
    assert_eq!(context.introduce_reader(c"r", c"d"), Err(unsupported));
    assert_eq!(context.forget_reader(c"r"), Err(unsupported));
    assert_eq!(context.add_reader_to_group(c"r", c"g"), Err(unsupported));
    assert_eq!(
        context.remove_reader_from_group(c"r", c"g"),
        Err(unsupported)
    );
    assert_eq!(context.locate_cards_by_atr(&[], &mut []), Err(unsupported));
    let mask = pcsckit::AtrMask::new(&[0x3B], &[0xFF]).expect("mask");
    assert_eq!(context.list_cards(None, &[]), Err(unsupported));
    assert_eq!(context.list_interfaces(c"card"), Err(unsupported));
    assert_eq!(context.provider_id(c"card"), Err(unsupported));
    assert_eq!(
        context.card_type_provider_name(c"card", 2),
        Err(unsupported)
    );
    assert_eq!(
        context.set_card_type_provider_name(c"card", 2, c"p"),
        Err(unsupported)
    );
    assert_eq!(
        context.introduce_card_type(c"card", &mask, None, &[]),
        Err(unsupported)
    );
    assert_eq!(context.forget_card_type(c"card"), Err(unsupported));
    assert_eq!(context.reader_device_instance_id(c"r"), Err(unsupported));
    assert_eq!(
        context.list_readers_with_device_instance_id(c"d"),
        Err(unsupported)
    );
    assert_eq!(
        context.write_cache([0; 16], 0, c"name", &[]),
        Err(unsupported)
    );
    let card = context
        .connect(&reader(&context), ShareMode::Shared, Protocols::Any)
        .expect("connect");
    assert_eq!(card.state(), Err(unsupported));
    assert_eq!(card.transmit_count(), Err(unsupported));
    assert_eq!(pcsckit::wait_for_service(None), Err(unsupported));
}

#[test]
#[ignore = "needs a PC/SC service, a reader and a card"]
fn a_second_transaction_on_one_context_does_not_stop_the_first() {
    let context = context();
    let name = reader(&context);
    let connect = || {
        context
            .connect(&name, ShareMode::Shared, Protocols::Any)
            .expect("connect")
    };
    let (mut first, mut second) = (connect(), connect());
    let (holding, held) = mpsc::channel();
    let (go, gone) = mpsc::channel();
    let (finished, finish) = mpsc::channel();
    // Threads that are not joined here: one that never returns fails the test instead of hanging it.
    thread::spawn(move || {
        first.begin_transaction().expect("first transaction");
        holding.send(()).unwrap();
        gone.recv().unwrap();
        let status = select(&mut first);
        let ended = first.end_transaction(Disposition::LeaveCard);
        // The card goes back too: dropping it would reset it under the waiter.
        finished.send((status, ended, first)).unwrap();
    });
    held.recv().unwrap();
    let waiter = thread::spawn(move || {
        second.begin_transaction()?;
        second.end_transaction(Disposition::LeaveCard)
    });
    thread::sleep(Duration::from_secs(1));
    assert!(!waiter.is_finished(), "the second did not wait");
    go.send(()).unwrap();
    let (status, ended, _first) = finish
        .recv_timeout(Duration::from_secs(10))
        .expect("the first transaction is stuck behind the second");
    assert_eq!((status, ended), (Ok(0x9000), Ok(())));
    assert_eq!(waiter.join().unwrap(), Ok(()));
}
