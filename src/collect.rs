//! Reads the router state. Read-only: netlink dumps, sysfs and config files.
//! A source that is missing or fails just leaves its part of the snapshot empty.

use crate::model::*;
use crate::netlink::{self as nl, attributes, Socket};
use crate::tree::{self, Options};
use crate::{alias, ethtool, sources, uci};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

const RTM_GETLINK: u16 = 18;
const RTM_GETADDR: u16 = 22;
const RTM_GETROUTE: u16 = 26;
const RTM_GETNEIGH: u16 = 30;
const AF_INET: u8 = 2;
const AF_INET6: u8 = 10;

const NUD_REACHABLE: u16 = 0x02;
const NUD_DELAY: u16 = 0x08;
const NUD_PROBE: u16 = 0x10;
const NUD_NOARP: u16 = 0x40;

const NL80211_CMD_GET_INTERFACE: u8 = 5;
const NL80211_CMD_GET_STATION: u8 = 17;
const NL80211_ATTR_IFINDEX: u16 = 3;
const NL80211_ATTR_IFNAME: u16 = 4;
const NL80211_ATTR_IFTYPE: u16 = 5;
const NL80211_ATTR_MAC: u16 = 6;
const NL80211_ATTR_STA_INFO: u16 = 21;
const NL80211_ATTR_WIPHY_FREQ: u16 = 38;
const NL80211_ATTR_SSID: u16 = 52;
const NL80211_IFTYPE_AP: u32 = 3;
const NL80211_IFTYPE_AP_VLAN: u32 = 4;
const STA_SIGNAL: u16 = 7;
const STA_TX_BITRATE: u16 = 8;
const RATE_BITRATE: u16 = 1;
const RATE_BITRATE32: u16 = 5;

fn read_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn mac_value(value: &[u8]) -> Option<Mac> {
    value.try_into().ok()
}

fn ip_value(value: &[u8]) -> Option<IpAddr> {
    match value.len() {
        4 => Some(IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(value).ok()?))),
        16 => Some(IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(value).ok()?))),
        _ => None,
    }
}

/// An RTM_NEWLINK message: index, the link as far as netlink knows it, and the
/// index of its bridge.
pub fn parse_link(message: &[u8]) -> Option<(u32, Link, Option<u32>)> {
    const IFLA_ADDRESS: u16 = 1;
    const IFLA_IFNAME: u16 = 3;
    const IFLA_MASTER: u16 = 10;
    const IFF_LOWER_UP: u32 = 0x10000;

    let header = message.get(..16)?;
    let index = u32::from_ne_bytes(header[4..8].try_into().unwrap());
    let flags = u32::from_ne_bytes(header[8..12].try_into().unwrap());
    let mut link = Link { up: flags & IFF_LOWER_UP != 0, ..Link::default() };
    let mut master = None;
    for (kind, value) in attributes(&message[16..]) {
        match kind {
            IFLA_ADDRESS => link.mac = mac_value(value),
            IFLA_IFNAME => link.name = nl::text(value),
            IFLA_MASTER => master = nl::u32_value(value),
            _ => {}
        }
    }
    Some((index, link, master))
}

/// Links by interface index.
fn links(socket: &mut Socket) -> io::Result<HashMap<u32, Link>> {
    let mut found = HashMap::new();
    let mut masters = HashMap::new();
    for message in socket.request(RTM_GETLINK, nl::F_REQUEST | nl::F_DUMP, &[0u8; 16])? {
        let Some((index, mut link, master)) = parse_link(&message) else { continue };
        if let Some(master) = master {
            masters.insert(index, master);
        }
        let sys = format!("/sys/class/net/{}", link.name);
        link.speed_mbps = read_trimmed(format!("{sys}/speed")).and_then(|s| s.parse::<u32>().ok()).filter(|&s| s > 0);
        // Not a radio and not the internal link between CPU and switch chip.
        let has = |entry: &str| Path::new(&format!("{sys}/{entry}")).exists();
        link.physical = has("device") && !has("phy80211") && !has("dsa");
        // Asked only about a slow cable: is the other end to blame, or the wire?
        if link.physical && link.up && link.speed_mbps.is_some_and(|s| s <= 100) {
            link.peer_mbps = ethtool::peer_speed(&link.name);
        }
        found.insert(index, link);
    }
    for (index, master) in masters {
        let name = found.get(&master).map(|l| l.name.clone());
        if let Some(link) = found.get_mut(&index) {
            link.master = name;
        }
    }
    Ok(found)
}

/// One `struct __fdb_entry` is 16 bytes: MAC, port number (low byte), is_local,
/// age, port number (high byte), padding. Returns `(mac, port number)` of the
/// learned entries.
pub fn parse_brforward(data: &[u8]) -> Vec<(Mac, u16)> {
    data.as_chunks::<16>()
        .0
        .iter()
        .filter(|e| e[7] == 0)
        .map(|e| (e[0..6].try_into().unwrap(), u16::from_le_bytes([e[6], e[12]])))
        .collect()
}

/// The bridge table from sysfs. The netlink dump of the same table also reads
/// the switch chip of the MT6000 and takes ~120 ms; this takes 0.1 ms.
fn bridge_table(bridge: &str) -> Vec<FdbEntry> {
    let base = format!("/sys/class/net/{bridge}");
    let Ok(ports) = fs::read_dir(format!("{base}/brif")) else { return Vec::new() };
    let mut names = HashMap::new();
    for port in ports.flatten() {
        let name = port.file_name().to_string_lossy().into_owned();
        let number = read_trimmed(port.path().join("port_no"))
            .and_then(|s| u16::from_str_radix(s.trim_start_matches("0x"), 16).ok());
        if let Some(number) = number {
            names.insert(number, name);
        }
    }
    let data = fs::read(format!("{base}/brforward")).unwrap_or_default();
    parse_brforward(&data)
        .into_iter()
        .filter_map(|(mac, number)| {
            Some(FdbEntry { mac, port: names.get(&number)?.clone(), bridge: bridge.to_string() })
        })
        .collect()
}

/// An RTM_NEWNEIGH message: interface index, MAC, address, answered recently.
pub fn parse_neighbour(message: &[u8]) -> Option<(u32, Mac, IpAddr, bool)> {
    const NDA_DST: u16 = 1;
    const NDA_LLADDR: u16 = 2;
    let header = message.get(..12)?;
    let index = u32::from_ne_bytes(header[4..8].try_into().unwrap());
    let state = u16::from_ne_bytes(header[8..10].try_into().unwrap());
    if state & NUD_NOARP != 0 {
        return None;
    }
    let (mut mac, mut address) = (None, None);
    for (kind, value) in attributes(&message[12..]) {
        match kind {
            NDA_DST => address = ip_value(value),
            NDA_LLADDR => mac = mac_value(value),
            _ => {}
        }
    }
    Some((index, mac?, address?, state & (NUD_REACHABLE | NUD_DELAY | NUD_PROBE) != 0))
}

fn neighbours(socket: &mut Socket, links: &HashMap<u32, Link>) -> Vec<Neighbour> {
    let mut found = Vec::new();
    for family in [AF_INET, AF_INET6] {
        let mut request = [0u8; 12];
        request[0] = family;
        for message in socket.request(RTM_GETNEIGH, nl::F_REQUEST | nl::F_DUMP, &request).unwrap_or_default() {
            let Some((index, mac, address, fresh)) = parse_neighbour(&message) else { continue };
            let Some(link) = links.get(&index) else { continue };
            found.push(Neighbour { mac, address, device: link.name.clone(), fresh });
        }
    }
    found
}

/// An RTM_NEWROUTE message, if it is a unicast default route of the main table:
/// interface index, gateway, metric.
pub fn parse_default_route(message: &[u8]) -> Option<(u32, Option<IpAddr>, u32)> {
    const RTA_OIF: u16 = 4;
    const RTA_GATEWAY: u16 = 5;
    const RTA_PRIORITY: u16 = 6;
    const MAIN_TABLE: u8 = 254;
    const UNICAST: u8 = 1;
    // family, dst_len, src_len, tos, table, protocol, scope, type
    if message.len() < 12 || message[1] != 0 || message[4] != MAIN_TABLE || message[7] != UNICAST {
        return None;
    }
    let (mut index, mut gateway, mut metric) = (None, None, 0);
    for (kind, value) in attributes(&message[12..]) {
        match kind {
            RTA_OIF => index = nl::u32_value(value),
            RTA_GATEWAY => gateway = ip_value(value),
            RTA_PRIORITY => metric = nl::u32_value(value).unwrap_or(0),
            _ => {}
        }
    }
    Some((index?, gateway, metric))
}

/// Unicast default routes of the main table, IPv4 if there is any.
fn default_routes(socket: &mut Socket, links: &HashMap<u32, Link>) -> Vec<DefaultRoute> {
    for family in [AF_INET, AF_INET6] {
        let mut request = [0u8; 12];
        request[0] = family;
        let mut found = Vec::new();
        for message in socket.request(RTM_GETROUTE, nl::F_REQUEST | nl::F_DUMP, &request).unwrap_or_default() {
            let Some((index, gateway, metric)) = parse_default_route(&message) else { continue };
            let Some(link) = links.get(&index) else { continue };
            found.push(DefaultRoute { device: link.name.clone(), gateway, metric });
        }
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// An RTM_NEWADDR message: interface index and address.
pub fn parse_address(message: &[u8]) -> Option<(u32, IpAddr)> {
    const IFA_ADDRESS: u16 = 1;
    const IFA_LOCAL: u16 = 2;
    let index = u32::from_ne_bytes(message.get(4..8)?.try_into().unwrap());
    let (mut address, mut local) = (None, None);
    for (kind, value) in attributes(message.get(8..)?) {
        match kind {
            IFA_ADDRESS => address = ip_value(value),
            IFA_LOCAL => local = ip_value(value),
            _ => {}
        }
    }
    Some((index, local.or(address)?))
}

fn address_of(socket: &mut Socket, index: u32) -> Option<IpAddr> {
    let mut request = [0u8; 8];
    request[0] = AF_INET;
    let messages = socket.request(RTM_GETADDR, nl::F_REQUEST | nl::F_DUMP, &request).ok()?;
    messages.iter().filter_map(|m| parse_address(m)).find(|(i, _)| *i == index).map(|(_, a)| a)
}

pub fn routable_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let cgnat = a == 100 && (b & 0xc0) == 64;
    let benchmark = a == 198 && (b & 0xfe) == 18;
    let doc = (a == 192 && b == 0 && c == 2)
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113);
    crate::traffic::internet(&IpAddr::V4(ip)) && !cgnat && !benchmark && !doc
}

/// Public IPv4 address of the default-route interface, if the router itself has one.
pub fn public_ipv4() -> Option<Ipv4Addr> {
    let mut socket = Socket::open(nl::ROUTE).ok()?;
    let by_index = links(&mut socket).ok()?;
    let route = default_routes(&mut socket, &by_index).into_iter().min_by_key(|r| r.metric)?;
    let (&index, _) = by_index.iter().find(|(_, l)| l.name == route.device)?;
    match address_of(&mut socket, index)? {
        IpAddr::V4(ip) if routable_ipv4(ip) => Some(ip),
        _ => None,
    }
}

fn genl_header(command: u8) -> Vec<u8> {
    vec![command, 1, 0, 0]
}

fn nl80211_family(socket: &mut Socket) -> Option<u16> {
    const GENL_ID_CTRL: u16 = 16;
    const CTRL_CMD_GETFAMILY: u8 = 3;
    const CTRL_ATTR_FAMILY_ID: u16 = 1;
    const CTRL_ATTR_FAMILY_NAME: u16 = 2;
    let mut request = genl_header(CTRL_CMD_GETFAMILY);
    request.extend(nl::attribute(CTRL_ATTR_FAMILY_NAME, b"nl80211\0"));
    let answer = socket.request(GENL_ID_CTRL, nl::F_REQUEST, &request).ok()?;
    let id = attributes(answer.first()?.get(4..)?)
        .find(|(kind, _)| *kind == CTRL_ATTR_FAMILY_ID)
        .and_then(|(_, v)| nl::u16_value(v));
    id
}

pub fn parse_station(message: &[u8]) -> Option<Station> {
    let mut mac = None;
    let mut signal_dbm = None;
    let mut tx_rate = None;
    for (kind, value) in attributes(message.get(4..)?) {
        match kind {
            NL80211_ATTR_MAC => mac = mac_value(value),
            NL80211_ATTR_STA_INFO => {
                for (kind, value) in attributes(value) {
                    match kind {
                        STA_SIGNAL => signal_dbm = value.first().map(|&b| b as i8),
                        STA_TX_BITRATE => {
                            let mut narrow = None;
                            let mut wide = None;
                            for (kind, value) in attributes(value) {
                                match kind {
                                    RATE_BITRATE => narrow = nl::u16_value(value).map(u32::from),
                                    RATE_BITRATE32 => wide = nl::u32_value(value),
                                    _ => {}
                                }
                            }
                            tx_rate = wide.or(narrow);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Some(Station { mac: mac?, signal_dbm, tx_rate, via: None })
}

/// Access point interfaces and their associated stations.
fn radios() -> Vec<Radio> {
    let Ok(mut socket) = Socket::open(nl::GENERIC) else { return Vec::new() };
    let Some(family) = nl80211_family(&mut socket) else { return Vec::new() };
    let interfaces = socket
        .request(family, nl::F_REQUEST | nl::F_DUMP, &genl_header(NL80211_CMD_GET_INTERFACE))
        .unwrap_or_default();
    let mut found: Vec<Radio> = Vec::new();
    let mut wds: Vec<Radio> = Vec::new();
    for message in interfaces {
        let Some(body) = message.get(4..) else { continue };
        let mut radio = Radio::default();
        let (mut index, mut iftype) = (None, None);
        for (kind, value) in attributes(body) {
            match kind {
                NL80211_ATTR_IFINDEX => index = nl::u32_value(value),
                NL80211_ATTR_IFNAME => radio.ifname = nl::text(value),
                NL80211_ATTR_IFTYPE => iftype = nl::u32_value(value),
                NL80211_ATTR_WIPHY_FREQ => radio.frequency_mhz = nl::u32_value(value).unwrap_or(0),
                NL80211_ATTR_SSID => radio.ssid = String::from_utf8_lossy(value).into_owned(),
                _ => {}
            }
        }
        let (Some(index), Some(iftype @ (NL80211_IFTYPE_AP | NL80211_IFTYPE_AP_VLAN))) = (index, iftype) else {
            continue;
        };
        let mut request = genl_header(NL80211_CMD_GET_STATION);
        request.extend(nl::attribute(NL80211_ATTR_IFINDEX, &index.to_ne_bytes()));
        radio.stations = socket
            .request(family, nl::F_REQUEST | nl::F_DUMP, &request)
            .unwrap_or_default()
            .iter()
            .filter_map(|m| parse_station(m))
            .collect();
        if iftype == NL80211_IFTYPE_AP {
            found.push(radio);
        } else {
            wds.push(radio);
        }
    }
    // A WDS station has an interface of its own; it belongs to its access point.
    for extra in wds {
        let Some((parent, _)) = extra.ifname.split_once(".sta") else { continue };
        let Some(radio) = found.iter_mut().find(|r| r.ifname == parent) else { continue };
        for mut station in extra.stations {
            radio.stations.retain(|s| s.mac != station.mac);
            station.via = Some(extra.ifname.clone());
            radio.stations.push(station);
        }
    }
    found
}

fn config(name: &str) -> Vec<uci::Section> {
    uci::parse(&fs::read_to_string(format!("/etc/config/{name}")).unwrap_or_default())
}

/// `<expiry> <mac> <address> <name> <client id>` per line.
pub fn parse_leases(text: &str) -> Vec<Lease> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace().skip(1);
            let mac = parse_mac(fields.next()?)?;
            let address = fields.next()?.parse().ok()?;
            let name = fields.next()?.to_string();
            Some(Lease { mac, address, name })
        })
        .collect()
}

pub fn static_hosts(sections: &[uci::Section]) -> Vec<StaticHost> {
    sections
        .iter()
        .filter(|s| s.kind == "host")
        .map(|s| StaticHost {
            macs: s.list("mac").iter().filter_map(|m| parse_mac(m)).collect(),
            address: s.get("ip").and_then(|a| a.parse().ok()),
            name: s.get("name").unwrap_or_default().to_string(),
        })
        .collect()
}

pub fn interfaces(sections: &[uci::Section]) -> Vec<Interface> {
    sections
        .iter()
        .filter(|s| s.kind == "interface" && s.get("disabled") != Some("1"))
        .map(|s| Interface {
            name: s.name.clone(),
            device: s.get("device").unwrap_or_default().to_string(),
            proto: s.get("proto").unwrap_or_default().to_string(),
            gateway: s.get("gateway").is_some_and(|g| g != "0.0.0.0"),
            metric: s.get("metric").and_then(|m| m.parse().ok()).unwrap_or(0),
        })
        .filter(|i| !i.device.is_empty() && !i.device.starts_with('@') && i.device != "lo")
        .collect()
}

pub fn bridge_vlans(sections: &[uci::Section]) -> Vec<BridgeVlan> {
    sections
        .iter()
        .filter(|s| s.kind == "bridge-vlan")
        .filter_map(|s| {
            Some(BridgeVlan {
                bridge: s.get("device")?.to_string(),
                vlan: s.get("vlan")?.to_string(),
                // "lan1:u*" is port lan1, untagged, primary VLAN.
                ports: s.list("ports").iter().map(|p| p.split(':').next().unwrap_or(p).to_string()).collect(),
            })
        })
        .collect()
}

/// Every dnsmasq instance may keep its own lease file.
fn leases(dhcp: &[uci::Section]) -> Vec<Lease> {
    let mut files: Vec<&str> = dhcp
        .iter()
        .filter(|s| s.kind == "dnsmasq")
        .map(|s| s.get("leasefile").unwrap_or("/tmp/dhcp.leases"))
        .collect();
    if files.is_empty() {
        files.push("/tmp/dhcp.leases");
    }
    files.sort_unstable();
    files.dedup();
    files.iter().flat_map(|f| parse_leases(&fs::read_to_string(f).unwrap_or_default())).collect()
}

/// Pictures the owner put on the router, by name: "<host name or mac>.png".
fn pictures() -> Vec<String> {
    let Ok(entries) = fs::read_dir("/www/luci-static/resources/topologifi/devices") else { return Vec::new() };
    entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()
}

/// Devices without a name, the ones now away included: their maker names them.
pub fn unnamed(s: &Snapshot) -> Vec<Mac> {
    let mut named: HashSet<Mac> = s.leases.iter().filter(|l| !l.name.is_empty() && l.name != "*").map(|l| l.mac).collect();
    named.extend(s.hosts.iter().filter(|h| !h.name.is_empty()).flat_map(|h| h.macs.iter().copied()));
    named.extend(s.aliases.iter().filter(|a| !a.name.is_empty()).map(|a| a.mac));
    let mut seen: Vec<Mac> = s.fdb.iter().map(|e| e.mac).chain(s.neighbours.iter().map(|n| n.mac)).collect();
    seen.extend(s.radios.iter().flat_map(|r| r.stations.iter().map(|st| st.mac)));
    seen.extend(s.leases.iter().map(|l| l.mac));
    seen.extend(s.hosts.iter().flat_map(|h| h.macs.iter().copied()));
    // A locally administered (random) address has no vendor.
    seen.retain(|m| m[0] & 3 == 0 && !named.contains(m));
    seen
}

/// Everything the picture needs; the optional parts only when `o` shows them.
pub fn snapshot(o: &Options) -> io::Result<Snapshot> {
    let mut socket = Socket::open(nl::ROUTE)?;
    let by_index = links(&mut socket)?;
    let dhcp = config("dhcp");
    let network = config("network");
    let interfaces = interfaces(&network);
    let lan_address = interfaces
        .iter()
        .find(|i| i.name == "lan")
        .and_then(|i| by_index.iter().find(|(_, l)| l.name == i.device))
        .and_then(|(&index, _)| address_of(&mut socket, index));

    let mut s = Snapshot {
        hostname: read_trimmed("/proc/sys/kernel/hostname").unwrap_or_default(),
        model: read_trimmed("/tmp/sysinfo/model").unwrap_or_default(),
        fdb: by_index
            .values()
            .filter(|l| Path::new(&format!("/sys/class/net/{}/bridge", l.name)).exists())
            .flat_map(|l| bridge_table(&l.name))
            .collect(),
        neighbours: neighbours(&mut socket, &by_index),
        routes: default_routes(&mut socket, &by_index),
        radios: radios(),
        leases: leases(&dhcp),
        hosts: static_hosts(&dhcp),
        interfaces,
        bridge_vlans: bridge_vlans(&network),
        pictures: pictures(),
        aliases: alias::read(),
        lldp: sources::lldp(),
        lan_address,
        links: by_index.into_values().collect(),
        ..Snapshot::default()
    };
    s.remotes = crate::remote::collect(&s);
    s.nests = crate::remote::nests();
    s.vendors = sources::vendors(&unnamed(&s));
    if o.vpn {
        s.tunnels = sources::wireguard(&network);
        s.tunnels.extend(sources::tailscale());
        s.tunnels.extend(sources::docker());
    }
    if o.infra {
        s.events = sources::events();
    }
    // Measured even when not shown: switching it on then has numbers at once.
    // Not with a huge connection table, where each reading costs real time.
    let crowded = read_trimmed("/proc/sys/net/netfilter/nf_conntrack_count")
        .and_then(|n| n.parse::<u32>().ok())
        .is_some_and(|n| n > 4_000);
    if let Some(uplink) = tree::uplink_device(&s).filter(|_| o.traffic || !crowded) {
        let home = tree::home_addresses(&s);
        s.traffic = Some(sources::traffic(&uplink, &home));
    }
    if o.provider {
        s.provider = sources::provider();
    }
    Ok(s)
}
