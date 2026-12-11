//! Names and kinds the owner gives to devices, kept in /etc/config/topologifi.
//! The file is ours alone, so it is rewritten whole.

use crate::model::{format_mac, parse_mac, Alias, Mac};
use crate::pictures;
use crate::uci;
use std::fmt::Write as _;
use std::fs;
use std::io;

pub const PATH: &str = "/etc/config/topologifi";
const NAME_LIMIT: usize = 40;
const LOCK: &str = "/tmp/topologifi.lock";
const COUNT_LIMIT: usize = 512;

pub fn parse(text: &str) -> Vec<Alias> {
    uci::parse(text)
        .iter()
        .filter(|s| s.kind == "device")
        .filter_map(|s| {
            Some(Alias {
                mac: parse_mac(s.get("mac")?)?,
                name: s.get("name").unwrap_or_default().to_string(),
                icon: s.get("icon").unwrap_or_default().to_string(),
                parent: s.get("parent").and_then(parse_mac),
            })
        })
        .collect()
}

pub fn format(list: &[Alias]) -> String {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
    let mut out = String::new();
    for a in list {
        out.push_str("config device\n");
        let _ = writeln!(out, "\toption mac {}", quote(&format_mac(&a.mac)));
        if !a.name.is_empty() {
            let _ = writeln!(out, "\toption name {}", quote(&a.name));
        }
        if !a.icon.is_empty() {
            let _ = writeln!(out, "\toption icon {}", quote(&a.icon));
        }
        if let Some(parent) = a.parent {
            let _ = writeln!(out, "\toption parent {}", quote(&format_mac(&parent)));
        }
        out.push('\n');
    }
    out
}

/// A new entry would not fit.
pub fn full(list: &[Alias], mac: Mac, name: &str, icon: &str, parent: Option<Mac>) -> bool {
    let wanted = !name.trim().is_empty() || pictures::by_name(icon).is_some() || parent.is_some();
    wanted && list.len() >= COUNT_LIMIT && list.iter().all(|a| a.mac != mac)
}

/// Sets the name, picture and access point of `mac`. A device that had an entry keeps a
/// bare one when all are cleared: its owner has recognised it.
pub fn change(mut list: Vec<Alias>, mac: Mac, name: &str, icon: &str, parent: Option<Mac>) -> Vec<Alias> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(NAME_LIMIT).collect();
    let name = name.trim().to_string();
    let icon = if pictures::by_name(icon).is_some() { icon.to_string() } else { String::new() };
    // A device cannot hang on itself.
    let parent = parent.filter(|p| *p != mac);
    // A stand-in address (VPN peer or port switch, first byte 0x0a) is not "recognised": cleared means gone.
    let had = mac[0] != 0x0a && list.iter().any(|a| a.mac == mac);
    list.retain(|a| a.mac != mac);
    if (had || !name.is_empty() || !icon.is_empty() || parent.is_some()) && list.len() < COUNT_LIMIT {
        list.push(Alias { mac, name, icon, parent });
    }
    list
}

/// Bare entries for the devices their owner recognises.
pub fn recognise(mut list: Vec<Alias>, macs: &[Mac]) -> Vec<Alias> {
    for &mac in macs {
        if list.len() < COUNT_LIMIT && list.iter().all(|a| a.mac != mac) {
            list.push(Alias { mac, name: String::new(), icon: String::new(), parent: None });
        }
    }
    list
}

pub fn read() -> Vec<Alias> {
    parse(&fs::read_to_string(PATH).unwrap_or_default())
}

/// `mac` as twelve hex digits or with colons.
fn address(mac: &str) -> io::Result<Mac> {
    let digits: String = mac.chars().filter(|&c| c != ':').collect();
    (digits.len() == 12 && digits.is_ascii())
        .then(|| (0..6).map(|i| &digits[2 * i..2 * i + 2]).collect::<Vec<_>>().join(":"))
        .and_then(|m| parse_mac(&m))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a MAC address"))
}

/// Rewrites the file with what `edit` makes of the list.
fn update(edit: impl FnOnce(Vec<Alias>) -> io::Result<Vec<Alias>>) -> io::Result<()> {
    // Two tabs saving at once must not lose one of the names.
    let lock = fs::File::create(LOCK)?;
    lock.lock()?;
    let list = edit(read())?;
    let temporary = format!("{PATH}.{}", std::process::id());
    if let Err(e) = fs::write(&temporary, format(&list)).and_then(|()| fs::rename(&temporary, PATH)) {
        let _ = fs::remove_file(&temporary);
        return Err(e);
    }
    Ok(())
}

/// What a save makes of the list. `parent` is the address of the access point, empty for
/// none, or missing (a page from before there was one) to leave what is stored.
pub fn apply(list: Vec<Alias>, mac: &str, name: &str, icon: &str, parent: Option<&str>) -> io::Result<Vec<Alias>> {
    let mac = address(mac)?;
    let parent = match parent {
        Some("") => None,
        Some(text) => Some(address(text)?),
        None => list.iter().find(|a| a.mac == mac).and_then(|a| a.parent),
    };
    if full(&list, mac, name, icon, parent) {
        return Err(io::Error::other("too many named devices"));
    }
    Ok(change(list, mac, name, icon, parent))
}

pub fn save(mac: &str, name: &str, icon: &str, parent: Option<&str>) -> io::Result<()> {
    update(|list| apply(list, mac, name, icon, parent))
}

/// `macs` separated by commas.
pub fn confirm(macs: &str) -> io::Result<()> {
    let macs = macs.split(',').filter(|m| !m.is_empty()).map(address).collect::<io::Result<Vec<_>>>()?;
    if macs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no MAC address"));
    }
    update(|list| {
        let fresh = macs.iter().filter(|m| list.iter().all(|a| a.mac != **m)).count();
        if list.len() + fresh > COUNT_LIMIT {
            return Err(io::Error::other("too many named devices"));
        }
        Ok(recognise(list, &macs))
    })
}
