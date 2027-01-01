//! `pcsckit`: the readers and cards of this system from a command line. Built with the `cli` feature.

use std::collections::HashMap;
use std::ffi::{CString, OsString};
use std::io::{self, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use pcsckit::{Card, Context, Disposition, Error, ReaderState, Scope};

const USAGE: &str = "usage: pcsckit <command>
  readers                    list the readers and whether each has a card
  atr <reader>               print the card's Answer-to-Reset
  send <reader> <hex>...     send command APDUs on one connection and print each response
  watch                      report cards and readers as they come and go, until interrupted
Octets are hexadecimal, with or without spaces or colons between them. `send` sends exactly what it is given: it does
not chain or fetch the rest of a long response.";

/// The longest response APDU: 65536 octets of data and the status word (ISO/IEC 7816-4).
const RESPONSE: usize = 65538;

#[derive(Debug, PartialEq)]
enum Command {
    Readers,
    Atr(CString),
    Send(CString, Vec<Vec<u8>>),
    Watch,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let command = args.next().ok_or("no command")?;
    let command = match command.to_str() {
        Some("readers") => Command::Readers,
        Some("watch") => Command::Watch,
        Some("atr") => Command::Atr(reader(args.next())?),
        Some("send") => {
            let name = reader(args.next())?;
            let commands = args
                .by_ref()
                .map(|text| octets(&text))
                .collect::<Result<Vec<_>, _>>()?;
            if commands.is_empty() {
                return Err("nothing to send".into());
            }
            Command::Send(name, commands)
        }
        _ => return Err(format!("unknown command {}", command.to_string_lossy())),
    };
    match args.next() {
        Some(extra) => Err(format!("unexpected {}", extra.to_string_lossy())),
        None => Ok(command),
    }
}

/// A reader's name as the library takes it: the argument's own bytes, which on Windows are UTF-8.
fn reader(argument: Option<OsString>) -> Result<CString, String> {
    let argument = argument.ok_or("which reader?")?;
    CString::new(argument.into_encoded_bytes()).map_err(|_| "a reader's name has no NUL".into())
}

fn octets(text: &OsString) -> Result<Vec<u8>, String> {
    let wrong = || format!("{} is not hexadecimal octets", text.to_string_lossy());
    let digits = text
        .to_str()
        .ok_or_else(wrong)?
        .chars()
        .filter(|&c| c != ' ' && c != ':')
        .map(|c| c.to_digit(16).and_then(|digit| u8::try_from(digit).ok()))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(wrong)?;
    if digits.is_empty() || digits.len() % 2 != 0 {
        return Err(wrong());
    }
    Ok(digits
        .chunks(2)
        .map(|pair| pair[0] << 4 | pair[1])
        .collect())
}

fn hex(octets: &[u8]) -> String {
    let octets: Vec<String> = octets.iter().map(|octet| format!("{octet:02X}")).collect();
    octets.join(" ")
}

/// The state of each reader now, without waiting and without connecting to any card.
fn states<'a>(context: &Context, names: &'a [CString]) -> Result<Vec<ReaderState<'a>>, Error> {
    let mut states: Vec<_> = names
        .iter()
        .map(|name| ReaderState::new(name, ReaderState::UNAWARE))
        .collect();
    if !states.is_empty() {
        context.get_status_change(Some(Duration::ZERO), &mut states)?;
    }
    Ok(states)
}

fn has_card(state: &ReaderState<'_>) -> bool {
    state.event_state() & ReaderState::PRESENT != 0
}

/// What `watch` has to say about going from `before` to `now`: each reader's name, and whether it has a card.
fn changes(before: &HashMap<String, bool>, now: &HashMap<String, bool>) -> Vec<String> {
    let mut lines: Vec<String> = now
        .iter()
        .filter(|&(name, card)| before.get(name) != Some(card))
        .map(|(name, &card)| format!("{name}\t{}", if card { "card" } else { "empty" }))
        .chain(
            before
                .keys()
                .filter(|name| !now.contains_key(*name))
                .map(|name| format!("{name}\tgone")),
        )
        .collect();
    lines.sort();
    lines
}

fn present(context: &Context) -> Result<HashMap<String, bool>, Error> {
    let names = context.list_readers()?;
    Ok(states(context, &names)?
        .iter()
        .map(|state| (state.name().to_string_lossy().into_owned(), has_card(state)))
        .collect())
}

/// Sends `commands` in one transaction, so that no other program's come between them, and prints each response.
fn exchange(
    card: &mut Card,
    commands: &[Vec<u8>],
    out: &mut impl Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut transaction = card.transaction()?;
    let mut response = vec![0; RESPONSE];
    for command in commands {
        let length = transaction.transmit(command, &mut response)?;
        writeln!(out, "{}", hex(&response[..length]))?;
    }
    Ok(())
}

/// The Answer-to-Reset to print. A card that does not answer is in the reader and has none.
fn answer(card: bool, atr: &[u8]) -> Result<&[u8], &'static str> {
    match (card, atr.is_empty()) {
        (false, _) => Err("no card in that reader"),
        (true, true) => Err("the card in that reader does not answer"),
        (true, false) => Ok(atr),
    }
}

/// Reports what changes, each second, until interrupted or until the service fails other than by stopping.
fn watch(out: &mut impl Write) -> Result<(), Box<dyn std::error::Error>> {
    let mut context = None;
    let mut before = HashMap::new();
    loop {
        // Looking again each second also notices readers that were plugged in or taken out.
        let looked = match context.take() {
            Some(established) => Ok(established),
            None => Context::establish(Scope::User),
        }
        .and_then(|established| present(context.insert(established)));
        let now = match looked {
            Ok(now) => Some(now),
            // A reader left between being listed and being asked about.
            Err(Error::UNKNOWN_READER) => None,
            // The service stopped, as the Windows one can when its last reader is taken out. Its readers are gone, and
            // a new context finds them when it is back.
            Err(Error::NO_SERVICE | Error::SERVICE_STOPPED) => {
                context = None;
                Some(HashMap::new())
            }
            Err(error) => return Err(error.into()),
        };
        if let Some(now) = now {
            for line in changes(&before, &now) {
                writeln!(out, "{line}")?;
            }
            out.flush()?;
            before = now;
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn run(command: &Command, out: &mut impl Write) -> Result<(), Box<dyn std::error::Error>> {
    // `watch` outlasts the service, so it has contexts of its own.
    if *command == Command::Watch {
        return watch(out);
    }
    let context = Context::establish(Scope::User)?;
    match command {
        Command::Readers => {
            for line in changes(&HashMap::new(), &present(&context)?) {
                writeln!(out, "{line}")?;
            }
        }
        Command::Atr(name) => {
            let names = [name.clone()];
            let states = states(&context, &names)?;
            let atr = answer(has_card(&states[0]), states[0].atr())?;
            writeln!(out, "{}", hex(atr))?;
        }
        Command::Send(name, commands) => {
            let mut card = Card::connect(name)?;
            // Nothing returns between here and the disconnect: dropping the card would reset it.
            let outcome = exchange(&mut card, commands, out);
            // Leave the card as it is: resetting it would disturb whoever else is using it.
            card.disconnect(Disposition::LeaveCard)?;
            outcome?;
        }
        Command::Watch => unreachable!("handled above"),
    }
    Ok(())
}

fn main() -> ExitCode {
    let command = match parse(std::env::args_os().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("pcsckit: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&command, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pcsckit: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn send_takes_a_reader_and_commands() {
        let name = CString::from(c"a reader");
        assert_eq!(
            line(&["send", "a reader", "00 A4:04 00", "0084000008"]),
            Ok(Command::Send(
                name,
                vec![vec![0x00, 0xA4, 0x04, 0x00], vec![0x00, 0x84, 0, 0, 8]]
            ))
        );
    }

    #[test]
    fn what_cannot_be_meant_is_refused() {
        for args in [
            &[] as &[&str],
            &["erase"],
            &["atr"],
            &["send", "r"],
            &["send", "r", "0"],
            &["send", "r", "0G"],
            &["send", "r", ""],
            &["readers", "extra"],
        ] {
            assert!(line(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn octets_are_written_in_pairs() {
        assert_eq!(hex(&[0x90, 0x00, 0x0A]), "90 00 0A");
    }

    #[test]
    fn a_card_that_does_not_answer_is_not_a_blank_line() {
        assert_eq!(answer(true, &[0x3B]), Ok(&[0x3B][..]));
        assert!(answer(true, &[]).is_err());
        assert!(answer(false, &[]).is_err());
    }

    #[test]
    fn only_what_changed_is_reported() {
        let before = HashMap::from([("a".into(), false), ("b".into(), true), ("c".into(), true)]);
        let now = HashMap::from([("a".into(), true), ("b".into(), true)]);
        assert_eq!(changes(&before, &now), ["a\tcard", "c\tgone"]);
    }
}
