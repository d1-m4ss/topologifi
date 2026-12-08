//! Names and kinds the owner gives to devices, kept in /etc/config/topologifi.
//! The file is ours alone, so it is rewritten whole.

use crate::model::{format_mac, parse_mac, Alias, Mac};
use crate::pictures;
use crate::uci;
use std::fs;
use std::io;

pub const PATH: &str = "/etc/config/topologifi";
const NAME_LIMIT: usize = 40;
const LOCK: &str = "/tmp/topologifi.lock";
const COUNT_LIMIT: usize = 256;

pub fn parse(text: &str) -> Vec<Alias> {
    uci::parse(text)
        .iter()
        .filter(|s| s.kind == "device")
        .filter_map(|s| {
            Some(Alias {
                mac: parse_mac(s.get("mac")?)?,
                name: s.get("name").unwrap_or_default().to_string(),
                icon: s.get("icon").unwrap_or_default().to_string(),
            })
        })
        .collect()
}

pub fn format(list: &[Alias]) -> String {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
    let mut out = String::new();
    for a in list {
        out.push_str("config device\n");
        out.push_str(&format!("\toption mac {}\n", quote(&format_mac(&a.mac))));
        if !a.name.is_empty() {
            out.push_str(&format!("\toption name {}\n", quote(&a.name)));
        }
        if !a.icon.is_empty() {
            out.push_str(&format!("\toption icon {}\n", quote(&a.icon)));
        }
        out.push('\n');
    }
    out
}

/// A new entry would not fit.
pub fn full(list: &[Alias], mac: Mac, name: &str, icon: &str) -> bool {
    let wanted = !name.trim().is_empty() || pictures::by_name(icon).is_some();
    wanted && list.len() >= COUNT_LIMIT && list.iter().all(|a| a.mac != mac)
}

/// Sets or, with neither a name nor a picture, removes the entry of `mac`.
pub fn change(mut list: Vec<Alias>, mac: Mac, name: &str, icon: &str) -> Vec<Alias> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(NAME_LIMIT).collect();
    let name = name.trim().to_string();
    let icon = if pictures::by_name(icon).is_some() { icon.to_string() } else { String::new() };
    list.retain(|a| a.mac != mac);
    if (!name.is_empty() || !icon.is_empty()) && list.len() < COUNT_LIMIT {
        list.push(Alias { mac, name, icon });
    }
    list
}

pub fn read() -> Vec<Alias> {
    parse(&fs::read_to_string(PATH).unwrap_or_default())
}

/// `mac` as twelve hex digits or with colons.
pub fn save(mac: &str, name: &str, icon: &str) -> io::Result<()> {
    let digits: String = mac.chars().filter(|&c| c != ':').collect();
    let mac = (digits.len() == 12 && digits.is_ascii())
        .then(|| (0..6).map(|i| &digits[2 * i..2 * i + 2]).collect::<Vec<_>>().join(":"))
        .and_then(|m| parse_mac(&m))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a MAC address"))?;
    // Two tabs saving at once must not lose one of the names.
    let lock = fs::File::create(LOCK)?;
    lock.lock()?;
    let list = read();
    if full(&list, mac, name, icon) {
        return Err(io::Error::other("too many named devices"));
    }
    let temporary = format!("{PATH}.{}", std::process::id());
    fs::write(&temporary, format(&change(list, mac, name, icon)))?;
    fs::rename(&temporary, PATH)
}
