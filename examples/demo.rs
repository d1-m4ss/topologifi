//! An invented home network, for screenshots: prints the answer of `render` for
//! the given view, e.g. `cargo run --example demo -- signal,traffic,vpn`.
//! With `multi` as a second word it also has a switch and a second access point
//! behind the router: `cargo run --example demo -- signal multi`.

use std::collections::HashMap;
use std::net::IpAddr;
use topologifi::model::*;
use topologifi::traffic::Traffic;
use topologifi::{render, rpc};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn mac(n: u8) -> Mac {
    [0x02, 0x11, 0x22, 0x33, 0x44, n]
}

/// number, name, address, wired port or radio, signal, bits per second down and up
type Device = (u8, &'static str, &'static str, &'static str, Option<i8>, u64, u64);

/// A switch on the router's `lan2` socket and an access point behind it.
fn remotes() -> Vec<Remote> {
    let port = |name: &str, speed: u32, macs: Vec<Mac>| RemotePort { name: name.into(), up: true, speed_mbps: Some(speed), macs };
    vec![
        Remote {
            name: "switch-office".into(),
            kind: RemoteKind::Switch,
            mac: Some(mac(40)),
            address: Some(ip("192.168.1.3")),
            model: "Example 8-port switch".into(),
            uplink: Some((String::new(), "lan2".into())),
            ports: vec![port("1", 1000, vec![mac(2)]), port("2", 1000, vec![mac(41)]), port("3", 100, vec![mac(3)])],
            radios: Vec::new(),
        },
        Remote {
            name: "ap-garden".into(),
            kind: RemoteKind::AccessPoint,
            mac: Some(mac(41)),
            address: Some(ip("192.168.1.4")),
            model: "Example Wi-Fi 6 AP".into(),
            uplink: None,
            ports: Vec::new(),
            radios: vec![Radio {
                ifname: "phy0-ap0".into(),
                ssid: "garden".into(),
                frequency_mhz: 2437,
                stations: vec![
                    Station { mac: mac(5), signal_dbm: Some(-58), tx_rate: Some(1440), via: None },
                    Station { mac: mac(6), signal_dbm: Some(-71), tx_rate: Some(720), via: None },
                ],
            }],
        },
    ]
}

fn main() {
    let show = std::env::args().nth(1).unwrap_or_default();
    let options = rpc::options(&format!("{{\"show\":\"{show}\"}}"));
    let multi = std::env::args().nth(2).as_deref() == Some("multi");

    let link = |name: &str, n: u8, master: Option<&str>, up: bool, speed: Option<u32>| Link {
        name: name.into(),
        mac: Some([0x02, 0xee, 0, 0, 0, n]),
        master: master.map(String::from),
        up,
        speed_mbps: speed,
        physical: name.starts_with("lan") || name == "wan",
        peer_mbps: None,
    };
    let devices: [Device; 12] = [
        (1, "nas", "192.168.1.10", "lan1", None, 18_400_000, 950_000),
        (2, "office-pc", "192.168.1.11", "lan2", None, 0, 0),
        (3, "printer", "192.168.1.12", "lan3", None, 0, 0),
        (4, "tv-livingroom", "192.168.1.13", "lan3", None, 7_800_000, 120_000),
        (5, "doorbell-cam", "192.168.1.20", "phy0-ap0", Some(-58), 0, 640_000),
        (6, "smart-plug", "192.168.1.21", "phy0-ap0", Some(-76), 0, 0),
        (7, "speaker-kitchen", "192.168.1.22", "phy0-ap0", Some(-52), 0, 0),
        (8, "alex-iphone", "192.168.1.30", "phy1-ap0", Some(-47), 3_100_000, 210_000),
        (9, "sam-macbook-air", "192.168.1.31", "phy1-ap0", Some(-55), 22_000_000, 1_400_000),
        (10, "ipad", "192.168.1.32", "phy1-ap0", Some(-61), 0, 0),
        (11, "game-console-ps5", "192.168.1.33", "phy1-ap0", Some(-49), 41_000_000, 600_000),
        // Nobody has recognised this one: no static lease.
        (12, "esp32-sensor", "192.168.1.57", "phy0-ap0", Some(-63), 0, 0),
    ];

    let radio = |ifname: &str, ssid: &str, frequency: u32| Radio {
        ifname: ifname.into(),
        ssid: ssid.into(),
        frequency_mhz: frequency,
        stations: devices
            .iter()
            .filter(|d| d.3 == ifname)
            .map(|d| Station { mac: mac(d.0), signal_dbm: d.4, tx_rate: Some(8_660), via: None })
            .collect(),
    };
    let peer = |name: &str, address: &str, system: &str, online: bool| Peer {
        name: name.into(),
        address: address.into(),
        system: system.into(),
        online,
    };

    let total = devices.iter().fold((0, 0), |sum, d| (sum.0 + d.5, sum.1 + d.6));
    let snapshot = Snapshot {
        hostname: "OpenWrt".into(),
        model: "Example router".into(),
        links: vec![
            link("br-lan", 0, None, true, None),
            link("lan1", 1, Some("br-lan"), true, Some(2500)),
            // The PC can do gigabit; the cable only manages 100.
            Link { peer_mbps: Some(1000), ..link("lan2", 2, Some("br-lan"), true, Some(100)) },
            link("lan3", 3, Some("br-lan"), true, Some(1000)),
            link("lan4", 4, None, false, None),
            link("wan", 5, None, true, Some(2500)),
            link("phy0-ap0", 6, Some("br-lan"), true, None),
            link("phy1-ap0", 7, Some("br-lan"), true, None),
        ],
        fdb: devices
            .iter()
            .map(|d| FdbEntry { mac: mac(d.0), port: d.3.into(), bridge: "br-lan".into() })
            .collect(),
        neighbours: devices
            .iter()
            .map(|d| Neighbour { mac: mac(d.0), address: ip(d.2), device: "br-lan".into(), fresh: true })
            .collect(),
        routes: vec![DefaultRoute { device: "wan".into(), gateway: None, metric: 0 }],
        radios: vec![radio("phy0-ap0", "Home-IoT", 2437), radio("phy1-ap0", "Home", 5180)],
        hosts: devices
            .iter()
            .filter(|d| d.0 != 12)
            .map(|d| StaticHost { name: d.1.into(), macs: vec![mac(d.0)], address: None })
            .chain([StaticHost { name: "old-laptop".into(), macs: vec![mac(40)], address: Some(ip("192.168.1.40")) }])
            .collect(),
        interfaces: vec![
            Interface { name: "lan".into(), device: "br-lan".into(), proto: "static".into(), gateway: false, metric: 0 },
            Interface { name: "wan".into(), device: "wan".into(), proto: "dhcp".into(), gateway: false, metric: 0 },
            Interface { name: "wan2".into(), device: "lan4".into(), proto: "dhcp".into(), gateway: false, metric: 0 },
        ],
        leases: vec![Lease { mac: mac(12), address: ip("192.168.1.57"), name: "esp32-sensor".into() }],
        events: vec![
            LinkEvent { time: "Mon 18:02:11".into(), device: "lan2".into(), state: "Up 100Mbps/Full".into() },
            LinkEvent { time: "Mon 18:02:04".into(), device: "lan2".into(), state: "Down".into() },
        ],
        tunnels: vec![Tunnel {
            name: "tailscale0".into(),
            kind: "Tailscale".into(),
            peers: vec![
                peer("travel-laptop", "100.64.0.2", "macOS", true),
                peer("phone-away", "100.64.0.3", "iOS", true),
                peer("backup-box", "100.64.0.4", "linux", false),
            ],
        }],
        traffic: Some(Traffic {
            wan: Some(total),
            devices: devices.iter().filter(|d| d.5 + d.6 > 0).map(|d| (ip(d.2), (d.5, d.6))).collect::<HashMap<_, _>>(),
        }),
        provider: Some("Example Fiber".into()),
        lan_address: Some(ip("192.168.1.1")),
        // What the owner saved on this machine, so the page can be tried with names and pictures.
        aliases: topologifi::alias::read(),
        remotes: if multi { remotes() } else { Vec::new() },
        ..Snapshot::default()
    };
    println!("{}", rpc::answer(&render(&snapshot, &options)));
}
