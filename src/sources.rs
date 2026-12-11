//! Optional sources: the system log, lldpd, VPNs, containers, the vendor
//! database, traffic counters and the provider name. lldpd and the vendor database
//! are read every time, the rest only when the page asks for what it shows; a
//! missing program just means nothing there.

use crate::json::{self, Value};
use crate::model::{parse_mac, LinkEvent, Lldp, Mac, Peer, Tunnel};
use crate::traffic::{self, Sample, Traffic};
use crate::{dns, uci};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, UNIX_EPOCH};

const TRAFFIC_STATE: &str = "/tmp/topologifi.traffic";
/// The name outlives reboots; the time of the next check does not need to.
const PROVIDER_NAME: &str = "/etc/topologifi.provider";
const PROVIDER_STAMP: &str = "/tmp/topologifi.provider";
const OUI: &str = "/usr/share/arp-scan/ieee-oui.txt";
const VENDOR_CACHE: &str = "/tmp/topologifi.vendors";
const VENDOR_LIMIT: usize = 512;
const EVENT_CACHE: &str = "/tmp/topologifi.events";
const LLDP_CACHE: &str = "/tmp/topologifi.lldp";

/// A program that hangs (a wedged daemon) must not hang the page with it.
const RUN_LIMIT: Duration = Duration::from_secs(2);

/// Output of a program, empty if it is not installed, fails or takes too long.
pub fn run(program: &str, arguments: &[&str], limit: Duration) -> String {
    let command = Command::new(program).args(arguments).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn();
    let Ok(mut child) = command else { return String::new() };
    let Some(output) = child.stdout.take() else { return String::new() };
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = output.take(4 << 20).read_to_end(&mut bytes);
        let _ = send.send(bytes);
    });
    let Ok(bytes) = receive.recv_timeout(limit) else {
        let _ = child.kill();
        let _ = child.wait();
        return String::new();
    };
    match child.wait() {
        Ok(status) if status.success() => String::from_utf8_lossy(&bytes).into_owned(),
        _ => String::new(),
    }
}

fn uptime_ms() -> u64 {
    let text = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let seconds: f64 = text.split(' ').next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    (seconds * 1000.0) as u64
}

fn replace_file(path: &str, content: &str) -> std::io::Result<()> {
    let temporary = format!("{path}.{}", std::process::id());
    if let Err(e) = fs::write(&temporary, content).and_then(|()| fs::rename(&temporary, path)) {
        let _ = fs::remove_file(&temporary);
        return Err(e);
    }
    Ok(())
}

// ---- link up/down from the system log ----

/// "Mon Dec  7 13:54:56 2026 kern.info kernel: [1.2] driver eth1: Link is Up - 2.5Gbps/Full - …"
pub fn parse_events(log: &str) -> Vec<LinkEvent> {
    log.lines()
        .filter(|l| l.contains(" kern."))
        .filter_map(|line| {
            let (before, state) = line.split_once(": Link is ")?;
            let device = before.split_whitespace().last()?.to_string();
            let time = line.get(4..19)?.to_string();
            let state = state.split(" - ").take(2).collect::<Vec<_>>().join(" ");
            Some(LinkEvent { time, device, state })
        })
        .collect()
}

pub const EVENT_LIMIT: usize = 12;

/// Newest first.
/// Reading the whole system log is the slowest source: kept for a quarter minute.
pub fn events() -> Vec<LinkEvent> {
    let now = uptime_ms() / 1000;
    let cache = fs::read_to_string(EVENT_CACHE).unwrap_or_default();
    let kept = cache.split_once('\n').filter(|(until, _)| until.parse::<u64>().is_ok_and(|until| now < until));
    let log = kept.map_or_else(
        || {
            let log = run("/sbin/logread", &["-e", "Link is "], RUN_LIMIT);
            let _ = replace_file(EVENT_CACHE, &format!("{}\n{log}", now + 15));
            log
        },
        |(_, log)| log.to_string(),
    );
    let mut found = parse_events(&log);
    found.reverse();
    found.truncate(EVENT_LIMIT);
    found
}

// ---- LLDP, if lldpd is installed ----

/// `lldpctl -f keyvalue`: "lldp.lan1.chassis.name=switch". A "via" line starts
/// each neighbour.
pub fn parse_lldp(text: &str) -> Vec<Lldp> {
    let mut found: Vec<Lldp> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let Some(rest) = key.strip_prefix("lldp.") else { continue };
        let Some((device, field)) = rest.split_once('.') else { continue };
        if field == "via" {
            found.push(Lldp { device: device.to_string(), ..Lldp::default() });
            continue;
        }
        let Some(neighbour) = found.last_mut().filter(|n| n.device == device) else { continue };
        match field {
            "chassis.name" => neighbour.name = value.to_string(),
            "chassis.descr" => neighbour.description = value.to_string(),
            "chassis.mac" => neighbour.mac = parse_mac(value),
            "chassis.mgmt-ip" if neighbour.address.is_none() => neighbour.address = value.parse().ok(),
            _ => {}
        }
    }
    found
}

pub fn lldp_cached(cache: &str, now: u64, fetch: impl FnOnce() -> String) -> Vec<Lldp> {
    let stored = fs::read_to_string(cache).unwrap_or_default();
    if let Some((_, body)) = stored.split_once('\n').filter(|(until, _)| until.parse::<u64>().is_ok_and(|until| now < until)) {
        return parse_lldp(body);
    }
    let fresh = fetch();
    let _ = replace_file(cache, &format!("{}\n{fresh}", now + 20));
    parse_lldp(&fresh)
}

pub fn lldp() -> Vec<Lldp> {
    if !Path::new("/usr/sbin/lldpctl").exists() {
        return Vec::new();
    }
    lldp_cached(LLDP_CACHE, uptime_ms() / 1000, || run("/usr/sbin/lldpctl", &["-f", "keyvalue"], RUN_LIMIT))
}

// ---- WireGuard ----

/// `wg show all dump`, tab separated. Interface lines carry the private key and
/// peer lines the preshared key: neither is kept. `names` maps a public key to
/// the description in /etc/config/network.
pub fn parse_wireguard(dump: &str, names: &HashMap<String, String>, now: u64) -> Vec<Tunnel> {
    let mut tunnels: Vec<Tunnel> = Vec::new();
    for line in dump.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        // interface private public port fwmark | interface public psk endpoint allowed handshake rx tx keepalive
        if f.len() == 5 {
            tunnels.push(Tunnel { name: f[0].to_string(), kind: "WireGuard".into(), peers: Vec::new() });
        } else if f.len() == 9 {
            let Some(tunnel) = tunnels.iter_mut().find(|t| t.name == f[0]) else { continue };
            let handshake: u64 = f[5].parse().unwrap_or(0);
            let address = if f[4].split(',').any(|a| matches!(a.trim(), "0.0.0.0/0" | "::/0")) {
                "default route".into()
            } else {
                f[4].split(',').next().unwrap_or_default().split('/').next().unwrap_or_default().trim().to_string()
            };
            // Named by the start of its public key (not a secret), so that the name the owner
            // gives it stays with this peer when the list changes.
            let short: String = f[1].chars().filter(char::is_ascii_alphanumeric).take(6).collect();
            tunnel.peers.push(Peer {
                name: names.get(f[1]).cloned().unwrap_or_else(|| format!("peer {short}")),
                address,
                system: String::new(),
                online: handshake > 0 && now.saturating_sub(handshake) < 180,
            });
        }
    }
    tunnels
}

pub fn wireguard(network: &[uci::Section]) -> Vec<Tunnel> {
    let names = network
        .iter()
        .filter(|s| s.kind.starts_with("wireguard_"))
        .filter_map(|s| Some((s.get("public_key")?.to_string(), s.get("description")?.to_string())))
        .collect();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    parse_wireguard(&run("/usr/bin/wg", &["show", "all", "dump"], RUN_LIMIT), &names, now)
}

// ---- Tailscale and Docker: JSON over their local sockets, no process spawned ----

fn get(socket: &str, host: &str, path: &str) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
    // HTTP/1.0: no chunked encoding, the server closes when done.
    write!(stream, "GET {path} HTTP/1.0\r\nHost: {host}\r\n\r\n").ok()?;
    let mut answer = Vec::new();
    stream.take(4 << 20).read_to_end(&mut answer).ok()?;
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer.split_once("\r\n\r\n")?;
    head.split_whitespace().nth(1).filter(|&status| status == "200")?;
    json::parse(body)
}

pub fn parse_tailscale(status: &Value) -> Option<Tunnel> {
    let peers = status.get("Peer")?.members();
    let mut found: Vec<Peer> = peers
        .iter()
        .map(|(_, p)| {
            let field = |key: &str| p.get(key).and_then(Value::str).unwrap_or_default().to_string();
            // The DNS name is what the admin console shows; HostName may be "localhost".
            let dns = field("DNSName");
            let name = dns.split('.').next().filter(|n| !n.is_empty()).map_or_else(|| field("HostName"), str::to_string);
            let address = p.get("TailscaleIPs").and_then(|a| a.items().first()).and_then(Value::str).unwrap_or_default();
            Peer { name, address: address.to_string(), system: field("OS"), online: p.get("Online").is_some_and(Value::is_true) }
        })
        .collect();
    found.sort_by_cached_key(|p| p.name.to_lowercase());
    Some(Tunnel { name: "tailscale0".into(), kind: "Tailscale".into(), peers: found })
}

pub fn tailscale() -> Option<Tunnel> {
    parse_tailscale(&get("/var/run/tailscale/tailscaled.sock", "local-tailscaled.sock", "/localapi/v0/status")?)
}

pub fn parse_docker(containers: &Value) -> Option<Tunnel> {
    let peers: Vec<Peer> = containers
        .items()
        .iter()
        .map(|c| {
            let name = c.get("Names").and_then(|n| n.items().first()).and_then(Value::str).unwrap_or("container");
            let address = c
                .get("NetworkSettings")
                .and_then(|n| n.get("Networks"))
                .and_then(|n| n.members().iter().find_map(|(_, net)| net.get("IPAddress").and_then(Value::str).filter(|a| !a.is_empty())))
                .unwrap_or("host network");
            let online = c.get("State").and_then(Value::str) == Some("running");
            Peer { name: name.trim_start_matches('/').to_string(), address: address.to_string(), system: "container".into(), online }
        })
        .collect();
    (!peers.is_empty()).then(|| Tunnel { name: "docker".into(), kind: "Docker".into(), peers })
}

pub fn docker() -> Option<Tunnel> {
    parse_docker(&get("/var/run/docker.sock", "docker", "/containers/json?all=1")?)
}

// ---- vendor of unnamed devices, if arp-scan-database is installed ----

/// "AABBCC\tVendor" lines.
fn oui_lines(text: &str) -> impl Iterator<Item = ([u8; 3], &str)> {
    text.lines().filter_map(|line| {
        let (prefix, vendor) = line.split_once('\t')?;
        if prefix.len() != 6 || !prefix.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&prefix[i..i + 2], 16).ok();
        Some(([byte(0)?, byte(2)?, byte(4)?], vendor.trim()))
    })
}

pub fn parse_oui(text: &str, wanted: &HashSet<[u8; 3]>) -> HashMap<[u8; 3], String> {
    oui_lines(text).filter(|(p, _)| wanted.contains(p)).map(|(p, v)| (p, v.to_string())).collect()
}

pub fn vendors(macs: &[Mac]) -> HashMap<[u8; 3], String> {
    vendors_from(OUI, VENDOR_CACHE, macs)
}

/// The list is over a megabyte: what was looked up is remembered, found or not,
/// until the list itself changes.
pub fn vendors_from(database: &str, cache: &str, macs: &[Mac]) -> HashMap<[u8; 3], String> {
    let wanted: HashSet<[u8; 3]> = macs.iter().map(|m| [m[0], m[1], m[2]]).collect();
    let Ok(about) = fs::metadata(database) else { return HashMap::new() };
    let modified = about.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    let version = format!("{} {}", about.len(), modified.map_or(0, |t| t.as_nanos()));

    let kept = fs::read_to_string(cache).unwrap_or_default();
    let lines = kept.split_once('\n').filter(|(first, _)| *first == version).map_or("", |(_, rest)| rest);
    // An empty name stands for a prefix that is not in the list.
    let mut known: HashMap<[u8; 3], String> = oui_lines(lines).map(|(p, v)| (p, v.to_string())).collect();
    // Addresses can be made up by anyone on the network: start over, not grow.
    if known.len() > VENDOR_LIMIT {
        known.clear();
    }
    let new: HashSet<[u8; 3]> = wanted.iter().filter(|p| !known.contains_key(*p)).copied().collect();
    if !new.is_empty() {
        let found = parse_oui(&fs::read_to_string(database).unwrap_or_default(), &new);
        known.extend(new.iter().map(|p| (*p, found.get(p).cloned().unwrap_or_default())));
        let mut text = format!("{version}\n");
        for ([a, b, c], name) in &known {
            let _ = writeln!(text, "{a:02X}{b:02X}{c:02X}\t{name}");
        }
        let _ = replace_file(cache, &text);
    }
    known.retain(|prefix, name| wanted.contains(prefix) && !name.is_empty());
    known
}

// ---- traffic ----

/// `uplink` is the device whose counters are the whole internet traffic: the
/// socket itself, because offloaded packets bypass the pppoe interface.
pub fn traffic(uplink: &str, home: &HashSet<IpAddr>) -> Traffic {
    let counter = |name: &str| {
        let path = format!("/sys/class/net/{uplink}/statistics/{name}");
        fs::read_to_string(path).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0)
    };
    let flows = traffic::parse_conntrack(&fs::read_to_string("/proc/net/nf_conntrack").unwrap_or_default(), home);
    let now = Sample {
        at_ms: uptime_ms(),
        wan: (counter("rx_bytes"), counter("tx_bytes")),
        flows: flows.iter().map(|f| (f.key, (f.down, f.up))).collect(),
        ..Sample::default()
    };
    measure(TRAFFIC_STATE, now, &flows)
}

/// Compares `now` with an earlier sample kept in `state`. A click right after a
/// periodic refresh is too close to the last one, so the one before it is kept
/// too and used then.
pub fn measure(state: &str, mut now: Sample, flows: &[traffic::Flow]) -> Traffic {
    let lock = fs::File::create(format!("{state}.lock")).ok();
    if let Some(ref f) = lock {
        let _ = f.lock();
    }
    let older = format!("{state}.old");
    let read = |path: &str| fs::read_to_string(path).ok().and_then(|t| traffic::decode(&t));
    let last = read(state);
    let fresh = last.as_ref().is_some_and(|b| now.at_ms.saturating_sub(b.at_ms) < 2_000);
    let before = if fresh { read(&older) } else { last };
    let traffic = before.as_ref().map(|b| traffic::rates(b, &now, flows)).unwrap_or_default();
    if !fresh {
        if let Some(b) = &before {
            traffic::remember(b, &mut now);
            let _ = fs::rename(state, &older);
        }
        let _ = replace_file(state, &traffic::encode(&now));
    }
    drop(lock);
    traffic
}

// ---- provider name ----

/// "13335 | US | arin | 2010-07-14 | CLOUDFLARENET - Cloudflare, Inc., US"
pub fn provider_name(record: &str) -> Option<String> {
    let name = record.rsplit('|').next()?.trim();
    let name = name.rsplit_once(", ").filter(|(_, country)| country.len() == 2).map_or(name, |(n, _)| n);
    let name = name.split_once(" - ").map_or(name, |(_, long)| long);
    (!name.is_empty()).then(|| name.to_string())
}

fn look_up_provider() -> Option<String> {
    // Prefer the router's own public WAN IPv4; if behind NAT/CGNAT, ask Cloudflare,
    // then ask Team Cymru which network that address belongs to.
    let cloudflare = SocketAddr::from((Ipv4Addr::new(1, 1, 1, 1), 53));
    let resolver = SocketAddr::from((Ipv4Addr::LOCALHOST, 53));
    let address: Ipv4Addr = crate::collect::public_ipv4()
        .or_else(|| dns::txt(cloudflare, "whoami.cloudflare", dns::CHAOS)?.parse().ok())?;
    let [a, b, c, d] = address.octets();
    let origin = dns::txt(resolver, &format!("{d}.{c}.{b}.{a}.origin.asn.cymru.com"), dns::IN)?;
    let asn: u32 = origin.split_whitespace().next()?.parse().ok()?;
    provider_name(&dns::txt(resolver, &format!("AS{asn}.asn.cymru.com"), dns::IN)?)
}

/// The name found last time, and whether it is time to ask again (answered yes
/// once: the caller asks, the stamp keeps others from doing the same).
pub fn stored_provider(name: &str, stamp: &str, now: u64) -> (Option<String>, bool) {
    let known = fs::read_to_string(name).ok().filter(|n| !n.is_empty());
    let until = fs::read_to_string(stamp).ok().and_then(|s| s.parse::<u64>().ok());
    let due = until.is_none_or(|until| now >= until);
    if due {
        let _ = replace_file(stamp, &(now + 30).to_string());
    }
    (known, due)
}

/// A provider rarely changes: checked once a day, written only when it did.
pub fn keep_provider(name: &str, stamp: &str, now: u64, found: Option<String>) {
    let wait = if found.is_some() { 86_400 } else { 30 };
    if let Some(found) = found {
        if fs::read_to_string(name).ok().as_deref() != Some(&found) {
            let _ = replace_file(name, &found);
        }
    }
    let _ = replace_file(stamp, &(now + wait).to_string());
}

/// Never waits for the network: a stale name is refreshed by a process of its
/// own (`topologifi provider`), which the next picture then shows.
pub fn provider() -> Option<String> {
    let (known, due) = stored_provider(PROVIDER_NAME, PROVIDER_STAMP, uptime_ms() / 1000);
    if due {
        // Nothing may stay connected to rpcd, or it waits for the lookup.
        if let Ok(program) = std::env::current_exe() {
            let _ = Command::new(program)
                .arg("provider")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
    known
}

pub fn refresh_provider() {
    let found = look_up_provider();
    keep_provider(PROVIDER_NAME, PROVIDER_STAMP, uptime_ms() / 1000, found);
}
