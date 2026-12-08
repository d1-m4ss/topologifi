//! What both ends of a cable say they can do. A link that came up at 100 Mbit/s
//! between a gigabit socket and a gigabit device points at the cable; a
//! sleeping computer offers only the slow speeds and is left alone.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const SIOCETHTOOL: u32 = 0x8946;
const ETHTOOL_GLINKSETTINGS: u32 = 0x4c;
/// The kernel's limit on the length of one mask, in 32-bit words.
const WORDS: usize = 127;

/// `struct ethtool_link_settings` with room for its three masks: supported,
/// advertised, and advertised by the link partner.
#[repr(C)]
struct LinkSettings {
    cmd: u32,
    speed: u32,
    duplex: u8,
    port: u8,
    phy_address: u8,
    autoneg: u8,
    mdio_support: u8,
    mdix: u8,
    mdix_ctrl: u8,
    nwords: i8,
    rest: [u8; 4],
    reserved: [u32; 7],
    masks: [u32; 3 * WORDS],
}

/// The fastest of the twisted pair speeds in a link mode mask.
pub fn fastest(mask: &[u32]) -> Option<u32> {
    // (bit of enum ethtool_link_mode_bit_indices, Mbit/s), fastest first.
    const MODES: [(usize, u32); 9] =
        [(12, 10000), (48, 5000), (47, 2500), (5, 1000), (4, 1000), (3, 100), (2, 100), (1, 10), (0, 10)];
    MODES.iter().find(|(bit, _)| mask.get(bit / 32).is_some_and(|w| w & (1 << (bit % 32)) != 0)).map(|m| m.1)
}

fn ask(socket: &OwnedFd, name: &str, settings: &mut LinkSettings) -> bool {
    // SAFETY: `ifreq` is plain data, for which all zeroes is a value.
    let mut request: libc::ifreq = unsafe { std::mem::zeroed() };
    if name.len() >= request.ifr_name.len() {
        return false;
    }
    for (to, from) in request.ifr_name.iter_mut().zip(name.bytes()) {
        *to = from as _;
    }
    request.ifr_ifru.ifru_data = (settings as *mut LinkSettings).cast();
    // SAFETY: the name is zero terminated and the data points to a structure
    // large enough for the longest masks the kernel writes.
    unsafe { libc::ioctl(socket.as_raw_fd(), SIOCETHTOOL as _, &mut request) == 0 }
}

/// The fastest speed offered by the socket and by the other end alike: a slow
/// socket of the router is no fault of the cable.
pub fn both(own: &[u32], peer: &[u32]) -> Option<u32> {
    Some(fastest(own)?.min(fastest(peer)?))
}

pub fn peer_speed(name: &str) -> Option<u32> {
    // SAFETY: the descriptor is checked and then owned.
    let socket = unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))?
    };
    // SAFETY: plain data again.
    let mut settings: LinkSettings = unsafe { std::mem::zeroed() };
    settings.cmd = ETHTOOL_GLINKSETTINGS;
    // The first call answers with the length of the masks, negated.
    if !ask(&socket, name, &mut settings) || settings.nwords >= 0 {
        return None;
    }
    let words = settings.nwords.unsigned_abs() as usize;
    settings.cmd = ETHTOOL_GLINKSETTINGS;
    settings.nwords = words as i8;
    if words > WORDS || !ask(&socket, name, &mut settings) {
        return None;
    }
    both(settings.masks.get(..words)?, settings.masks.get(2 * words..3 * words)?)
}
