//! A stand-in card for the card tests, in the reader of vsmartcard's `vpcd`. It answers only the commands
//! `tests/card.rs` and `tests/context.rs` send: it is not a PIV card and it protects nothing. Its PIN is the
//! public test value `123456`.
//!
//! It connects to `vpcd` on loopback and stays until the link closes. Each message of that link is a two-byte
//! big-endian length and then that many bytes. A message of one byte is a control: `00` power off, `01` power
//! on, `02` reset, `04` send the Answer-to-Reset. A longer one is a command APDU. Only `04` and commands are
//! answered.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The port `vpcd` listens on unless its reader configuration says otherwise.
const VPCD: &str = "127.0.0.1:35963";

/// T=1 with no historical bytes (ISO/IEC 7816-3 §8.2).
const ATR: [u8; 5] = [0x3B, 0x80, 0x80, 0x01, 0x01];

/// SELECT of the PIV application (SP 800-73-5 Part 2), as the tests send it.
const SELECT: [u8; 17] = [0, 0xA4, 4, 0, 11, 0xA0, 0, 0, 3, 8, 0, 0, 0x10, 0, 1, 0, 0];

/// GET DATA of the object that holds the certificate of slot 9A.
const GET_CERTIFICATE: [u8; 11] = [0, 0xCB, 0x3F, 0xFF, 5, 0x5C, 3, 0x5F, 0xC1, 0x05, 0];

/// VERIFY of the PIV PIN with no data: asks whether it is verified.
const ASK_PIN: [u8; 4] = [0, 0x20, 0, 0x80];

/// VERIFY of the PIV PIN with the test PIN, padded to eight bytes.
const VERIFY_PIN: [u8; 13] = [
    0, 0x20, 0, 0x80, 8, b'1', b'2', b'3', b'4', b'5', b'6', 0xFF, 0xFF,
];

/// The response to one command. `verified` is the card's only state.
fn respond(command: &[u8], verified: &mut bool) -> Vec<u8> {
    if command == SELECT {
        // An empty application property template.
        vec![0x61, 0, 0x90, 0]
    } else if command == GET_CERTIFICATE {
        // The first 256 bytes of something longer, and `61xx`: there is more.
        let mut response = vec![0; 256];
        response.extend([0x61, 0x10]);
        response
    } else if command == VERIFY_PIN {
        *verified = true;
        vec![0x90, 0]
    } else if command == ASK_PIN && *verified {
        vec![0x90, 0]
    } else if command.starts_with(&ASK_PIN) {
        // Not verified. A wrong PIN is not counted.
        vec![0x63, 0xC3]
    } else {
        // Instruction not supported.
        vec![0x6D, 0]
    }
}

fn send(link: &mut TcpStream, message: &[u8]) -> io::Result<()> {
    let length = u16::try_from(message.len()).map_err(io::Error::other)?;
    let mut framed = length.to_be_bytes().to_vec();
    framed.extend(message);
    link.write_all(&framed)
}

/// Serves until `vpcd` closes the link.
fn serve(link: &mut TcpStream) -> io::Result<()> {
    let mut verified = false;
    loop {
        let mut length = [0; 2];
        match link.read_exact(&mut length) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            other => other?,
        }
        let mut message = vec![0; usize::from(u16::from_be_bytes(length))];
        link.read_exact(&mut message)?;
        match message.as_slice() {
            [0x00..=0x02] => verified = false,
            [0x04] => send(link, &ATR)?,
            [_] => {}
            command => send(link, &respond(command, &mut verified))?,
        }
    }
}

fn main() -> io::Result<()> {
    // `pcscd` may still be starting.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut link = loop {
        match TcpStream::connect(VPCD) {
            Ok(link) => break link,
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    link.set_nodelay(true)?;
    serve(&mut link)
}
