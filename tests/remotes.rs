use std::net::IpAddr;
use topologifi::model::*;
use topologifi::tree::{self, Options};

fn mac(n: u8) -> Mac {
    [0x02, 0, 0, 0, 0, n]
}

fn tree() -> tree::Tree {
    let lan = Link { name: "br-lan".into(), mac: Some(mac(1)), up: true, physical: false, ..Link::default() };
    let port = Link {
        name: "eth1".into(),
        mac: Some(mac(2)),
        master: Some("br-lan".into()),
        up: true,
        physical: false,
        ..Link::default()
    };
    let core = Remote {
        name: "core".into(),
        kind: RemoteKind::Switch,
        mac: Some(mac(10)),
        address: Some("192.0.2.10".parse::<IpAddr>().unwrap()),
        model: "Test switch".into(),
        ports: vec![
            RemotePort { name: "1".into(), up: true, speed_mbps: Some(1000), macs: vec![mac(20)] },
            RemotePort { name: "2".into(), up: true, speed_mbps: Some(100), macs: vec![mac(21)] },
        ],
        ..Remote::default()
    };
    let ap = Remote {
        name: "wifi-ap".into(),
        kind: RemoteKind::AccessPoint,
        mac: Some(mac(20)),
        address: Some("192.0.2.20".parse::<IpAddr>().unwrap()),
        model: "Test AP".into(),
        radios: vec![Radio {
            ifname: "phy0-ap0".into(),
            ssid: "home".into(),
            frequency_mhz: 5180,
            stations: vec![Station { mac: mac(30), signal_dbm: Some(-55), tx_rate: Some(866), via: None }],
        }],
        ..Remote::default()
    };
    let s = Snapshot {
        hostname: "router".into(),
        links: vec![lan, port],
        interfaces: vec![Interface {
            name: "lan".into(),
            device: "br-lan".into(),
            proto: "static".into(),
            gateway: false,
            metric: 0,
        }],
        fdb: vec![
            FdbEntry { mac: mac(10), port: "eth1".into(), bridge: "br-lan".into() },
            FdbEntry { mac: mac(20), port: "eth1".into(), bridge: "br-lan".into() },
            FdbEntry { mac: mac(21), port: "eth1".into(), bridge: "br-lan".into() },
            FdbEntry { mac: mac(30), port: "eth1".into(), bridge: "br-lan".into() },
        ],
        remotes: vec![core, ap],
        ..Snapshot::default()
    };
    tree::build(&s, &Options::default())
}

fn find<'a>(node: &'a tree::Node, id: &str) -> Option<&'a tree::Node> {
    node.find(id)
}

#[test]
fn a_switch_and_an_access_point_are_placed_under_their_uplink() {
    let t = tree();
    let port = find(&t.root, "port-eth1").expect("eth1 port");
    let core = find(port, "rem-core").expect("switch under eth1");
    assert_eq!(core.icon, tree::Icon::Switch);
    let ap = find(core, "rem-core-p-1-rem-wifi-ap").or_else(|| find(core, "rem-wifi-ap"));
    assert!(ap.is_some(), "access point under the switch port");
    let radio = find(core, "rem-wifi-ap-r-phy0-ap0").expect("radio of the access point");
    assert!(find(radio, "c-02000000001e").is_some(), "station under the radio");
}

#[test]
fn a_switch_port_shows_its_wired_client_and_not_the_same_client_twice() {
    let t = tree();
    let core = find(&t.root, "rem-core").expect("switch");
    let port = find(core, "rem-core-p-2").expect("port 2");
    assert!(find(port, "c-020000000015").is_some());
    let eth1 = find(&t.root, "port-eth1").expect("eth1");
    let flat = eth1.children.iter().find(|n| n.id == "c-020000000015");
    assert!(flat.is_none(), "the client must not also hang off eth1");
}
