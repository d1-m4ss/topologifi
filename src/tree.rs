//! Turns a [`Snapshot`] into the tree that is drawn:
//! internet -> (LAN gateway) -> router -> ports and radios -> clients.

use crate::layout::ROWS;
use crate::model::{format_mac, Alias, Interface, Link, Lldp, Mac, Radio, Snapshot, Station, Tunnel};
use crate::pictures;
use crate::net::{self, Sides};
use crate::traffic::{rate_name, Rate};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;

#[derive(Default, Clone, Debug)]
pub struct Options {
    /// Ids of nodes whose children are hidden.
    pub folded: HashSet<String>,
    pub offline: bool,
    /// Ports without a cable.
    pub idle: bool,
    pub signal: bool,
    pub ssid: bool,
    pub channel: bool,
    /// Wi-Fi link rate under wireless clients.
    pub wifi: bool,
    /// Port speed under wired clients.
    pub wired: bool,
    /// Internet traffic on the lines and under the devices.
    pub traffic: bool,
    /// Only the network itself: sockets, radios, switches.
    pub infra: bool,
    /// VPN peers and containers.
    pub vpn: bool,
    pub provider: bool,
    /// Mark devices the owner has not recognised yet.
    pub news: bool,
    /// The map grows downwards, for a screen that is wider than tall.
    pub down: bool,
    /// The dashes stand still: the screen was asked for less motion.
    pub still: bool,
}

/// Wi-Fi signal below this is worth pointing at.
const WEAK_DBM: i8 = -70;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Internet,
    Router,
    Port,
    Wifi,
    Switch,
    Computer,
    Laptop,
    Phone,
    Iphone,
    Tablet,
    Reader,
    Screen,
    Server,
    Camera,
    Plug,
    Speaker,
    Watch,
    Console,
    Streamer,
    Bulb,
    Thermostat,
    Vacuum,
    Hub,
    AccessPoint,
    Appliance,
    Lock,
    Sensor,
    Board,
    DeskPhone,
    Printer,
    Device,
    Offline,
    Vpn,
    Containers,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub icon: Icon,
    pub label: String,
    /// Lines under the label.
    pub sub: Vec<String>,
    /// One more line, drawn as a warning.
    pub warn: Option<String>,
    /// A device that is neither configured nor recognised by the owner.
    pub unknown: bool,
    /// Shown on hover.
    pub tooltip: String,
    /// Text on the line to the parent.
    pub link: String,
    /// Written under the line to the parent: the speed of the uplink.
    pub side: String,
    /// Internet traffic through this node, bits per second down and up.
    pub rate: Option<Rate>,
    /// Name and picture the owner gave, for the edit form.
    pub alias: Option<(String, String)>,
    /// The access point (12 hex digits of its address) the owner put this device under.
    pub parent: Option<String>,
    /// File of the owner's own picture, used instead of the drawing.
    pub picture: Option<String>,
    pub dimmed: bool,
    /// Children are laid out as a compact grid with one common line.
    pub grid: bool,
    pub folded: bool,
    /// Number of hidden children of a folded node.
    pub hidden: usize,
    pub children: Vec<Node>,
    /// Other providers of the router, drawn under its parent with a line of their own.
    pub feeds: Vec<Node>,
    /// A provider that carries no traffic: its line to the router is dashed.
    pub spare: bool,
}

impl Node {
    fn new(id: impl Into<String>, icon: Icon, label: impl Into<String>) -> Node {
        Node {
            id: id.into(),
            icon,
            label: label.into(),
            sub: Vec::new(),
            warn: None,
            unknown: false,
            tooltip: String::new(),
            link: String::new(),
            side: String::new(),
            rate: None,
            alias: None,
            parent: None,
            picture: None,
            dimmed: false,
            grid: false,
            folded: false,
            hidden: 0,
            children: Vec::new(),
            feeds: Vec::new(),
            spare: false,
        }
    }

    pub fn find(&self, id: &str) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().chain(&self.feeds).find_map(|c| c.find(id))
    }
}

pub struct Tree {
    pub root: Node,
    pub online: usize,
    pub offline: usize,
    pub sockets: Vec<Socket>,
    /// MACs of the unrecognised devices, empty unless they are marked.
    pub unknown: Vec<String>,
}

/// A socket on the case, for the port panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Socket {
    pub name: String,
    pub up: bool,
    pub speed_mbps: Option<u32>,
    pub wan: bool,
}

struct Client<'a> {
    mac: Mac,
    name: Option<String>,
    addresses: Vec<IpAddr>,
    /// Bridge port the MAC was learned on.
    port: Option<String>,
    radio: Option<(&'a Radio, &'a Station)>,
    online: bool,
    vendor: Option<&'a str>,
    /// Picture chosen by the owner.
    kind: Option<Icon>,
    rate: Option<Rate>,
    alias: Option<(String, String)>,
    parent: Option<Mac>,
    /// Has a static lease, or the owner named or confirmed it.
    known: bool,
}

fn usable(mac: &Mac) -> bool {
    mac[0] & 1 == 0 && *mac != [0; 6]
}

pub fn speed_name(mbps: u32) -> String {
    match mbps {
        2500 => "2.5 GbE".into(),
        5000 => "5 GbE".into(),
        1000 => "1 GbE".into(),
        10000 => "10 GbE".into(),
        100 => "100 Mbit/s".into(),
        10 => "10 Mbit/s".into(),
        other => format!("{other} Mbit/s"),
    }
}

pub fn band(frequency_mhz: u32) -> &'static str {
    match frequency_mhz {
        0 => "Wi-Fi",
        1..=2999 => "2.4 GHz",
        3000..=5949 => "5 GHz",
        _ => "6 GHz",
    }
}

pub fn channel(frequency_mhz: u32) -> Option<u32> {
    match frequency_mhz {
        2484 => Some(14),
        2412..=2472 => Some((frequency_mhz - 2407) / 5),
        5000..=5949 => Some((frequency_mhz - 5000) / 5),
        5950..=7125 => Some((frequency_mhz - 5950) / 5),
        _ => None,
    }
}

/// A picture from the host name; `addresses` is the number of IPv4 addresses.
fn guess_icon(name: &str, wireless: bool, addresses: usize) -> Icon {
    let n = name.to_ascii_lowercase().replace([' ', '_'], "-");
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    // Short words only count whole: "ipc-1234" is an IP camera, not a PC.
    let word = |list: &[&str]| n.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| list.contains(&w));
    // "nas" is a word of its own or one of a few usual compounds, never inside "anastasia".
    let nas = n.split(|c: char| !c.is_ascii_alphabetic()).any(|w| {
        matches!(w, "nas" | "homenas" | "mynas" | "nasbox" | "nasserver" | "officenas" | "backupnas" | "medianas" | "filenas")
    });
    // "m3pro", "m2max": Apple laptops named after their chip.
    let chip = n.starts_with('m') && n.chars().nth(1).is_some_and(|c| c.is_ascii_digit()) && (n.ends_with("pro") || n.ends_with("max"));
    if has(&["applewatch", "apple-watch", "galaxywatch", "galaxy-watch", "smartwatch", "amazfit"]) || word(&["watch"]) {
        Icon::Watch
    } else if has(&["ipad", "tablet", "galaxy-tab"]) {
        Icon::Tablet
    } else if has(&["kindle", "kobo", "pocketbook"]) {
        Icon::Reader
    } else if has(&["homepod", "sonos", "speaker", "alexa", "nest-audio"]) || word(&["echo"]) {
        Icon::Speaker
    } else if has(&["iphone"]) {
        Icon::Iphone
    } else if has(&["voip", "yealink", "grandstream", "polycom", "snom", "fanvil", "deskphone", "desk-phone"]) || word(&["sip"]) {
        Icon::DeskPhone
    } else if has(&["appletv", "apple-tv", "chromecast", "firetv", "fire-tv", "roku", "mibox", "shield"]) || word(&["kodi"]) {
        Icon::Streamer
    } else if word(&["tv"]) || has(&["smarttv", "androidtv", "bravia", "webos"]) {
        Icon::Screen
    // "Galaxy-Book", "Pixelbook" are laptops, not phones.
    } else if has(&["galaxy-book", "galaxybook", "magicbook", "redmibook", "pixelbook", "chromebook"]) {
        Icon::Laptop
    } else if (has(&["phone"]) && !has(&["headphone", "phonetic", "microphone", "telephone"]))
        || has(&["pixel", "galaxy", "android", "redmi", "oneplus", "poco"])
        || word(&["honor"])
    {
        Icon::Phone
    } else if has(&["camera", "ipcam", "doorbell", "hikvision", "dahua", "reolink"]) || word(&["cam", "ipc"]) {
        Icon::Camera
    } else if has(&["smartplug"]) || word(&["plug"]) {
        Icon::Plug
    } else if has(&["bulb", "yeelight", "lifx"]) || word(&["lamp", "light", "wiz"]) {
        Icon::Bulb
    } else if has(&["tasmota", "shelly", "sonoff", "smartplug", "esp32", "esp8266", "espressif", "tuya"]) || word(&["plug", "esp"]) {
        Icon::Plug
    } else if has(&["playstation", "xbox", "nintendo", "steamdeck"]) || word(&["ps4", "ps5"]) {
        Icon::Console
    } else if has(&["printer", "laserjet", "epson"]) {
        Icon::Printer
    // A computer by name stays one, whatever else the name mentions ("boiler-room-pc").
    } else if chip || has(&["macbook", "laptop", "thinkpad", "notebook"]) {
        Icon::Laptop
    } else if word(&["pc"]) {
        Icon::Computer
    } else if has(&["thermostat", "ecobee", "boiler"]) || word(&["tado"]) {
        Icon::Thermostat
    } else if has(&["vacuum", "roomba", "roborock", "ecovacs", "deebot", "viomi"]) || word(&["dreame"]) {
        Icon::Vacuum
    } else if has(&["homeassistant", "home-assistant", "homebridge", "smartthings", "zigbee", "zwave", "z-wave", "conbee", "deconz", "tradfri", "hubitat"]) || word(&["hub", "hass"]) || has(&["hue-bridge", "philips-hue"]) {
        Icon::Hub
    } else if has(&["access-point", "accesspoint", "unifi-ap", "uap-", "extender", "repeater"]) || word(&["ap", "deco", "eero", "orbi", "mesh"]) {
        Icon::AccessPoint
    } else if has(&["washer", "washing", "dryer", "dishwasher", "fridge", "refrigerator", "miele", "electrolux", "whirlpool", "thinq"]) || word(&["oven"]) {
        Icon::Appliance
    } else if has(&["smartlock", "smart-lock", "doorlock", "door-lock", "nuki"]) || word(&["lock", "yale"]) {
        Icon::Lock
    } else if has(&["sensor", "thermometer", "aqara", "airthings", "weather", "co2"]) {
        Icon::Sensor
    } else if has(&["raspberry", "orangepi", "odroid", "jetson", "beaglebone", "armbian", "pihole", "pi-hole"]) || word(&["rpi", "rpi3", "rpi4", "rpi5", "pi", "pi3", "pi4", "pi5"]) {
        Icon::Board
    // "dmitrys-air" is a MacBook Air; an air purifier or "chair" is not.
    } else if n.ends_with("-air") && !has(&["philips", "daikin", "dyson", "purif", "cool", "fresh"]) {
        Icon::Laptop
    } else if has(&["imac", "macmini", "mac-mini", "macstudio", "mac-studio", "macpro", "mac-pro", "desktop"]) || word(&["mac"]) || n.ends_with("mac") {
        Icon::Computer
    // "kitchentv", "tvroom", but not "matvey".
    } else if n.starts_with("tv") || n.ends_with("tv") {
        Icon::Screen
    // A wired host with a handful of addresses runs containers or VMs.
    } else if nas || has(&["server", "synology", "unraid", "truenas", "proxmox", "qnap"]) || (!wireless && addresses > 3) {
        Icon::Server
    } else if wireless {
        Icon::Device
    } else {
        Icon::Computer
    }
}

/// Everything known about each MAC of the home network.
fn clients<'a>(s: &'a Snapshot, sides: &Sides) -> BTreeMap<Mac, Client<'a>> {
    let lan = &sides.lan;
    // The router itself, and hosts seen on the upstream side (a WAN VLAN of the
    // LAN bridge shares its forwarding table).
    let mut own: HashSet<Mac> = s.links.iter().filter_map(|l| l.mac).collect();
    for i in s.interfaces.iter().filter(|i| net::upstream(i)) {
        own.extend(s.neighbours.iter().filter(|n| n.device == i.device).map(|n| n.mac));
    }
    let mut found: BTreeMap<Mac, Client> = BTreeMap::new();
    fn entry<'m, 'a>(map: &'m mut BTreeMap<Mac, Client<'a>>, mac: Mac) -> &'m mut Client<'a> {
        map.entry(mac).or_insert(Client {
            mac,
            name: None,
            addresses: Vec::new(),
            port: None,
            radio: None,
            online: false,
            vendor: None,
            kind: None,
            rate: None,
            alias: None,
            parent: None,
            known: false,
        })
    }

    for radio in &s.radios {
        for station in &radio.stations {
            if usable(&station.mac) && !own.contains(&station.mac) {
                let c = entry(&mut found, station.mac);
                c.radio = Some((radio, station));
                c.port = Some(radio.ifname.clone());
                c.online = true;
            }
        }
    }
    for e in &s.fdb {
        if usable(&e.mac)
            && !own.contains(&e.mac)
            && lan.contains(e.bridge.as_str())
            && !sides.wan_ports.contains(e.port.as_str())
        {
            let c = entry(&mut found, e.mac);
            c.online = true;
            if c.radio.is_none() {
                c.port = Some(e.port.clone());
            }
        }
    }
    for n in &s.neighbours {
        if usable(&n.mac) && !own.contains(&n.mac) && lan.contains(n.device.as_str()) {
            let c = entry(&mut found, n.mac);
            c.online |= n.fresh;
            if c.port.is_none() && sides.routed.contains(n.device.as_str()) {
                c.port = Some(n.device.clone());
            }
            if !c.addresses.contains(&n.address) {
                c.addresses.push(n.address);
            }
        }
    }

    // The configured and leased addresses go first: a host may have many more.
    let mut preferred: BTreeMap<Mac, IpAddr> = BTreeMap::new();
    for lease in &s.leases {
        if usable(&lease.mac) && !own.contains(&lease.mac) {
            let c = entry(&mut found, lease.mac);
            if !lease.name.is_empty() && lease.name != "*" {
                c.name = Some(lease.name.clone());
            }
            preferred.insert(lease.mac, lease.address);
        }
    }
    for host in &s.hosts {
        for mac in host.macs.iter().filter(|m| usable(m) && !own.contains(*m)) {
            let c = entry(&mut found, *mac);
            c.known = true;
            if !host.name.is_empty() {
                c.name = Some(host.name.clone());
            }
            if let Some(a) = host.address {
                preferred.insert(*mac, a);
            }
        }
    }
    for a in &s.aliases {
        if let Some(c) = found.get_mut(&a.mac) {
            c.kind = pictures::by_name(&a.icon);
            c.alias = Some((a.name.clone(), a.icon.clone()));
            c.parent = a.parent;
            c.known = true;
        }
    }
    for c in found.values_mut() {
        c.vendor = s.vendors.get(&[c.mac[0], c.mac[1], c.mac[2]]).map(String::as_str);
        if let Some(t) = &s.traffic {
            c.rate = c.addresses.iter().fold(None, |sum, a| add(sum, t.devices.get(a).copied()));
        }
        c.addresses.sort_by_key(|a| (a.is_ipv6(), *a));
        let first = preferred.get(&c.mac).copied();
        // An offline host is shown with the address it would get.
        if let Some(a) = first {
            if let Some(i) = c.addresses.iter().position(|x| *x == a) {
                c.addresses.remove(i);
                c.addresses.insert(0, a);
            } else if c.addresses.is_empty() {
                c.addresses.push(a);
            }
        }
    }
    found
}

/// The MACs of the devices drawn as new.
fn badges(node: &Node, found: &mut Vec<String>) {
    if node.unknown {
        found.extend(node.id.strip_prefix("c-").map(String::from));
    }
    node.children.iter().for_each(|c| badges(c, found));
}

fn client_node(c: &Client, o: &Options, port_speed: Option<u32>) -> Node {
    let mac = format_mac(&c.mac);
    let v4: Vec<&IpAddr> = c.addresses.iter().filter(|a| a.is_ipv4()).collect();
    // "Espressif Inc." -> "Espressif": the first word is the brand.
    let brand = c.vendor.and_then(|v| v.split([' ', ',']).find(|w| !w.is_empty()));
    let given = c.alias.as_ref().map(|(name, _)| name.as_str()).filter(|n| !n.is_empty());
    let found = c.name.as_deref().or(brand);
    let name = given.or(found).map_or_else(|| mac.clone(), str::to_string);
    let hint = c.name.as_deref().or(c.vendor).unwrap_or_default();
    let guess = |text: &str| guess_icon(text, c.radio.is_some(), v4.len());
    // A new name picks the picture only if it says what the device is.
    let icon = c.kind.unwrap_or_else(|| {
        let told = given.map(guess).filter(|i| !matches!(i, Icon::Computer | Icon::Device));
        // A device with neither a name nor a vendor is not known to be a computer.
        told.unwrap_or_else(|| match guess(hint) {
            Icon::Computer if hint.is_empty() => Icon::Device,
            icon => icon,
        })
    });
    let mut node = Node::new(format!("c-{}", mac.replace(':', "")), icon, name);

    let mut parts = Vec::new();
    if let Some(first) = v4.first() {
        let more = if v4.len() > 1 { format!(" +{}", v4.len() - 1) } else { String::new() };
        parts.push(format!("{first}{more}"));
    }
    if !parts.is_empty() {
        node.sub.push(parts.join(" "));
    }
    let mut extra = Vec::new();
    if let Some((radio, station)) = c.radio {
        // A weak signal is said even when the labels are off.
        match station.signal_dbm {
            Some(dbm) if dbm < WEAK_DBM => node.warn = Some(format!("weak signal {dbm} dBm")),
            Some(dbm) if o.signal => extra.push(format!("{dbm} dBm")),
            _ => {}
        }
        if o.wifi {
            if let Some(rate) = station.tx_rate {
                extra.push(format!("{} Mbit/s", rate / 10));
            }
        }
        if o.channel {
            if let Some(ch) = channel(radio.frequency_mhz) {
                extra.push(format!("Ch. {ch}"));
            }
        }
        if o.ssid {
            extra.push(radio.ssid.clone());
        }
    } else if o.wired {
        if let Some(speed) = port_speed {
            extra.push(speed_name(speed));
        }
    }
    // One chosen label per line: together they do not fit under a picture.
    node.sub.extend(extra);

    node.alias = c.alias.clone();
    node.parent = c.parent.map(|p| format_mac(&p).replace(':', ""));
    node.rate = c.rate.filter(|_| o.traffic);
    if let Some(rate) = node.rate.filter(|&r| busy(r)) {
        node.sub.push(rate_line(rate));
    }

    let mut tip = vec![node.label.clone(), mac];
    tip.extend(c.vendor.map(str::to_string));
    if c.mac[0] & 2 != 0 {
        tip.push("private (random) address".into());
    }
    tip.extend(c.addresses.iter().map(|a| a.to_string()));
    node.tooltip = tip.join("\n");
    node.dimmed = !c.online;
    node.unknown = o.news && !c.known;
    node
}

struct Uplink {
    /// Physical port the default route leaves through.
    port: Option<String>,
    description: String,
    /// Gateway that is a host inside the LAN.
    lan_gateway: Option<IpAddr>,
    online: bool,
    /// Place among the providers.
    place: Place,
    /// `port` is a way to a provider of its own, not a tunnel on top of one.
    provider: bool,
    /// Device of the default route, which may be a tunnel.
    device: String,
}

/// Providers in a fixed order, whichever of them carries the traffic: by
/// metric, then "wan" first, then by name.
type Place = (u32, bool, String);

fn place_of(interface: Option<&Interface>) -> Place {
    interface.map_or_else(Place::default, |i| (i.metric, i.name != "wan", i.name.clone()))
}

fn wan_line(device: &str, proto: Option<&str>) -> String {
    let mut parts = vec!["WAN", device];
    parts.extend(proto.map(|p| match p {
        "pppoe" => "PPPoE",
        "dhcp" => "DHCP",
        other => other,
    }));
    parts.join(" · ")
}

fn uplink(s: &Snapshot, sides: &Sides) -> Uplink {
    let other = |description: &str, lan_gateway, online| Uplink {
        port: None,
        description: description.into(),
        lan_gateway,
        online,
        place: Place::default(),
        provider: false,
        device: String::new(),
    };
    let Some(route) = s.routes.iter().min_by_key(|r| r.metric) else {
        return other("no default route", None, false);
    };
    if sides.lan.contains(route.device.as_str()) {
        return other("LAN", route.gateway, true);
    }
    // netifd names tunnel devices after the interface: pppoe-wan -> wan.
    let interface = s
        .interfaces
        .iter()
        .find(|i| i.device == route.device && i.proto != "pppoe")
        .or_else(|| s.interfaces.iter().find(|i| route.device == format!("{}-{}", i.proto, i.name)));
    let mut device = interface.map_or(route.device.as_str(), |i| i.device.as_str());
    // A VLAN on a socket ("lan5.35") or on the bridge ("br-lan.2"): name the socket.
    if let Some((base, vlan)) = device.split_once('.') {
        if s.links.iter().any(|l| l.name == base && l.physical) {
            device = base;
        } else if let Some(port) = s
            .bridge_vlans
            .iter()
            .filter(|v| v.bridge == base && v.vlan == vlan)
            .flat_map(|v| &v.ports)
            .find(|p| sides.wan_ports.contains(p.as_str()) && s.links.iter().any(|l| &l.name == *p && l.up))
        {
            device = port;
        }
    }
    let link = s.links.iter().find(|l| l.name == device);
    Uplink {
        port: link.map(|l| l.name.clone()),
        description: wan_line(device, interface.map(|i| i.proto.as_str())),
        lan_gateway: None,
        online: true,
        place: place_of(interface),
        provider: link.is_some_and(|l| l.physical || interface.is_some_and(net::upstream)),
        device: route.device.clone(),
    }
}

/// "John's iPhone" -> "john-s-iphone".
pub fn slug(name: &str) -> String {
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Devices by MAC or host name; "router" and "internet" (a provider logo) by id.
fn own_pictures(node: &mut Node, files: &[String]) {
    if files.is_empty() {
        return;
    }
    let keys = match node.id.strip_prefix("c-") {
        Some(mac) => vec![mac.to_string(), slug(&node.label)],
        None if matches!(node.id.as_str(), "router" | "internet" | "gateway") => vec![node.id.clone()],
        None => Vec::new(),
    };
    node.picture = keys.iter().filter(|k| !k.is_empty()).find_map(|key| {
        files
            .iter()
            .find(|f| {
                f.rsplit_once('.').is_some_and(|(stem, kind)| {
                    stem == key && matches!(kind, "png" | "webp" | "jpg" | "svg")
                })
            })
            .cloned()
    });
    for child in &mut node.children {
        own_pictures(child, files);
    }
}

/// Many leaves under one parent are packed into a grid.
fn wrap(node: &mut Node) {
    if node.children.len() > ROWS && node.children.iter().all(|c| c.children.is_empty()) {
        node.grid = true;
    }
    for child in &mut node.children {
        wrap(child);
    }
}

fn fold(node: &mut Node, o: &Options) {
    if !node.children.is_empty() && o.folded.contains(&node.id) {
        node.folded = true;
        node.hidden = node.children.len();
        node.children.clear();
        return;
    }
    for child in &mut node.children {
        fold(child, o);
    }
}

/// The device whose counters are the whole internet traffic.
pub fn uplink_device(s: &Snapshot) -> Option<String> {
    let sides = net::sides(s);
    let route = s.routes.iter().min_by_key(|r| r.metric)?;
    uplink(s, &sides).port.or_else(|| Some(route.device.clone()))
}

/// Addresses of the devices of the home network.
pub fn home_addresses(s: &Snapshot) -> HashSet<IpAddr> {
    clients(s, &net::sides(s)).into_values().flat_map(|c| c.addresses).collect()
}

fn add(a: Option<Rate>, b: Option<Rate>) -> Option<Rate> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0 + b.0, a.1 + b.1)),
        (a, b) => a.or(b),
    }
}

fn rate_line(rate: Rate) -> String {
    format!("↓ {} ↑ {}", rate_name(rate.0), rate_name(rate.1))
}

fn busy(rate: Rate) -> bool {
    rate.0 + rate.1 >= 1_000
}

/// Gives a node a rate that is not the sum of what hangs below it.
fn carry(node: &mut Node, rate: Option<Rate>) {
    node.rate = rate;
    if let Some(rate) = rate.filter(|&r| busy(r)) {
        node.sub.push(rate_line(rate));
    }
}

/// A port, radio or switch carries what its devices carry.
fn totals(node: &mut Node) -> Option<Rate> {
    let below = node.children.iter_mut().fold(None, |sum, child| add(sum, totals(child)));
    // An access point carries its own traffic and that of the devices put under it; its
    // line says the total, not only what it had written for itself.
    if node.id.starts_with("c-") && below.is_some() {
        if let Some(own) = node.rate.filter(|&r| busy(r)) {
            let line = rate_line(own);
            node.sub.retain(|l| *l != line);
        }
        node.rate = add(node.rate, below);
        if let Some(rate) = node.rate.filter(|&r| busy(r)) {
            node.sub.push(rate_line(rate));
        }
    }
    // The router's line shows the uplink counters, set elsewhere.
    if node.id != "router" && node.id != "internet" && node.rate.is_none() {
        node.rate = below;
        if let Some(rate) = below.filter(|&r| busy(r)) {
            node.sub.push(rate_line(rate));
        }
    }
    node.rate
}

fn devices(node: &Node) -> usize {
    node.children.iter().map(|c| usize::from(c.id.starts_with("c-")) + devices(c)).sum()
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// Removes the node `id` from below `node` and returns it.
fn take(node: &mut Node, id: &str) -> Option<Node> {
    if let Some(at) = node.children.iter().position(|c| c.id == id) {
        return Some(node.children.remove(at));
    }
    node.children.iter_mut().find_map(|c| take(c, id))
}

fn find_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter_mut().find_map(|c| find_mut(c, id))
}

fn wanted_parents(node: &Node, found: &mut Vec<(String, String)>) {
    if let Some(parent) = &node.parent {
        found.push((node.id.clone(), format!("c-{parent}")));
    }
    for child in &node.children {
        wanted_parents(child, found);
    }
}

/// A device the owner put under an access point moves there from the port or radio
/// the router sees it on: the router cannot tell which access point a Wi-Fi client uses.
fn attach(root: &mut Node) {
    let mut wanted = Vec::new();
    wanted_parents(root, &mut wanted);
    let mut moved = false;
    for (child, parent) in wanted {
        // The access point must be on the map and must not hang below the device itself.
        // An online device does not move under an access point that is offline: it would
        // be drawn among the offline ones.
        let fits = child != parent
            && root.find(&child).is_some_and(|c| {
                c.find(&parent).is_none() && root.find(&parent).is_some_and(|p| c.dimmed || !p.dimmed)
            });
        if !fits {
            continue;
        }
        let Some(node) = take(root, &child) else { continue };
        if let Some(access_point) = find_mut(root, &parent) {
            access_point.children.push(node);
            access_point.children.sort_by_cached_key(|n| n.label.to_lowercase());
            moved = true;
        }
    }
    if moved {
        recount(root);
        // A group the last device left is not drawn.
        root.children.retain(|c| !(matches!(c.id.as_str(), "offline" | "loose") && c.children.is_empty()));
    }
}

/// The counts a switch and the offline group show after devices left them (a switch that
/// announced itself shows its address instead).
fn recount(node: &mut Node) {
    let counts = node.sub.first().is_some_and(|l| l.ends_with(" device") || l.ends_with(" devices"));
    if (node.id.starts_with("sw-") || node.id == "offline") && counts {
        node.sub = vec![plural(node.children.len(), "device")];
    }
    for child in &mut node.children {
        recount(child);
    }
}

/// The infrastructure view: devices are counted instead of drawn.
fn infrastructure(node: &mut Node) {
    let count = devices(node);
    let counted = ["port-", "radio-", "c-"].iter().any(|p| node.id.starts_with(p));
    if counted && count > 0 {
        node.sub.push(plural(count, "device"));
    }
    node.children.retain(|c| {
        let device = c.id.starts_with("c-") && c.children.is_empty();
        !device && !matches!(c.id.as_str(), "offline" | "loose") && !c.id.starts_with("peer-")
    });
    for child in &mut node.children {
        infrastructure(child);
    }
}

/// A switch or access point that announced itself.
fn lldp_node(port: &str, neighbour: &Lldp, kids: Vec<Node>) -> Node {
    let name = if neighbour.name.is_empty() { "Switch" } else { &neighbour.name };
    let mut node = Node::new(format!("sw-{port}"), Icon::Switch, name);
    node.sub.push(match neighbour.address {
        Some(address) => address.to_string(),
        None => plural(kids.len(), "device"),
    });
    node.tooltip = format!("{name}\n{}\nannounced by LLDP", neighbour.description);
    node.children = kids;
    node
}

/// A stable stand-in for the MAC address of a VPN peer or container (they have
/// none that we see), so that its name and picture are kept like a device's.
/// `nth` tells apart peers of one name.
pub fn peer_mac(tunnel: &str, name: &str, nth: usize) -> Mac {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in tunnel.bytes().chain([0]).chain(name.bytes()).chain([0]).chain((nth as u64).to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let b = hash.to_be_bytes();
    // Locally administered, so that it is never a real vendor's address.
    [0x0a, b[3], b[4], b[5], b[6], b[7]]
}

/// The id of the node of a peer; the part after "peer-" is what the page sends to save a name.
pub fn peer_id(tunnel: &str, name: &str, nth: usize) -> String {
    format!("peer-{}", format_mac(&peer_mac(tunnel, name, nth)).replace(':', ""))
}

fn tunnel_node(t: &Tunnel, o: &Options, aliases: &[Alias]) -> Node {
    let icon = if t.kind == "Docker" { Icon::Containers } else { Icon::Vpn };
    let mut node = Node::new(format!("net-{}", t.name), icon, t.kind.clone());
    let online = t.peers.iter().filter(|p| p.online).count();
    node.sub.push(format!("{online} of {} online", t.peers.len()));
    if t.kind == "WireGuard" {
        node.sub.push(t.name.clone());
    }
    node.dimmed = online == 0;
    let mut before: HashMap<&str, usize> = HashMap::new();
    for peer in &t.peers {
        let nth = before.entry(peer.name.as_str()).or_default();
        let (id, alias) = (peer_id(&t.name, &peer.name, *nth), aliases.iter().find(|a| a.mac == peer_mac(&t.name, &peer.name, *nth)));
        *nth += 1;
        if !(peer.online || o.offline) {
            continue;
        }
        let given = alias.map(|a| a.name.as_str()).filter(|n| !n.is_empty());
        let auto = match peer.system.as_str() {
            // An iPad also says iOS: its name tells it from a phone.
            "iOS" | "android" if guess_icon(&peer.name, true, 0) == Icon::Tablet => Icon::Tablet,
            "iOS" => Icon::Iphone,
            "android" => Icon::Phone,
            "macOS" => Icon::Laptop,
            "windows" => Icon::Computer,
            "tvOS" => Icon::Streamer,
            "linux" => Icon::Server,
            "container" => Icon::Device,
            _ => guess_icon(&peer.name, true, 0),
        };
        // The owner's picture first; a new name picks one only if it says what the device is.
        let told = given.map(|n| guess_icon(n, true, 0)).filter(|i| !matches!(i, Icon::Computer | Icon::Device));
        let kind = alias.and_then(|a| pictures::by_name(&a.icon)).or(told).unwrap_or(auto);
        let mut child = Node::new(id, kind, given.unwrap_or(&peer.name));
        child.alias = alias.map(|a| (a.name.clone(), a.icon.clone()));
        child.sub.push(peer.address.clone());
        child.tooltip = match given {
            Some(name) => format!("{name}\n{}\n{}\n{}", peer.name, peer.address, peer.system),
            None => format!("{}\n{}\n{}", peer.name, peer.address, peer.system),
        };
        child.dimmed = !peer.online;
        node.children.push(child);
    }
    node
}

pub fn build(s: &Snapshot, o: &Options) -> Tree {
    // The infrastructure view lists every socket.
    let mut effective = o.clone();
    if o.infra {
        effective.idle = true;
        effective.offline = false;
    }
    let o = &effective;
    let sides = net::sides(s);
    let up = uplink(s, &sides);
    let mut all = clients(s, &sides);

    // Phones with random MACs have several entries under one name. Once one of
    // them is online the others are noise; offline ones collapse into one.
    let online_names: HashSet<String> = all.values().filter(|c| c.online).filter_map(|c| c.name.clone()).collect();
    let mut seen = HashSet::new();
    all.retain(|_, c| {
        c.online || c.name.as_ref().is_none_or(|n| !online_names.contains(n) && seen.insert(n.clone()))
    });

    let online = all.values().filter(|c| c.online).count();
    let offline = all.len() - online;

    let mut placed: HashSet<Mac> = HashSet::new();
    let mut gateway_node = None;
    if let Some(gw) = up.lan_gateway {
        if let Some(c) = all.values().find(|c| c.addresses.contains(&gw)) {
            placed.insert(c.mac);
            let mut node = client_node(c, o, None);
            node.id = "gateway".into();
            node.icon = Icon::Router;
            node.dimmed = false;
            node.unknown = false;
            gateway_node = Some(node);
        }
    }

    let mut router = Node::new("router", Icon::Router, if s.hostname.is_empty() { "Router" } else { &s.hostname });
    if let Some(a) = s.lan_address {
        router.sub.push(a.to_string());
    }
    router.tooltip = s.model.clone();

    let sorted_by_name = |list: &mut Vec<Node>| list.sort_by_cached_key(|n| n.label.to_lowercase());

    // Wired ports of the LAN bridges, and routed LAN devices.
    let wireless = |name: &str| {
        let access_point = name.split_once(".sta").map_or(name, |(ap, _)| ap);
        s.radios.iter().any(|r| r.ifname == access_point)
    };
    let mut ports: Vec<&Link> = s
        .links
        .iter()
        .filter(|l| {
            let bridged = l.master.as_deref().is_some_and(|m| sides.lan.contains(m));
            (bridged && !wireless(&l.name) && !sides.wan_ports.contains(l.name.as_str()))
                || sides.routed.contains(l.name.as_str())
        })
        .collect();
    ports.sort_by(|a, b| a.name.cmp(&b.name));
    for port in ports {
        let mut kids: Vec<Node> = Vec::new();
        for c in all.values() {
            if c.online && c.radio.is_none() && c.port.as_deref() == Some(&port.name) && placed.insert(c.mac) {
                // The speed of a virtual port says nothing about a cable.
                kids.push(client_node(c, o, port.speed_mbps.filter(|_| port.physical)));
            }
        }
        let announced = s.lldp.iter().find(|n| n.device == port.name);
        // A veth, tunnel or mesh link is not a socket: shown only when something is behind it.
        if kids.is_empty() && announced.is_none() && !o.idle && (!port.up || !port.physical) {
            continue;
        }
        sorted_by_name(&mut kids);
        let icon = if port.physical { Icon::Port } else { Icon::Switch };
        let mut node = Node::new(format!("port-{}", port.name), icon, port.name.clone());
        node.dimmed = !port.up;
        node.sub.push(match port.speed_mbps {
            _ if !port.physical => "virtual".into(),
            Some(speed) if port.up => speed_name(speed),
            _ if port.up => "up".into(),
            _ => "no link".into(),
        });
        // The device offers gigabit and got less: suspect the cable.
        if let Some(peer) = port.peer_mbps.filter(|&p| port.up && p >= 1000 && port.speed_mbps.is_some_and(|s| s <= 100)) {
            node.warn = Some(format!("device can do {}", speed_name(peer)));
        }
        // Several MACs behind one socket: there is a switch or an AP we cannot see.
        if let Some(neighbour) = announced {
            // Its own address is the switch itself, not a device behind it.
            if let Some(mac) = neighbour.mac {
                let own = format!("c-{}", format_mac(&mac).replace(':', ""));
                kids.retain(|k| k.id != own);
            }
            node.children.push(lldp_node(&port.name, neighbour, kids));
        } else if kids.len() > 1 {
            let mut switch = Node::new(format!("sw-{}", port.name), Icon::Switch, "Switch");
            switch.sub.push(format!("{} devices", kids.len()));
            switch.children = kids;
            node.children.push(switch);
        } else {
            node.children = kids;
        }
        router.children.push(node);
    }

    // Other sockets configured towards a provider (a backup WAN), with a cable or without.
    let mut spares: Vec<(Place, Node)> = Vec::new();
    for link in s.links.iter().filter(|l| l.physical && l.master.is_none() && up.port.as_deref() != Some(&l.name)) {
        let Some(interface) = s.interfaces.iter().find(|i| {
            let on_it = i.device.split('.').next() == Some(link.name.as_str());
            on_it && (net::upstream(i) || i.gateway || i.proto == "dhcp") && !sides.routed.contains(i.device.as_str())
        }) else {
            continue;
        };
        let mut node = Node::new(format!("port-{}", link.name), Icon::Internet, "Internet");
        node.dimmed = true;
        node.spare = true;
        node.sub.push(wan_line(&link.name, Some(&interface.proto)));
        node.sub.push(match (link.up, up.online) {
            (false, _) => "not connected".into(),
            (true, true) => "standby".into(),
            (true, false) => "no internet".into(),
        });
        spares.push((place_of(Some(interface)), node));
    }
    spares.sort_by(|a, b| a.0.cmp(&b.0));

    let mut radios: Vec<&Radio> = s.radios.iter().collect();
    radios.sort_by_key(|r| (r.frequency_mhz, r.ifname.clone()));
    for radio in radios {
        let mut node = Node::new(format!("radio-{}", radio.ifname), Icon::Wifi, band(radio.frequency_mhz));
        if let Some(ch) = channel(radio.frequency_mhz).filter(|_| o.channel) {
            node.sub.push(format!("Ch. {ch}"));
        }
        // Several networks on one band would otherwise look the same.
        if o.ssid || s.radios.iter().filter(|r| band(r.frequency_mhz) == band(radio.frequency_mhz)).count() > 1 {
            node.sub.push(radio.ssid.clone());
        }
        node.tooltip = format!("{}\n{}", radio.ssid, radio.ifname);
        // Stations first: a repeater then takes the hosts learned on its own port.
        for c in all.values() {
            if c.online && c.port.as_deref() == Some(&radio.ifname) && placed.insert(c.mac) {
                let mut station = client_node(c, o, None);
                if let Some(via) = c.radio.and_then(|(_, st)| st.via.as_deref()) {
                    for behind in all.values() {
                        if behind.online && behind.port.as_deref() == Some(via) && placed.insert(behind.mac) {
                            station.children.push(client_node(behind, o, None));
                        }
                    }
                    sorted_by_name(&mut station.children);
                }
                node.children.push(station);
            }
        }
        // Hosts on a WDS port whose station is not listed.
        let wds = format!("{}.sta", radio.ifname);
        for c in all.values() {
            if c.online && c.port.as_deref().is_some_and(|p| p.starts_with(&wds)) && placed.insert(c.mac) {
                node.children.push(client_node(c, o, None));
            }
        }
        sorted_by_name(&mut node.children);
        router.children.push(node);
    }

    if o.vpn {
        router.children.extend(s.tunnels.iter().filter(|t| !t.peers.is_empty()).map(|t| tunnel_node(t, o, &s.aliases)));
    }

    // Online, but the bridge no longer remembers the port.
    let mut loose: Vec<Node> = all
        .values()
        .filter(|c| c.online && !placed.contains(&c.mac))
        .map(|c| client_node(c, o, None))
        .collect();
    if !loose.is_empty() {
        sorted_by_name(&mut loose);
        let mut node = Node::new("loose", Icon::Device, "Unknown port");
        node.children = loose;
        router.children.push(node);
    }

    if o.offline {
        let mut gone: Vec<Node> =
            all.values().filter(|c| !c.online && !placed.contains(&c.mac)).map(|c| client_node(c, o, None)).collect();
        if !gone.is_empty() {
            sorted_by_name(&mut gone);
            let mut node = Node::new("offline", Icon::Offline, "Offline");
            node.sub.push(format!("{} device{}", gone.len(), if gone.len() == 1 { "" } else { "s" }));
            node.dimmed = true;
            node.children = gone;
            router.children.push(node);
        }
    }

    attach(&mut router);

    // A virtual link reports a made-up speed (veth says 10 GbE).
    let wan_speed = up.port.as_ref().and_then(|p| s.links.iter().find(|l| &l.name == p && l.physical)).and_then(|l| l.speed_mbps);
    if let Some(speed) = wan_speed {
        router.side = speed_name(speed);
    }

    let mut internet = Node::new("internet", Icon::Internet, s.provider.as_deref().filter(|_| o.provider).unwrap_or("Internet"));
    internet.dimmed = !up.online;
    // The main provider stands level with the router, also while a backup does
    // its work or nothing does.
    let backup_works = up.provider && spares.first().is_some_and(|(place, _)| *place < up.place);
    if backup_works || (!up.online && !spares.is_empty()) {
        let mut main = spares.remove(0).1;
        main.id = "internet".into();
        let mut active = std::mem::replace(&mut internet, main);
        if let Some(port) = up.port.as_ref() {
            active.id = format!("port-{port}");
            let at = spares.partition_point(|(place, _)| *place < up.place);
            spares.insert(at, (up.place.clone(), active));
        }
    }
    router.feeds = spares.into_iter().map(|(_, node)| node).collect();
    // With several providers, say which of them the default route leaves through.
    if !router.feeds.is_empty() {
        let carrier = if internet.spare { router.feeds.iter_mut().find(|n| !n.spare) } else { Some(&mut internet) };
        if let Some(node) = carrier {
            node.sub.push("default route".into());
        }
    }
    router.link = up.description.clone();
    if let Some(traffic) = s.traffic.as_ref().filter(|_| o.traffic) {
        router.rate = traffic.wan;
        let text = traffic.wan.map_or_else(|| "measuring…".into(), rate_line);
        router.link = format!("{}\n{text}", router.link);
        // All of it leaves through a VPN: that network and its peer carry what the uplink does.
        let tunnel = format!("net-{}", up.device);
        if let Some(node) = router.children.iter_mut().find(|c| c.id == tunnel) {
            carry(node, traffic.wan);
            if let [only] = node.children.as_mut_slice() {
                carry(only, traffic.wan);
            }
        }
    }
    match gateway_node {
        Some(mut gateway) => {
            router.link = "LAN".into();
            gateway.children.push(router);
            internet.children.push(gateway);
        }
        None => internet.children.push(router),
    }

    own_pictures(&mut internet, &s.pictures);
    if o.traffic {
        totals(&mut internet);
    }
    if o.infra {
        infrastructure(&mut internet);
    }
    wrap(&mut internet);
    fold(&mut internet, o);

    let standby = |name: &str| {
        s.interfaces.iter().any(|i| net::upstream(i) && i.device.split('.').next() == Some(name))
    };
    let mut sockets: Vec<Socket> = s
        .links
        .iter()
        .filter(|l| l.physical && !wireless(&l.name))
        .map(|l| Socket {
            name: l.name.clone(),
            up: l.up,
            speed_mbps: l.speed_mbps,
            wan: up.port.as_ref() == Some(&l.name) || sides.wan_ports.contains(l.name.as_str()) || standby(&l.name),
        })
        .collect();
    sockets.sort_by(|a, b| a.name.cmp(&b.name));
    let mut unknown = Vec::new();
    badges(&internet, &mut unknown);
    Tree { root: internet, online, offline, sockets, unknown }
}
