//! Just enough netlink for dump requests: route and generic (nl80211).

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub const ROUTE: i32 = 0;
pub const GENERIC: i32 = 16;

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
pub const F_REQUEST: u16 = 1;
pub const F_DUMP: u16 = 0x300;
const HEADER: usize = 16;

pub struct Socket {
    fd: OwnedFd,
    seq: u32,
    buffer: Vec<u8>,
}

impl Socket {
    pub fn open(protocol: i32) -> io::Result<Socket> {
        // SAFETY: socket() takes no pointers; the descriptor is owned right away.
        let raw = unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, protocol) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a freshly opened descriptor that nothing else holds.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        // A kernel that does not answer must not hang the rpcd call.
        let timeout = libc::timeval { tv_sec: 2, tv_usec: 0 };
        // SAFETY: the pointer and length describe `timeout`, which outlives the call.
        unsafe {
            libc::setsockopt(
                fd.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&timeout as *const libc::timeval).cast(),
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            );
        }
        Ok(Socket { fd, seq: 0, buffer: vec![0u8; 64 * 1024] })
    }

    /// Sends one request and returns the payload of every answer message.
    pub fn request(&mut self, kind: u16, flags: u16, payload: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        self.seq += 1;
        let mut message = Vec::with_capacity(HEADER + payload.len());
        message.extend_from_slice(&((HEADER + payload.len()) as u32).to_ne_bytes());
        message.extend_from_slice(&kind.to_ne_bytes());
        message.extend_from_slice(&flags.to_ne_bytes());
        message.extend_from_slice(&self.seq.to_ne_bytes());
        message.extend_from_slice(&0u32.to_ne_bytes());
        message.extend_from_slice(payload);
        // SAFETY: pointer and length describe `message`.
        let sent = unsafe { libc::send(self.fd.as_raw_fd(), message.as_ptr().cast(), message.len(), 0) };
        if sent < 0 {
            return Err(io::Error::last_os_error());
        }

        let mut out = Vec::new();
        loop {
            // SAFETY: pointer and length describe `self.buffer`.
            let n = unsafe { libc::recv(self.fd.as_raw_fd(), self.buffer.as_mut_ptr().cast(), self.buffer.len(), 0) };
            if n < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if n == 0 {
                return Ok(out);
            }
            let mut rest = &self.buffer[..n as usize];
            while rest.len() >= HEADER {
                let length = u32::from_ne_bytes(rest[0..4].try_into().unwrap()) as usize;
                if length < HEADER || length > rest.len() {
                    break;
                }
                let kind = u16::from_ne_bytes(rest[4..6].try_into().unwrap());
                let seq = u32::from_ne_bytes(rest[8..12].try_into().unwrap());
                let body = &rest[HEADER..length];
                if seq == self.seq {
                    match kind {
                        NLMSG_DONE => return Ok(out),
                        NLMSG_ERROR => {
                            let code = body.get(0..4).map_or(0, |b| i32::from_ne_bytes(b.try_into().unwrap()));
                            if code == 0 {
                                return Ok(out);
                            }
                            return Err(io::Error::from_raw_os_error(-code));
                        }
                        _ => out.push(body.to_vec()),
                    }
                    // A single answer (not a dump) is not followed by NLMSG_DONE.
                    if flags & F_DUMP != F_DUMP {
                        return Ok(out);
                    }
                }
                rest = &rest[align(length).min(rest.len())..];
            }
        }
    }
}

fn align(n: usize) -> usize {
    (n + 3) & !3
}

/// Iterates `(type, value)` over a block of netlink attributes.
pub fn attributes(mut data: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    std::iter::from_fn(move || {
        if data.len() < 4 {
            return None;
        }
        let length = u16::from_ne_bytes([data[0], data[1]]) as usize;
        if length < 4 || length > data.len() {
            return None;
        }
        // The top two bits are the "nested" and "byte order" flags.
        let kind = u16::from_ne_bytes([data[2], data[3]]) & 0x3fff;
        let value = &data[4..length];
        data = &data[align(length).min(data.len())..];
        Some((kind, value))
    })
}

pub fn attribute(kind: u16, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(align(4 + value.len()));
    out.extend_from_slice(&((4 + value.len()) as u16).to_ne_bytes());
    out.extend_from_slice(&kind.to_ne_bytes());
    out.extend_from_slice(value);
    out.resize(align(out.len()), 0);
    out
}

pub fn u32_value(value: &[u8]) -> Option<u32> {
    Some(u32::from_ne_bytes(value.get(0..4)?.try_into().ok()?))
}

pub fn u16_value(value: &[u8]) -> Option<u16> {
    Some(u16::from_ne_bytes(value.get(0..2)?.try_into().ok()?))
}

/// A NUL terminated string attribute.
pub fn text(value: &[u8]) -> String {
    let end = value.iter().position(|&b| b == 0).unwrap_or(value.len());
    String::from_utf8_lossy(&value[..end]).into_owned()
}
