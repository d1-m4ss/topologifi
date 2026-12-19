//! Access points and switches elsewhere on the LAN.
//!
//! Access points are OpenWrt boxes: they are polled over SSH with the tools
//! already on them (`ubus`, hostapd). Switches cannot run such a poll, so a
//! collector may write `/tmp/topologifi.remotes` with their ports and MAC
//! tables, or LLDP may at least name them. Everything here is optional: a
//! missing key, program or file just leaves that part of the map out.

use crate::json::{self, Value};
use crate::model::*;
use crate::sources;
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::IpAddr;
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, SystemTime};

const SSH_KEY: &str = "/root/.ssh/topologifi_ed25519";
const FEED: &str = "/tmp/topologifi.remotes";
const FEED_STATIC: &str = "/etc/topologifi.remotes";
const NESTS: &str = "/tmp/topologifi.nests";
const CACHE_AGE: Duration = Duration::from_secs(8);
const SSH_LIMIT: Duration = Duration::from_secs(4);
const RPC_LIMIT: Duration = Duration::from_secs(3);
const SID: &str = "00000000000000000000000000000000";

/// The command an OpenWrt access point is asked; its answer is parsed below.
/// The `ubus` blob of `network.wireless` contains the PSK, so only the fields
/// this module keeps are ever stored: never the whole answer.
fn agent_command() -> &'static str {
    "printf 'H=%s\\n' \"$(cat /proc/sys/kernel/hostname 2>/dev/null)\"; \
     printf 'M=%s\\n' \"$(cat /tmp/sysinfo/model 2>/dev/null)\"; \
     printf 'X=%s\\n' \"$(cat /sys/class/net/br-lan/address 2>/dev/null)\"; \
     printf 'W='; ubus call network.wireless status 2>/dev/null | tr -d '\\n\\t'; printf '\\n'; \
     for r in $(ubus list 2>/dev/null | grep '^hostapd\\.'); do \
       printf 'C=%s ' \"$r\"; ubus call \"$r\" get_clients 2>/dev/null | tr -d '\\n\\t'; printf '\\n'; \
     done"
}

fn is_ap_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if n.is_empty() || n == "*" {
        return false;
    }
    n.starts_with("wifi-")
        || n.starts_with("wifi_")
        || n.starts_with("ap-")
        || n.starts_with("ap_")
        || n.contains("access-point")
        || n.contains("accesspoint")
        || n.contains("unifi")
}

fn is_switch_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("switch")
        || n.starts_with("sw-")
        || n.starts_with("sw_")
        || n.starts_with("tl-sg")
        || n.starts_with("gs3")
}

fn cache_path(ip: &IpAddr) -> String {
    format!("/tmp/topologifi.ap.{ip}")
}

fn stale(path: &str) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .is_some_and(|age| age > CACHE_AGE)
}

/// Candidate access points and switches from the leases and static hosts.
fn candidates(s: &Snapshot) -> Vec<(String, IpAddr, Option<Mac>, RemoteKind)> {
    let mut found: Vec<(String, IpAddr, Option<Mac>, RemoteKind)> = Vec::new();
    let mut seen: HashSet<IpAddr> = HashSet::new();
    let mut add = |name: &str, address: IpAddr, mac: Option<Mac>, kind: RemoteKind| {
        if address.is_ipv4() && seen.insert(address) {
            found.push((name.to_string(), address, mac, kind));
        }
    };
    for lease in &s.leases {
        if is_ap_name(&lease.name) {
            add(&lease.name, lease.address, Some(lease.mac), RemoteKind::AccessPoint);
        } else if is_switch_name(&lease.name) {
            add(&lease.name, lease.address, Some(lease.mac), RemoteKind::Switch);
        }
    }
    for host in &s.hosts {
        if let Some(address) = host.address {
            let mac = host.macs.first().copied();
            if is_ap_name(&host.name) {
                add(&host.name, address, mac, RemoteKind::AccessPoint);
            } else if is_switch_name(&host.name) {
                add(&host.name, address, mac, RemoteKind::Switch);
            }
        }
    }
    // Names the router resolves locally but hands out by another mechanism: /etc/hosts and
    // the extra host files dnsmasq is told to read (`option addnhosts` in /etc/config/dhcp).
    let mut files = vec!["/etc/hosts".to_string()];
    let dhcp = fs::read_to_string("/etc/config/dhcp").unwrap_or_default();
    for section in crate::uci::parse(&dhcp).iter().filter(|s| s.kind == "dnsmasq") {
        files.extend(section.list("addnhosts").into_iter().map(str::to_string));
    }
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let mut words = line.split('#').next().unwrap_or_default().split_whitespace();
            let Some(address) = words.next().and_then(|a| a.parse::<IpAddr>().ok()) else {
                continue;
            };
            let Some(neighbour) = s.neighbours.iter().find(|n| n.address == address) else {
                continue;
            };
            for name in words.filter(|w| !w.contains('.')) {
                if is_ap_name(name) {
                    add(name, address, Some(neighbour.mac), RemoteKind::AccessPoint);
                } else if is_switch_name(name) {
                    add(name, address, Some(neighbour.mac), RemoteKind::Switch);
                }
            }
        }
    }
    found
}

fn ssh(address: IpAddr) -> String {
    let target = format!("root@{address}");
    sources::run(
        "/usr/bin/ssh",
        &["-y", "-i", SSH_KEY, "-o", "ConnectTimeout=3", "-o", "StrictHostKeyChecking=no", &target, agent_command()],
        SSH_LIMIT,
    )
}

fn poll(address: IpAddr) -> String {
    let path = cache_path(&address);
    if !stale(&path) {
        if let Ok(text) = fs::read_to_string(&path) {
            return text;
        }
    }
    let text = redact(&ssh(address));
    if !text.is_empty() {
        let _ = fs::write(&path, &text);
    }
    text
}

/// One JSON-RPC call to the AP's ubus HTTP endpoint.
fn ubus(address: IpAddr, object: &str, method: &str, args: &str) -> Option<Value> {
    let body = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"call\",\"params\":[\"{SID}\",\"{object}\",\"{method}\",{args}]}}"
    );
    let request = format!(
        "POST /ubus HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let socket = SocketAddr::new(address, 80);
    let mut stream = TcpStream::connect_timeout(&socket, RPC_LIMIT).ok()?;
    stream.set_read_timeout(Some(RPC_LIMIT)).ok()?;
    stream.write_all(request.as_bytes()).ok()?;
    let mut answer = Vec::new();
    stream.take(1 << 20).read_to_end(&mut answer).ok()?;
    let text = String::from_utf8_lossy(&answer);
    if !text.starts_with("HTTP/1.1 200") && !text.starts_with("HTTP/1.0 200") {
        return None;
    }
    let body = text.split_once("\r\n\r\n")?.1;
    let body =
        if text.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_string() };
    let parsed = json::parse(&body)?;
    let result = parsed.get("result")?.items();
    if number(result.first()).is_some_and(|code| code == 0.0) {
        result.get(1).cloned()
    } else {
        None
    }
}

/// uhttpd answers with chunked transfer encoding; join the chunks.
fn dechunk(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((line, tail)) = rest.split_once("\r\n") {
        let Ok(size) = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16) else {
            break;
        };
        if size == 0 {
            break;
        }
        let Some(chunk) = tail.get(..size) else { break };
        out.push_str(chunk);
        rest = tail.get(size + 2..).unwrap_or_default();
    }
    out
}

/// An access point read over ubus HTTP: no SSH and no PSK.
fn rpc_ap(name: &str, address: IpAddr) -> Option<Remote> {
    let board = ubus(address, "system", "board", "{}")?;
    let host = {
        let h = text(board.get("hostname"));
        if h.is_empty() {
            name.to_string()
        } else {
            h
        }
    };
    let model = text(board.get("model"));
    let mac = text(ubus(address, "network.device", "status", "{\"name\":\"br-lan\"}")?.get("macaddr"))
        .parse()
        .ok()
        .and_then(|m: String| parse_mac(&m));
    let devices = ubus(address, "iwinfo", "devices", "{}")?
        .get("devices")
        .map(Value::items)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::str)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let mut radios = Vec::new();
    for ifname in devices {
        let info = ubus(address, "iwinfo", "info", &format!("{{\"device\":\"{ifname}\"}}"))?;
        if text(info.get("mode")) != "Master" {
            continue;
        }
        let ssid = text(info.get("ssid"));
        if ssid.is_empty() {
            continue;
        }
        let frequency = number(info.get("frequency")).map(|f| f as u32).unwrap_or(0);
        let mut stations = Vec::new();
        if let Some(clients) = ubus(address, &format!("hostapd.{ifname}"), "get_clients", "{}")
            .and_then(|blob| blob.get("clients").cloned())
        {
            for (station_mac, station_info) in clients.members() {
                if station_info.get("assoc").is_some_and(|a| a == &Value::Bool(false)) {
                    continue;
                }
                if let Some(station) = station(station_mac, station_info) {
                    stations.push(station);
                }
            }
        }
        radios.push(Radio { ifname, ssid, frequency_mhz: frequency, stations });
    }
    let remote = Remote {
        name: host,
        kind: RemoteKind::AccessPoint,
        mac,
        address: Some(address),
        model,
        uplink: None,
        ports: swconfig_ports(address),
        radios,
    };
    Some(remote)
}

/// The AP's own switch chip, if it has one (MikroTik hAP, many Atheros boards).
/// BusyBox has no `bridge` command, but swconfig exposes the ARL table.
fn swconfig_ports(address: IpAddr) -> Vec<RemotePort> {
    let target = format!("root@{address}");
    let command = "n=$(swconfig dev switch0 help 2>/dev/null | sed -n 's/.*ports: \\([0-9]*\\).*/\\1/p'); \
        i=1; while [ \"$i\" -lt \"$n\" ]; do echo P$i; swconfig dev switch0 port $i get link 2>/dev/null; i=$((i+1)); done; \
        echo ARL; swconfig dev switch0 show 2>/dev/null | grep 'Port [0-9]*: MAC'";
    let answer = sources::run(
        "/usr/bin/ssh",
        &["-y", "-i", SSH_KEY, "-o", "ConnectTimeout=3", "-o", "StrictHostKeyChecking=no", &target, command],
        SSH_LIMIT,
    );
    if answer.is_empty() {
        return Vec::new();
    }
    let mut ports: Vec<RemotePort> = Vec::new();
    let mut current = 0usize;
    for line in answer.lines() {
        let line = line.trim();
        if let Some(number) = line.strip_prefix('P').and_then(|n| n.parse::<usize>().ok()) {
            current = number;
            if !ports.iter().any(|p| p.name == format!("ether{number}")) {
                ports.push(RemotePort {
                    name: format!("ether{number}"),
                    up: false,
                    speed_mbps: None,
                    macs: Vec::new(),
                });
            }
            continue;
        }
        if let Some(at) = line.find("link:") {
            let rest = &line[at + 5..];
            if let Some(port) = ports.iter_mut().find(|p| p.name == format!("ether{current}")) {
                port.up = rest.starts_with("up");
                port.speed_mbps = line
                    .split_whitespace()
                    .find_map(|w| w.strip_prefix("speed:"))
                    .and_then(|s| s.trim_end_matches("baseT").parse::<u32>().ok());
            }
            continue;
        }
        let Some((port, mac)) = line.strip_prefix("Port ").and_then(|rest| rest.split_once(": MAC ")) else {
            continue;
        };
        let Ok(number) = port.parse::<usize>() else {
            continue;
        };
        // Port 0 is the CPU/uplink inside the switch; it is not a socket.
        if number == 0 {
            continue;
        }
        let Some(mac) = parse_mac(mac) else { continue };
        let name = format!("ether{number}");
        if let Some(entry) = ports.iter_mut().find(|p| p.name == name) {
            entry.macs.push(mac);
        } else {
            ports.push(RemotePort { name, up: true, speed_mbps: None, macs: vec![mac] });
        }
    }
    // Port 6 on some boards is a second CPU link at 10 Mbit/s, not a socket.
    ports.retain(|p| !p.macs.is_empty() || p.speed_mbps.is_some_and(|s| s >= 100));
    ports
}

/// The wireless blob contains the PSK. It is never needed here, so its value is
/// blanked before the answer is cached or parsed.
fn redact(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '"' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < chars.len() && chars[end] != '"' {
            end += 1;
        }
        if end >= chars.len() {
            out.extend(chars[i..].iter());
            break;
        }
        let key: String = chars[i + 1..end].iter().collect();
        out.push('"');
        out.push_str(&key);
        out.push('"');
        i = end + 1;
        let lower = key.to_ascii_lowercase();
        if !(lower.contains("key") || lower.contains("password") || lower.contains("psk")) {
            continue;
        }
        while i < chars.len() && (chars[i] == ':' || chars[i].is_whitespace()) {
            out.push(chars[i]);
            i += 1;
        }
        if i < chars.len() && chars[i] == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push('"');
        }
    }
    out
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn text(value: Option<&Value>) -> String {
    value.and_then(Value::str).unwrap_or_default().to_string()
}

fn frequency(band: &str, channel: u32) -> u32 {
    match band {
        "2g" => match channel {
            14 => 2484,
            1..=13 => 2407 + channel * 5,
            _ => 2437,
        },
        "5g" => 5000 + channel * 5,
        "6g" => 5950 + channel * 5,
        _ => 0,
    }
}

/// SSIDs and radios of one `network.wireless status` answer.
fn radios(blob: &Value) -> Vec<Radio> {
    let mut found = Vec::new();
    for (_, radio) in blob.members() {
        let config = radio.get("config");
        let band = text(config.and_then(|c| c.get("band")));
        for interface in radio.get("interfaces").map(Value::items).unwrap_or_default() {
            let ifname = text(interface.get("ifname"));
            let cfg = interface.get("config");
            let ssid = text(cfg.and_then(|c| c.get("ssid")));
            let mode = text(cfg.and_then(|c| c.get("mode")));
            if ifname.is_empty() || ssid.is_empty() || (mode != "ap" && !mode.is_empty()) {
                continue;
            }
            let channel = text(config.and_then(|c| c.get("channel"))).parse().unwrap_or(0);
            found.push(Radio { ifname, ssid, frequency_mhz: frequency(&band, channel), stations: Vec::new() });
        }
    }
    found
}

fn station(mac_text: &str, info: &Value) -> Option<Station> {
    let mac = parse_mac(mac_text)?;
    let signal = number(info.get("signal")).map(|n| n.round() as i8);
    let tx = number(info.get("rate").and_then(|r| r.get("tx"))).map(|bps| (bps / 100_000.0).round() as u32);
    Some(Station { mac, signal_dbm: signal, tx_rate: tx, via: None })
}

fn parse_ap(name: &str, address: IpAddr, answer: &str) -> Option<Remote> {
    let mut host = name.to_string();
    let mut model = String::new();
    let mut mac = None;
    let mut wireless = None;
    let mut clients: Vec<(String, Value)> = Vec::new();
    for line in answer.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "H" => host = value.trim().to_string(),
            "M" => model = value.trim().to_string(),
            "X" => mac = parse_mac(value.trim()),
            "W" => wireless = json::parse(value),
            "C" => {
                let (ifname, blob) = value.trim().split_once(' ')?;
                if let Some(blob) = json::parse(blob) {
                    clients.push((ifname.to_string(), blob));
                }
            }
            _ => {}
        }
    }
    let mut remotes = radios(&wireless?);
    for (ifname, blob) in clients {
        let Some(radio) = remotes.iter_mut().find(|r| r.ifname == ifname.strip_prefix("hostapd.").unwrap_or(&ifname))
        else {
            continue;
        };
        if let Some(freq) = number(blob.get("freq")) {
            radio.frequency_mhz = freq as u32;
        }
        for (mac_text, info) in blob.get("clients").map(Value::members).unwrap_or_default() {
            if let Some(station) = station(mac_text, info) {
                radio.stations.push(station);
            }
        }
    }
    remotes.retain(|r| !r.ssid.is_empty());
    Some(Remote {
        name: host,
        kind: RemoteKind::AccessPoint,
        mac,
        address: Some(address),
        model,
        uplink: None,
        ports: Vec::new(),
        radios: remotes,
    })
}

/// A switch, access point or any other device from the small JSON feed.
fn from_feed(device: &Value) -> Option<Remote> {
    let name = text(device.get("name"));
    if name.is_empty() {
        return None;
    }
    let kind = match text(device.get("kind")).as_str() {
        "switch" => RemoteKind::Switch,
        _ => RemoteKind::AccessPoint,
    };
    let uplink = device.get("uplink").and_then(|u| {
        let port = text(u.get("port"));
        let parent = text(u.get("device"));
        (!port.is_empty()).then_some((parent, port))
    });
    let ports = device
        .get("ports")
        .map(Value::items)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| {
            let port = text(p.get("name"));
            if port.is_empty() {
                return None;
            }
            Some(RemotePort {
                name: port,
                up: p.get("up").is_some_and(Value::is_true),
                speed_mbps: number(p.get("speed_mbps")).map(|n| n as u32),
                macs: p
                    .get("macs")
                    .map(Value::items)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|m| m.str().and_then(parse_mac))
                    .collect(),
            })
        })
        .collect();
    Some(Remote {
        name,
        kind,
        mac: device.get("mac").and_then(Value::str).and_then(parse_mac),
        address: device.get("address").and_then(Value::str).and_then(|a| a.parse().ok()),
        model: text(device.get("model")),
        uplink,
        ports,
        radios: Vec::new(),
    })
}

fn feed() -> Vec<Remote> {
    let mut found = Vec::new();
    let mut texts: Vec<String> = [FEED_STATIC, FEED].iter().filter_map(|p| fs::read_to_string(p).ok()).collect();
    texts.extend(crate::collector::answers(crate::collector::Feed::Remotes));
    for text in texts {
        let Some(blob) = json::parse(&text) else {
            continue;
        };
        for device in blob.get("devices").map(Value::items).unwrap_or_default() {
            if let Some(remote) = from_feed(device) {
                merge(&mut found, remote);
            }
        }
    }
    found
}

/// Merge by name: a live poll wins over a feed entry, but the feed may add ports.
fn merge(into: &mut Vec<Remote>, mut other: Remote) {
    if let Some(existing) = into.iter_mut().find(|r| r.name == other.name) {
        if existing.mac.is_none() {
            existing.mac = other.mac;
        }
        if existing.address.is_none() {
            existing.address = other.address;
        }
        if existing.model.is_empty() {
            existing.model = other.model;
        }
        if existing.uplink.is_none() {
            existing.uplink = other.uplink.take();
        }
        if existing.ports.is_empty() {
            existing.ports = other.ports;
        }
        if existing.radios.is_empty() {
            existing.radios = other.radios;
        }
    } else {
        into.push(other);
    }
}

/// Machines that run inside another machine.
pub fn nests() -> Vec<Nest> {
    let mut texts: Vec<String> = fs::read_to_string(NESTS).into_iter().collect();
    texts.extend(crate::collector::answers(crate::collector::Feed::Nests));
    let mut found: Vec<Nest> = Vec::new();
    for body in texts {
        let Some(blob) = json::parse(&body) else { continue };
        for n in blob.get("nests").map(Value::items).unwrap_or_default() {
            let (Some(parent), Some(child)) = (text(n.get("parent")).parse().ok(), text(n.get("child")).parse().ok())
            else {
                continue;
            };
            if !found.iter().any(|f| f.child == child) {
                found.push(Nest { parent, child, kind: text(n.get("kind")) });
            }
        }
    }
    found
}

/// Every remote device we can find: polled access points, the JSON feed and
/// switches that only LLDP knows by name.
pub fn collect(s: &Snapshot) -> Vec<Remote> {
    let mut found = feed();
    let mut threads = Vec::new();
    for (name, address, mac, kind) in candidates(s) {
        if kind == RemoteKind::Switch {
            merge(&mut found, Remote { name, kind, mac, address: Some(address), ..Remote::default() });
            continue;
        }
        let handle = std::thread::spawn(move || {
            if let Some(remote) = rpc_ap(&name, address) {
                return (name, address, Some(remote));
            }
            let answer = poll(address);
            let parsed = parse_ap(&name, address, &answer);
            (name, address, parsed)
        });
        threads.push((mac, handle));
    }
    for (mac, handle) in threads {
        let Ok((name, address, parsed)) = handle.join() else {
            continue;
        };
        let remote = parsed.unwrap_or_else(|| Remote {
            name,
            kind: RemoteKind::AccessPoint,
            mac,
            address: Some(address),
            ..Remote::default()
        });
        merge(&mut found, remote);
    }
    // An AP switch port that sees another switch's own MAC is the uplink, not
    // a client port. Keep it out of the picture.
    for index in 0..found.len() {
        if found[index].kind != RemoteKind::AccessPoint {
            continue;
        }
        let own: Vec<Mac> = found.iter().enumerate().filter(|(i, _)| *i != index).filter_map(|(_, r)| r.mac).collect();
        found[index].ports.retain(|p| !p.macs.iter().any(|m| own.contains(m)));
    }
    // LLDP names a switch even when nothing can read its MAC table.
    for neighbour in &s.lldp {
        if found.iter().any(|r| r.name == neighbour.name) {
            continue;
        }
        found.push(Remote {
            name: neighbour.name.clone(),
            kind: RemoteKind::Switch,
            mac: neighbour.mac,
            address: neighbour.address,
            model: neighbour.description.clone(),
            uplink: Some((String::new(), neighbour.device.clone())),
            ports: Vec::new(),
            radios: Vec::new(),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wireless_answer_becomes_radios_and_stations() {
        let answer = "H=wifi-ap\nM=Test AP\nX=02:11:22:33:44:55\nW={\"radio0\":{\"config\":{\"band\":\"2g\",\"channel\":\"6\"},\"interfaces\":[{\"ifname\":\"phy0-ap0\",\"config\":{\"ssid\":\"home\",\"mode\":\"ap\"}}]}}\nC=hostapd.phy0-ap0 {\"freq\":2437,\"clients\":{\"aa:bb:cc:dd:ee:ff\":{\"signal\":-55,\"rate\":{\"tx\":86700000}}}}\n";
        let remote = parse_ap("wifi-ap", "192.0.2.1".parse().unwrap(), answer).unwrap();
        assert_eq!(remote.name, "wifi-ap");
        assert_eq!(remote.radios.len(), 1);
        assert_eq!(remote.radios[0].ssid, "home");
        assert_eq!(remote.radios[0].frequency_mhz, 2437);
        assert_eq!(remote.radios[0].stations.len(), 1);
        assert_eq!(remote.radios[0].stations[0].signal_dbm, Some(-55));
        assert_eq!(remote.radios[0].stations[0].tx_rate, Some(867));
    }

    #[test]
    fn feed_switch_ports_and_uplink() {
        let blob = json::parse("{\"name\":\"sw1\",\"kind\":\"switch\",\"address\":\"192.0.2.2\",\"ports\":[{\"name\":\"1\",\"up\":true,\"speed_mbps\":1000,\"macs\":[\"aa:bb:cc:dd:ee:ff\"]}],\"uplink\":{\"device\":\"sw0\",\"port\":\"5\"}}").unwrap();
        let remote = from_feed(&blob).unwrap();
        assert_eq!(remote.kind, RemoteKind::Switch);
        assert_eq!(remote.ports[0].speed_mbps, Some(1000));
        assert_eq!(remote.ports[0].macs.len(), 1);
        assert_eq!(remote.uplink, Some(("sw0".into(), "5".into())));
    }

    #[test]
    fn the_psk_is_not_written_to_the_cache() {
        let blob = "W={\"radio0\":{\"config\":{\"key\":\"secret\",\"channel\":\"6\"}}}";
        let safe = redact(blob);
        assert!(!safe.contains("secret"));
        assert!(safe.contains("\"key\":\"\""));
        assert!(safe.contains("\"channel\":\"6\""));
    }

    #[test]
    fn chunked_http_body_is_joined() {
        assert_eq!(dechunk("3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"), "abcde");
    }
}
