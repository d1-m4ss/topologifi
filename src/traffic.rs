//! Internet traffic per device from the conntrack byte counters, and of the
//! whole uplink from its port counters. Rates are the difference between this
//! request and the previous one, kept in a small file in /tmp.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::net::IpAddr;

/// Bytes of one connection between a device of the LAN and the internet.
#[derive(Debug)]
pub struct Flow {
    pub key: u64,
    pub device: IpAddr,
    pub down: u64,
    pub up: u64,
}

#[derive(Default, Debug)]
pub struct Sample {
    pub at_ms: u64,
    /// Bytes received and sent by the uplink.
    pub wan: (u64, u64),
    pub flows: HashMap<u64, (u64, u64)>,
    /// Entries of `flows` that the last reading of the table did not list, and
    /// for how many readings in a row.
    pub missed: HashMap<u64, u8>,
}

/// Bits per second, down and up.
pub type Rate = (u64, u64);

#[derive(Default, Clone, Debug)]
pub struct Traffic {
    /// `None` until there is an earlier sample to compare with.
    pub wan: Option<Rate>,
    pub devices: HashMap<IpAddr, Rate>,
}

/// An address out on the internet, as opposed to the home network or multicast.
pub fn internet(address: &IpAddr) -> bool {
    match address {
        IpAddr::V4(a) => !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_multicast() || a.is_broadcast() || a.is_unspecified()),
        IpAddr::V6(a) => !(a.is_loopback() || a.is_multicast() || a.is_unspecified() || a.is_unique_local() || a.is_unicast_link_local()),
    }
}

fn fnv_mix(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x0100_0000_01b3);
}

/// `/proc/net/nf_conntrack`. Each line names both directions: the first
/// `src=… bytes=…` is the side that opened the connection, the second the reply.
pub fn parse_conntrack(text: &str, home: &HashSet<IpAddr>) -> Vec<Flow> {
    let mut flows = Vec::new();
    for line in text.lines() {
        let mut ends: [(Option<IpAddr>, Option<IpAddr>); 2] = [(None, None); 2];
        let mut end_count = 0usize;
        let mut bytes = [0u64; 2];
        let mut byte_count = 0usize;
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for (i, word) in line.split_whitespace().enumerate() {
            if i == 2 {
                fnv_mix(&mut hash, word.as_bytes());
            }
            let Some((key, value)) = word.split_once('=') else { continue };
            match key {
                "src" => {
                    if end_count < 2 {
                        ends[end_count] = (value.parse().ok(), None);
                    }
                    end_count += 1;
                }
                "dst" => {
                    if (1..=2).contains(&end_count) {
                        ends[end_count - 1].1 = value.parse().ok();
                    }
                }
                "bytes" => {
                    if byte_count < 2 {
                        bytes[byte_count] = value.parse::<u64>().unwrap_or(0);
                    }
                    byte_count += 1;
                }
                _ => {}
            }
            // The original direction identifies the connection.
            if end_count == 1 && matches!(key, "src" | "dst" | "sport" | "dport" | "id") {
                fnv_mix(&mut hash, word.as_bytes());
            }
        }
        if end_count != 2 || byte_count != 2 {
            continue;
        }
        let ([(Some(source), Some(target)), (Some(replier), _)], [forward, back]) = (ends, bytes) else {
            continue;
        };
        let (device, down, up) = if home.contains(&source) && internet(&target) && !home.contains(&target) {
            (source, back, forward)
        } else if home.contains(&replier) && internet(&source) && !home.contains(&source) {
            // A forwarded port: opened from outside.
            (replier, forward, back)
        } else {
            continue;
        };
        flows.push(Flow { key: hash, device, down, up });
    }
    flows
}

pub fn encode(sample: &Sample) -> String {
    let mut out = format!("{} {} {}\n", sample.at_ms, sample.wan.0, sample.wan.1);
    for (key, (down, up)) in &sample.flows {
        let missed = sample.missed.get(key).copied().unwrap_or(0);
        let _ = writeln!(out, "{key} {down} {up} {missed}");
    }
    out
}

pub fn decode(text: &str) -> Option<Sample> {
    let mut lines = text.lines().map(|l| l.split(' ').map(|w| w.parse::<u64>().ok()));
    let mut head = lines.next()?;
    let mut sample = Sample { at_ms: head.next()??, wan: (head.next()??, head.next()??), ..Sample::default() };
    for mut n in lines {
        let (Some(Some(key)), Some(Some(down)), Some(Some(up))) = (n.next(), n.next(), n.next()) else { continue };
        sample.flows.insert(key, (down, up));
        if let Some(Some(missed @ 1..)) = n.next() {
            sample.missed.insert(key, missed.min(255) as u8);
        }
    }
    Some(sample)
}

/// A reading of /proc/net/nf_conntrack can skip connections that still exist, so
/// the counters of one not listed are kept for a few more readings.
const REMEMBER: u8 = 3;

pub fn remember(before: &Sample, now: &mut Sample) {
    for (key, counters) in &before.flows {
        let missed = before.missed.get(key).copied().unwrap_or(0);
        if missed < REMEMBER && !now.flows.contains_key(key) {
            now.flows.insert(*key, *counters);
            now.missed.insert(*key, missed + 1);
        }
    }
}

/// Samples closer or farther apart than this say nothing useful.
pub const SHORTEST_MS: u64 = 1_000;
pub const LONGEST_MS: u64 = 30_000;

pub fn rates(before: &Sample, now: &Sample, flows: &[Flow]) -> Traffic {
    let elapsed = now.at_ms.saturating_sub(before.at_ms);
    if !(SHORTEST_MS..=LONGEST_MS).contains(&elapsed) {
        return Traffic::default();
    }
    let rate = |bytes: u64| bytes.saturating_mul(8_000) / elapsed;
    let wan = (now.wan.0.saturating_sub(before.wan.0), now.wan.1.saturating_sub(before.wan.1));
    let mut bytes: HashMap<IpAddr, (u64, u64)> = HashMap::new();
    let mut known = (0u64, 0u64);
    let mut new = Vec::new();
    let mut seen = HashSet::new();
    for flow in flows.iter().filter(|f| seen.insert(f.key)) {
        match before.flows.get(&flow.key) {
            Some(&(down, up)) if down <= flow.down && up <= flow.up => {
                let total = bytes.entry(flow.device).or_default();
                total.0 += flow.down - down;
                total.1 += flow.up - up;
                known.0 += flow.down - down;
                known.1 += flow.up - up;
            }
            // New, or an old key used again: counts from zero.
            _ => new.push(flow),
        }
    }
    // A connection that only looks new (an earlier reading skipped it) would add
    // everything it ever carried. New ones together get no more than what the
    // uplink moved beyond the known ones.
    let limited = now.wan != (0, 0);
    let room = |wan: u64, known: u64| if limited { wan.saturating_sub(known) } else { u64::MAX };
    let room = (room(wan.0, known.0), room(wan.1, known.1));
    let sum = new.iter().fold((0u64, 0u64), |s, f| (s.0.saturating_add(f.down), s.1.saturating_add(f.up)));
    let share = |bytes: u64, room: u64, sum: u64| {
        if sum <= room { bytes } else { (u128::from(bytes) * u128::from(room) / u128::from(sum)) as u64 }
    };
    for flow in new {
        let total = bytes.entry(flow.device).or_default();
        total.0 += share(flow.down, room.0, sum.0);
        total.1 += share(flow.up, room.1, sum.1);
    }
    Traffic {
        wan: Some((rate(wan.0), rate(wan.1))),
        devices: bytes.into_iter().map(|(ip, (down, up))| (ip, (rate(down), rate(up)))).collect(),
    }
}

pub fn rate_name(bits: u64) -> String {
    match bits {
        0..1_000 => "0".into(),
        1_000..1_000_000 => format!("{} kbit/s", bits / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} Mbit/s", bits as f64 / 1e6),
        _ => format!("{:.2} Gbit/s", bits as f64 / 1e9),
    }
}
