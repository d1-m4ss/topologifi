//! One TXT query over UDP, used only for the optional provider name.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;

static NEXT: AtomicU16 = AtomicU16::new(0);

pub const IN: u16 = 1;
pub const CHAOS: u16 = 3;
const TXT: u16 = 16;

pub fn query(id: u16, name: &str, class: u16) -> Vec<u8> {
    let mut out = Vec::new();
    // Recursion desired, one question.
    for word in [id, 0x0100, 1, 0, 0, 0] {
        out.extend(word.to_be_bytes());
    }
    for label in name.split('.') {
        out.push(label.len().min(63) as u8);
        out.extend(label.bytes().take(63));
    }
    out.push(0);
    out.extend(TXT.to_be_bytes());
    out.extend(class.to_be_bytes());
    out
}

/// Position after a name, which may end in a compression pointer.
fn skip_name(data: &[u8], mut at: usize) -> Option<usize> {
    loop {
        match *data.get(at)? {
            0 => return Some(at + 1),
            n if n >= 0xc0 => return Some(at + 2),
            n => at += n as usize + 1,
        }
    }
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

/// The first TXT record of the answer to query `id`.
pub fn answer(data: &[u8], id: u16) -> Option<String> {
    if word(data, 0)? != id || word(data, 2)? & 0x000f != 0 {
        return None;
    }
    let (questions, answers) = (word(data, 4)?, word(data, 6)?);
    let mut at = 12;
    for _ in 0..questions {
        at = skip_name(data, at)? + 4;
    }
    for _ in 0..answers {
        at = skip_name(data, at)?;
        let (kind, length) = (word(data, at)?, word(data, at + 8)? as usize);
        let body = data.get(at + 10..at + 10 + length)?;
        at += 10 + length;
        if kind == TXT {
            let mut text = Vec::new();
            let mut rest = body;
            while let Some((&n, tail)) = rest.split_first() {
                let part = tail.get(..n as usize)?;
                text.extend_from_slice(part);
                rest = &tail[n as usize..];
            }
            return String::from_utf8(text).ok();
        }
    }
    None
}

pub fn txt(server: SocketAddr, name: &str, class: u16) -> Option<String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(4))).ok()?;
    socket.connect(server).ok()?;
    let id = (std::process::id() as u16).wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed));
    socket.send(&query(id, name, class)).ok()?;
    let mut buffer = [0u8; 1500];
    let length = socket.recv(&mut buffer).ok()?;
    answer(&buffer[..length], id)
}
