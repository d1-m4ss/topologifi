//! What the collector reads from the router, before any interpretation.

use crate::traffic::Traffic;
use std::collections::HashMap;
use std::net::IpAddr;

pub type Mac = [u8; 6];

pub fn format_mac(mac: &Mac) -> String {
    mac.map(|b| format!("{b:02x}")).join(":")
}

pub fn parse_mac(text: &str) -> Option<Mac> {
    let mut mac = [0u8; 6];
    let mut parts = text.trim().split(':');
    for byte in mac.iter_mut() {
        let part = parts.next()?;
        if part.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(mac)
}

#[derive(Default, Clone, Debug)]
pub struct Snapshot {
    pub hostname: String,
    pub model: String,
    pub links: Vec<Link>,
    pub fdb: Vec<FdbEntry>,
    pub neighbours: Vec<Neighbour>,
    pub routes: Vec<DefaultRoute>,
    pub radios: Vec<Radio>,
    pub leases: Vec<Lease>,
    pub hosts: Vec<StaticHost>,
    pub interfaces: Vec<Interface>,
    pub bridge_vlans: Vec<BridgeVlan>,
    /// File names in the folder of the owner's device pictures.
    pub pictures: Vec<String>,
    pub events: Vec<LinkEvent>,
    pub lldp: Vec<Lldp>,
    pub tunnels: Vec<Tunnel>,
    /// Vendor by the first three bytes of a MAC.
    pub vendors: HashMap<[u8; 3], String>,
    /// Names and kinds the owner gave to devices.
    pub aliases: Vec<Alias>,
    /// Access points and switches that are not the router itself.
    pub remotes: Vec<Remote>,
    /// Machines that run inside another machine (a CT/VM, a Docker host).
    pub nests: Vec<Nest>,
    pub traffic: Option<Traffic>,
    pub provider: Option<String>,
    /// IPv4 address of the router in the LAN.
    pub lan_address: Option<IpAddr>,
}

/// A network device of the router.
#[derive(Default, Clone, Debug)]
pub struct Link {
    pub name: String,
    pub mac: Option<Mac>,
    /// Bridge this device is a port of.
    pub master: Option<String>,
    pub up: bool,
    pub speed_mbps: Option<u32>,
    /// A socket on the case (not a bridge, tunnel, radio or internal CPU link).
    pub physical: bool,
    /// The fastest speed the other end of the cable offers; asked only about
    /// slow links.
    pub peer_mbps: Option<u32>,
}

/// A learned (not local) entry of a bridge forwarding table.
#[derive(Clone, Debug)]
pub struct FdbEntry {
    pub mac: Mac,
    pub port: String,
    pub bridge: String,
}

#[derive(Clone, Debug)]
pub struct Neighbour {
    pub mac: Mac,
    pub address: IpAddr,
    pub device: String,
    /// REACHABLE, DELAY or PROBE: the host answered recently.
    pub fresh: bool,
}

#[derive(Clone, Debug)]
pub struct DefaultRoute {
    pub device: String,
    pub gateway: Option<IpAddr>,
    pub metric: u32,
}

/// A wireless access point interface.
#[derive(Default, Clone, Debug)]
pub struct Radio {
    pub ifname: String,
    pub ssid: String,
    pub frequency_mhz: u32,
    pub stations: Vec<Station>,
}

#[derive(Clone, Debug)]
pub struct Station {
    pub mac: Mac,
    pub signal_dbm: Option<i8>,
    /// Transmit rate towards the station, in 100 kbit/s.
    pub tx_rate: Option<u32>,
    /// Own bridge port of a WDS (4-address) station such as a repeater:
    /// "phy1-ap0.sta1". Hosts behind it are learned there.
    pub via: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Lease {
    pub mac: Mac,
    pub address: IpAddr,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct StaticHost {
    pub macs: Vec<Mac>,
    pub address: Option<IpAddr>,
    pub name: String,
}

/// `config interface` of /etc/config/network.
#[derive(Clone, Debug)]
pub struct Interface {
    pub name: String,
    pub device: String,
    pub proto: String,
    /// A static gateway is configured: the interface leads upstream.
    pub gateway: bool,
    /// Route metric: the provider with the lowest one is the main one.
    pub metric: u32,
}

/// `config bridge-vlan` of /etc/config/network.
#[derive(Clone, Debug)]
pub struct BridgeVlan {
    pub bridge: String,
    pub vlan: String,
    pub ports: Vec<String>,
}

/// "Link is Up/Down" of the system log.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkEvent {
    pub time: String,
    pub device: String,
    pub state: String,
}

/// A switch or access point that announces itself on a port.
#[derive(Default, Clone, Debug)]
pub struct Lldp {
    pub device: String,
    pub name: String,
    pub description: String,
    pub mac: Option<Mac>,
    pub address: Option<IpAddr>,
}

/// A network behind a virtual interface: a VPN or the containers.
#[derive(Clone, Debug)]
pub struct Tunnel {
    pub name: String,
    pub kind: String,
    pub peers: Vec<Peer>,
}

#[derive(Clone, Debug)]
pub struct Peer {
    pub name: String,
    pub address: String,
    pub system: String,
    pub online: bool,
}

/// A network device that feeds the map from somewhere else on the LAN.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemoteKind {
    #[default]
    AccessPoint,
    Switch,
}

#[derive(Clone, Debug, Default)]
pub struct Remote {
    pub name: String,
    pub kind: RemoteKind,
    pub mac: Option<Mac>,
    pub address: Option<IpAddr>,
    pub model: String,
    /// Where the device is plugged in, when a collector knows it.
    pub uplink: Option<(String, String)>,
    pub ports: Vec<RemotePort>,
    pub radios: Vec<Radio>,
}

#[derive(Clone, Debug, Default)]
pub struct RemotePort {
    pub name: String,
    pub up: bool,
    pub speed_mbps: Option<u32>,
    pub macs: Vec<Mac>,
}

#[derive(Clone, Debug)]
pub struct Nest {
    pub parent: IpAddr,
    pub child: IpAddr,
    /// "ct", "vm" or "docker".
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alias {
    pub mac: Mac,
    pub name: String,
    /// Name of a picture, such as "phone"; empty to guess.
    pub icon: String,
    /// The access point or switch the owner says the device hangs on.
    pub parent: Option<Mac>,
}
