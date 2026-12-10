//! The pure part on synthetic networks (no real devices).

use topologifi::collect::{
    bridge_vlans, parse_address, parse_brforward, parse_default_route, parse_leases, parse_link, parse_neighbour,
    parse_station, static_hosts,
};
use topologifi::model::*;
use topologifi::netlink::attribute;
use topologifi::tree::{build, Node, Options};
use topologifi::{layout, render, rpc, uci};

const fn mac(last: u8) -> Mac {
    [0x02, 0, 0, 0, 0, last]
}

fn link(name: &str, own: u8, master: Option<&str>, up: bool, speed: Option<u32>) -> Link {
    Link {
        name: name.into(),
        mac: Some([0x02, 0xff, 0, 0, 0, own]),
        master: master.map(String::from),
        up,
        speed_mbps: speed,
        physical: name.starts_with("lan") || name.starts_with("eth"),
        peer_mbps: None,
    }
}

fn iface(name: &str, device: &str, proto: &str) -> Interface {
    Interface { name: name.into(), device: device.into(), proto: proto.into(), gateway: false, metric: 0 }
}

fn learned(m: u8, port: &str) -> FdbEntry {
    FdbEntry { mac: mac(m), port: port.into(), bridge: "br-lan".into() }
}

fn neighbour(m: u8, address: &str, fresh: bool) -> Neighbour {
    Neighbour { mac: mac(m), address: address.parse().unwrap(), device: "br-lan".into(), fresh }
}

fn host(name: &str, macs: &[u8], address: &str) -> StaticHost {
    StaticHost { name: name.into(), macs: macs.iter().map(|&m| mac(m)).collect(), address: address.parse().ok() }
}

/// PPPoE on lan5, one wired host on lan1, a phone on 5 GHz.
fn home() -> Snapshot {
    Snapshot {
        hostname: "router".into(),
        links: vec![
            link("br-lan", 0, None, true, None),
            link("lan1", 1, Some("br-lan"), true, Some(2500)),
            link("lan2", 2, Some("br-lan"), false, None),
            link("lan4", 4, None, false, None),
            link("lan5", 5, None, true, Some(1000)),
            link("phy0-ap0", 6, Some("br-lan"), true, None),
            link("phy1-ap0", 7, Some("br-lan"), true, None),
            link("pppoe-wan", 8, None, true, None),
        ],
        fdb: vec![learned(1, "lan1"), learned(2, "phy1-ap0")],
        neighbours: vec![neighbour(1, "192.168.1.10", true), neighbour(2, "192.168.1.20", false)],
        routes: vec![DefaultRoute { device: "pppoe-wan".into(), gateway: None, metric: 0 }],
        radios: vec![
            Radio {
                ifname: "phy1-ap0".into(),
                ssid: "net5".into(),
                frequency_mhz: 5500,
                stations: vec![Station { mac: mac(2), signal_dbm: Some(-53), tx_rate: Some(12009), via: None }],
            },
            Radio { ifname: "phy0-ap0".into(), ssid: "net2".into(), frequency_mhz: 2472, stations: vec![] },
        ],
        hosts: vec![host("nas", &[1], "192.168.1.10"), host("iphone", &[2], "192.168.1.20")],
        interfaces: vec![
            iface("lan", "br-lan", "static"),
            iface("wan", "lan5", "pppoe"),
            iface("wan2", "lan4", "dhcp"),
        ],
        lan_address: "192.168.1.1".parse().ok(),
        ..Snapshot::default()
    }
}

fn ids(node: &Node) -> Vec<String> {
    node.children.iter().map(|c| c.id.clone()).collect()
}

fn get<'a>(root: &'a Node, id: &str) -> &'a Node {
    root.find(id).unwrap_or_else(|| panic!("no node {id}"))
}

fn show(words: &str) -> Options {
    rpc::options(&format!("{{\"show\":\"{words}\"}}"))
}

#[test]
fn wan_uplink_ports_radios_and_clients() {
    let t = build(&home(), &Options::default());
    assert_eq!(ids(&t.root), ["router"]);
    let router = get(&t.root, "router");
    assert_eq!(router.link, "WAN · lan5 · PPPoE");
    assert_eq!(router.sub, ["192.168.1.1"]);
    assert_eq!(router.side, "1 GbE");
    // lan2 has no cable, lan4 is the backup WAN and stands left of the router, radios go by frequency.
    assert_eq!(ids(router), ["port-lan1", "radio-phy0-ap0", "radio-phy1-ap0"]);
    assert_eq!(router.feeds.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["port-lan4"]);
    assert_eq!(get(router, "port-lan1").sub, ["2.5 GbE"]);
    assert_eq!(ids(get(router, "port-lan1")), ["c-020000000001"]);
    assert_eq!(get(router, "radio-phy0-ap0").label, "2.4 GHz");
    assert!(get(router, "radio-phy0-ap0").sub.is_empty());
    assert!(get(router, "radio-phy0-ap0").children.is_empty());
    let phone = &get(router, "radio-phy1-ap0").children[0];
    assert_eq!(phone.label, "iphone");
    assert_eq!(phone.sub, ["192.168.1.20"]);
    assert_eq!((t.online, t.offline), (2, 0));
}

#[test]
fn labels_follow_the_options() {
    let t = build(&home(), &show("signal,ssid,channel,wifi,wired"));
    // One label per line, none cut off.
    assert_eq!(get(&t.root, "c-020000000002").sub[1..], ["-53 dBm", "1200 Mbit/s", "Ch. 100", "net5"]);
    let svg = render(&home(), &show("signal,ssid,channel,wifi,wired")).svg;
    for line in ["-53 dBm", "1200 Mbit/s", "net5"] {
        assert!(svg.contains(&format!(">{line}</text>")), "{line}");
    }
    assert_eq!(get(&t.root, "c-020000000001").sub[1], "2.5 GbE");
    assert_eq!(get(&t.root, "radio-phy1-ap0").sub, ["Ch. 100", "net5"]);
}

#[test]
fn idle_ports_appear_on_request() {
    let t = build(&home(), &show("idle"));
    let router = get(&t.root, "router");
    assert!(get(router, "port-lan2").dimmed);
    assert_eq!(get(router, "port-lan4").sub, ["WAN · lan4 · DHCP", "not connected"]);
    assert!(router.find("port-lan5").is_none(), "the uplink is the line above the router");
    // A WAN socket is never among the ports of the home, whichever view lists them all.
    for view in ["idle", "infra", "infra,idle"] {
        let t = build(&home(), &show(view));
        let ports = ids(get(&t.root, "router"));
        assert!(ports.contains(&"port-lan2".to_string()), "{view}");
        assert!(!ports.iter().any(|p| p == "port-lan4" || p == "port-lan5"), "{view}");
        assert!(t.root.find("port-lan4").is_some(), "{view}");
    }
}

#[test]
fn several_macs_behind_a_port_mean_a_switch() {
    let mut s = home();
    s.fdb.push(learned(3, "lan1"));
    let t = build(&s, &Options::default());
    let port = get(&t.root, "port-lan1");
    assert_eq!(ids(port), ["sw-lan1"]);
    assert_eq!(get(port, "sw-lan1").children.len(), 2);
    assert_eq!(get(port, "sw-lan1").sub, ["2 devices"]);
}

#[test]
fn many_addresses_on_one_mac_are_one_node_with_the_configured_one_first() {
    let mut s = home();
    for last in [5, 6, 7] {
        s.neighbours.push(neighbour(1, &format!("192.168.1.{last}"), true));
    }
    let t = build(&s, &Options::default());
    assert_eq!(get(&t.root, "c-020000000001").sub, ["192.168.1.10 +3"]);
    assert_eq!(get(&t.root, "port-lan1").children.len(), 1);
}

#[test]
fn icons_follow_names_and_address_count() {
    use topologifi::tree::Icon;
    let mut s = home();
    let icon = |s: &Snapshot| get(&build(s, &Options::default()).root, "c-020000000001").icon;
    for (name, expected) in [
        ("IPC-1234", Icon::Camera),
        ("cam-1", Icon::Camera),
        ("ipad", Icon::Tablet),
        ("kindle", Icon::Reader),
        ("m3pro", Icon::Laptop),
        ("macbook-air", Icon::Laptop),
        ("tasmota-1", Icon::Plug),
        ("galaxy-watch", Icon::Watch),
        ("pixel-9", Icon::Phone),
        ("ps5", Icon::Console),
        ("work-pc", Icon::Computer),
        ("appletv", Icon::Streamer),
        ("living-room-tv", Icon::Screen),
        ("living-room-lamp", Icon::Bulb),
        ("matvey-pc", Icon::Computer),
        ("matveys-macbook-pro", Icon::Laptop),
        ("android-tv", Icon::Screen),
        ("redmi-tv", Icon::Screen),
        ("kitchentv", Icon::Screen),
        ("Galaxy Tab S9", Icon::Tablet),
        ("Apple TV", Icon::Streamer),
        ("Desk phone", Icon::DeskPhone),
        ("floor-lamp-plug", Icon::Plug),
        ("anastasia", Icon::Computer),
        ("synology-nas", Icon::Server),
        ("nas01", Icon::Server),
        ("tasmota-light", Icon::Bulb),
        ("shelly-bulb", Icon::Bulb),
        ("netatmo-welcome", Icon::Computer),
        ("tado-heating", Icon::Thermostat),
        ("estado", Icon::Computer),
        ("tado-thermostat", Icon::Thermostat),
        ("roborock-s7", Icon::Vacuum),
        ("hue-bridge", Icon::Hub),
        ("wifi-bridge", Icon::Computer),
        ("rpi4", Icon::Board),
        ("ap-hall", Icon::AccessPoint),
        ("miele-dishwasher", Icon::Appliance),
        ("nuki-lock", Icon::Lock),
        ("aqara-sensor", Icon::Sensor),
        ("raspberrypi", Icon::Board),
        ("yealink-t46", Icon::DeskPhone),
        ("macmini", Icon::Computer),
        ("beethoven-pc", Icon::Computer),
        ("dreamer-laptop", Icon::Laptop),
        ("boiler-room-pc", Icon::Computer),
        ("kodiak", Icon::Computer),
        ("matvey", Icon::Computer),
        ("galaxy-book3", Icon::Laptop),
        ("pixelbook", Icon::Laptop),
        ("headphones", Icon::Computer),
        ("AS17Phone", Icon::Phone),
        ("honorine", Icon::Computer),
        ("provenance", Icon::Computer),
        ("yalestown", Icon::Computer),
        ("watchtower", Icon::Computer),
        ("coffee-machine", Icon::Computer),
        ("macro-pad", Icon::Computer),
        ("dmitrys-air", Icon::Laptop),
        ("philips-air", Icon::Computer),
        ("chair", Icon::Computer),
        ("dmitrys-imac", Icon::Computer),
        ("apple-watch-anna", Icon::Watch),
        ("tv-room", Icon::Screen),
        ("dreame-d10", Icon::Vacuum),
        ("kodi", Icon::Streamer),
        ("homenas", Icon::Server),
        ("mynas", Icon::Server),
        ("nasbox", Icon::Server),
        ("box", Icon::Computer),
    ] {
        s.hosts[0].name = name.into();
        assert_eq!(icon(&s), expected, "{name}");
    }
    // Neither a name nor a vendor: not known to be a computer, unless it has many addresses.
    s.hosts[0].name = String::new();
    assert_eq!(icon(&s), Icon::Device, "unnamed");
    for last in [5, 6, 7] {
        s.neighbours.push(neighbour(1, &format!("192.168.1.{last}"), true));
    }
    s.hosts[0].name = "box".into();
    assert_eq!(icon(&s), Icon::Server);
    s.hosts[0].name = String::new();
    assert_eq!(icon(&s), Icon::Server, "unnamed with many addresses");
    // An unknown name on Wi-Fi is just a device.
    s.hosts[1].name = "thing-9".into();
    assert_eq!(get(&build(&s, &Options::default()).root, "c-020000000002").icon, Icon::Device);
}

#[test]
fn offline_hosts_collapse_by_name() {
    let mut s = home();
    // "iphone" is online under mac 2: its other random MAC is noise.
    s.hosts.push(host("iphone", &[30], "192.168.1.30"));
    s.hosts.push(host("tablet", &[31, 32], "192.168.1.31"));
    s.hosts.push(host("tablet", &[33], "192.168.1.33"));
    let hidden = build(&s, &Options::default());
    assert!(hidden.root.find("offline").is_none());
    assert_eq!((hidden.online, hidden.offline), (2, 1));
    let t = build(&s, &show("offline"));
    let offline = get(&t.root, "offline");
    assert_eq!(offline.children.len(), 1);
    assert_eq!(offline.children[0].label, "tablet");
    assert!(offline.children[0].dimmed);
}

#[test]
fn a_stale_neighbour_without_a_port_is_offline_and_a_fresh_one_is_loose() {
    let mut s = home();
    s.neighbours.push(neighbour(40, "192.168.1.40", false));
    s.neighbours.push(neighbour(41, "192.168.1.41", true));
    let t = build(&s, &show("offline"));
    assert_eq!(ids(get(&t.root, "loose")), ["c-020000000029"]);
    assert_eq!(ids(get(&t.root, "offline")), ["c-020000000028"]);
}

#[test]
fn router_and_multicast_addresses_are_not_clients() {
    let mut s = home();
    s.fdb.push(FdbEntry { mac: [0x02, 0xff, 0, 0, 0, 1], port: "lan1".into(), bridge: "br-lan".into() });
    s.fdb.push(FdbEntry { mac: [0x01, 0, 0x5e, 0, 0, 1], port: "lan1".into(), bridge: "br-lan".into() });
    // A neighbour on the WAN side is not a LAN client.
    s.neighbours.push(Neighbour { mac: mac(50), address: "192.0.2.1".parse().unwrap(), device: "lan5".into(), fresh: true });
    assert_eq!(build(&s, &Options::default()).online, 2);
}

#[test]
fn uplink_through_a_gateway_inside_the_lan() {
    let mut s = home();
    s.routes = vec![DefaultRoute { device: "br-lan".into(), gateway: "192.168.1.10".parse().ok(), metric: 0 }];
    let t = build(&s, &Options::default());
    assert_eq!(ids(&t.root), ["gateway"]);
    assert_eq!(ids(get(&t.root, "gateway")), ["router"]);
    assert!(get(&t.root, "port-lan1").children.is_empty(), "the gateway is drawn once");
}

#[test]
fn no_default_route() {
    let mut s = home();
    s.routes.clear();
    let t = build(&s, &Options::default());
    assert!(t.root.dimmed);
    assert_eq!(get(&t.root, "router").link, "no default route");
}

#[test]
fn dhcp_wan_directly_on_a_port() {
    let mut s = home();
    s.routes = vec![DefaultRoute { device: "lan5".into(), gateway: None, metric: 0 }];
    s.interfaces[1].proto = "dhcp".into();
    let t = build(&s, &Options::default());
    assert_eq!(get(&t.root, "router").link, "WAN · lan5 · DHCP");
}

#[test]
fn vlan_filtering_bridge() {
    let mut s = home();
    s.interfaces[0].device = "br-lan.10".into();
    for n in &mut s.neighbours {
        n.device = "br-lan.10".into();
    }
    let t = build(&s, &Options::default());
    assert_eq!(get(&t.root, "c-020000000001").sub, ["192.168.1.10"]);
    assert!(t.root.find("port-lan1").is_some());
}

#[test]
fn folding_hides_children_and_says_how_many() {
    let o = rpc::options(r#"{"fold":"router,unknown","ubus_rpc_session":"x"}"#);
    let t = build(&home(), &o);
    let router = get(&t.root, "router");
    assert!(router.folded && router.children.is_empty());
    assert_eq!(router.hidden, 3);
    assert!(render(&home(), &o).svg.contains(">+3</text>"));
}

#[test]
fn hostile_names_are_inert() {
    let mut s = home();
    s.hosts[0].name = "<img src=x onerror=alert(1)>\"'&\u{1}".into();
    s.radios[0].ssid = "</title><script>".into();
    let svg = render(&s, &show("ssid")).svg;
    assert!(!svg.contains("<img") && !svg.contains("<script") && !svg.contains('\u{1}'));
    assert!(svg.contains("&lt;img src=x onerror=a"));
    assert_eq!(svg.matches("<title>").count(), svg.matches("</title>").count());
}

#[test]
fn nodes_do_not_overlap() {
    let mut s = home();
    for i in 100..130 {
        s.hosts.push(host(&format!("off-{i}"), &[i], ""));
    }
    for i in 60..70 {
        s.fdb.push(learned(i, "phy1-ap0"));
    }
    let t = build(&s, &show("offline,idle"));
    let l = layout::place(&t.root);
    let mut all = Vec::new();
    let mut stack = vec![&l.root];
    while let Some(p) = stack.pop() {
        all.push((p.x, p.y));
        assert!(p.x < l.width && p.y < l.height);
        stack.extend(p.children.iter());
    }
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert!(a.1.abs_diff(b.1) >= 88 || a.0.abs_diff(b.0) >= layout::COLUMN, "{a:?} {b:?}");
        }
    }
}

#[test]
fn empty_snapshot_still_draws() {
    let r = render(&Snapshot::default(), &Options::default());
    assert!(r.svg.starts_with("<svg") && r.svg.ends_with("</svg>"));
}

#[test]
fn bridge_table_records() {
    let mut data = vec![2, 0, 0, 0, 0, 1, 0x02, 0, 0, 0, 0, 0, 0x01, 0, 0, 0];
    data.extend([2, 0, 0, 0, 0, 2, 3, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    // A port number above 255 uses the second byte; local entries are dropped.
    assert_eq!(parse_brforward(&data), [(mac(1), 0x0102)]);
}

#[test]
fn nl80211_station_message() {
    let rate = [attribute(1, &540u16.to_ne_bytes()), attribute(5, &12009u32.to_ne_bytes())].concat();
    let info = [attribute(7, &[(-61i8) as u8]), attribute(8, &rate)].concat();
    let message = [vec![0u8; 4], attribute(6, &mac(9)), attribute(0x8000 | 21, &info)].concat();
    let s = parse_station(&message).unwrap();
    assert_eq!((s.mac, s.signal_dbm, s.tx_rate), (mac(9), Some(-61), Some(12009)));
}

#[test]
fn config_files() {
    let sections = uci::parse(
        "config host\n\toption name 'a b'\n\tlist mac '02:00:00:00:00:01'\n\tlist mac '02:00:00:00:00:02'\n\
         \toption ip '192.168.1.5' # comment\nconfig host 'x'\n\toption mac \"02:00:00:00:00:03 02:00:00:00:00:04\"\n\
         \toption name 'it'\\''s'\n",
    );
    let hosts = static_hosts(&sections);
    assert_eq!(hosts[0].name, "a b");
    assert_eq!(hosts[0].macs, [mac(1), mac(2)]);
    assert_eq!(hosts[0].address, "192.168.1.5".parse().ok());
    assert_eq!(hosts[1].macs, [mac(3), mac(4)]);
    assert_eq!(hosts[1].name, "it's");
    let leases = parse_leases("1796000000 02:00:00:00:00:01 192.168.1.5 phone 01:aa\nduid 00:01\n");
    assert_eq!((leases.len(), leases[0].name.as_str()), (1, "phone"));
}

#[test]
fn rpc_arguments_and_answer() {
    let members = rpc::string_members(r#"{ "n": 5, "a": ["}", {"b": 1}], "show": "ssid\u0041", "t": true }"#);
    assert_eq!(members.get("show").map(String::as_str), Some("ssidA"));
    assert_eq!(members.len(), 1);
    for broken in ["", "nonsense", "{\"a\":", "{\"a\" 1}", "{\"a\":\"x", "[1]", "{,,,"] {
        rpc::string_members(broken);
    }
    let answer = rpc::answer(&render(&home(), &Options::default()));
    let parsed: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert!(parsed["svg"].as_str().unwrap().starts_with("<svg"));
    assert_eq!(parsed["online"], 2);
    serde_json::from_str::<serde_json::Value>(rpc::SIGNATURE).unwrap();
    let members = rpc::string_members(r#"{"mac":"020000000001","name":"a\"b"}"#);
    assert_eq!(members["name"], "a\"b");
}

fn route(device: &str) -> Vec<DefaultRoute> {
    vec![DefaultRoute { device: device.into(), gateway: None, metric: 0 }]
}

fn vlan(id: &str, ports: &[&str]) -> BridgeVlan {
    BridgeVlan { bridge: "br-lan".into(), vlan: id.into(), ports: ports.iter().map(|p| p.to_string()).collect() }
}

#[test]
fn a_routed_lan_port_is_not_a_standby_wan() {
    let mut s = home();
    s.links.push(link("eth2", 20, None, true, Some(100)));
    s.interfaces.push(iface("iot", "eth2", "static"));
    s.neighbours.push(Neighbour { mac: mac(60), address: "192.168.2.5".parse().unwrap(), device: "eth2".into(), fresh: true });
    let t = build(&s, &show("idle"));
    let port = get(&t.root, "port-eth2");
    assert_eq!(port.sub, ["100 Mbit/s"]);
    assert_eq!(ids(port), ["c-02000000003c"]);
}

#[test]
fn a_wan_vlan_on_the_lan_bridge_stays_upstream() {
    let mut s = home();
    s.links.push(link("lan3", 3, Some("br-lan"), true, Some(1000)));
    s.bridge_vlans = vec![vlan("1", &["lan1", "lan2"]), vlan("2", &["lan3"])];
    s.interfaces = vec![iface("lan", "br-lan.1", "static"), iface("wan", "br-lan.2", "dhcp")];
    s.routes = route("br-lan.2");
    for n in &mut s.neighbours {
        n.device = "br-lan.1".into();
    }
    s.fdb.push(learned(60, "lan3"));
    s.neighbours.push(Neighbour { mac: mac(60), address: "192.0.2.1".parse().unwrap(), device: "br-lan.2".into(), fresh: true });
    let t = build(&s, &show("idle,offline"));
    assert_eq!(get(&t.root, "router").link, "WAN · lan3 · DHCP");
    assert!(t.root.find("port-lan3").is_none());
    assert!(t.root.find("c-02000000003c").is_none());
    assert_eq!(t.online, 2);
}

#[test]
fn an_isp_vlan_names_the_socket() {
    let mut s = home();
    s.interfaces[1] = iface("wan", "lan5.35", "dhcp");
    s.routes = route("lan5.35");
    let t = build(&s, &show("idle"));
    assert_eq!(get(&t.root, "router").link, "WAN · lan5 · DHCP");
    assert!(t.root.find("port-lan5").is_none());
}

#[test]
fn container_bridges_are_left_out() {
    let mut s = home();
    s.links.push(link("docker0", 20, None, true, None));
    s.links.push(link("veth1", 21, Some("docker0"), true, None));
    s.interfaces.push(iface("docker", "docker0", "none"));
    s.fdb.push(FdbEntry { mac: mac(60), port: "veth1".into(), bridge: "docker0".into() });
    let t = build(&s, &show("idle"));
    assert!(t.root.find("port-veth1").is_none());
    assert_eq!(t.online, 2);
}

#[test]
fn a_virtual_port_is_not_drawn_as_a_socket() {
    let mut s = home();
    s.links.push(link("veth0", 20, Some("br-lan"), true, None));
    assert!(build(&s, &Options::default()).root.find("port-veth0").is_none());
    s.fdb.push(learned(60, "veth0"));
    let t = build(&s, &Options::default());
    assert_eq!(get(&t.root, "port-veth0").sub, ["virtual"]);
}

#[test]
fn hosts_behind_a_wds_repeater_hang_under_it() {
    let mut s = home();
    s.links.push(link("phy1-ap0.sta1", 20, Some("br-lan"), true, None));
    s.radios[0].stations[0].via = Some("phy1-ap0.sta1".into());
    s.fdb = vec![learned(1, "lan1"), learned(2, "phy1-ap0.sta1"), learned(60, "phy1-ap0.sta1")];
    let t = build(&s, &show("idle"));
    assert_eq!(ids(get(&t.root, "c-020000000002")), ["c-02000000003c"]);
    assert!(t.root.find("port-phy1-ap0.sta1").is_none());
}

#[test]
fn two_networks_on_one_band_show_their_names() {
    let mut s = home();
    s.radios.push(Radio { ifname: "phy1-ap1".into(), ssid: "guest".into(), frequency_mhz: 5500, stations: vec![] });
    let t = build(&s, &Options::default());
    assert_eq!(get(&t.root, "radio-phy1-ap0").sub, ["net5"]);
    assert_eq!(get(&t.root, "radio-phy1-ap1").sub, ["guest"]);
    assert!(get(&t.root, "radio-phy0-ap0").sub.is_empty());
}

#[test]
fn a_long_row_of_leaves_becomes_a_grid() {
    let mut s = home();
    for i in 60..72 {
        s.fdb.push(learned(i, "phy1-ap0"));
    }
    let t = build(&s, &Options::default());
    assert!(get(&t.root, "radio-phy1-ap0").grid);
    assert!(!get(&t.root, "router").grid);
}

#[test]
fn a_dumb_access_point_keeps_its_lan() {
    let mut s = home();
    s.interfaces = vec![iface("lan", "br-lan", "dhcp")];
    s.routes = vec![DefaultRoute { device: "br-lan".into(), gateway: "192.168.1.10".parse().ok(), metric: 0 }];
    let t = build(&s, &Options::default());
    assert_eq!(ids(&t.root), ["gateway"]);
    assert!(t.root.find("c-020000000002").is_some());
}

#[test]
fn bridge_vlan_sections() {
    let v = bridge_vlans(&uci::parse(
        "config bridge-vlan\n\toption device 'br-lan'\n\toption vlan '2'\n\tlist ports 'lan3:u*'\n\tlist ports 'lan4:t'\n",
    ));
    assert_eq!((v[0].bridge.as_str(), v[0].vlan.as_str()), ("br-lan", "2"));
    assert_eq!(v[0].ports, ["lan3", "lan4"]);
}

#[test]
fn own_pictures_replace_the_drawings() {
    let mut s = home();
    s.hosts[1].name = "John's iPhone".into();
    s.pictures = vec!["john-s-iphone.png".into(), "020000000001.webp".into(), "internet.svg".into(), "router.txt".into()];
    let t = build(&s, &Options::default());
    assert_eq!(get(&t.root, "c-020000000002").picture.as_deref(), Some("john-s-iphone.png"));
    assert_eq!(get(&t.root, "c-020000000001").picture.as_deref(), Some("020000000001.webp"));
    assert_eq!(t.root.picture.as_deref(), Some("internet.svg"));
    assert_eq!(get(&t.root, "router").picture, None);
    let svg = render(&s, &Options::default()).svg;
    assert!(svg.contains("<image href=\"/luci-static/resources/topologifi/devices/john-s-iphone.png\""));
    // The owner's picture is the logo of the main provider; the backup keeps the globe.
    assert_eq!(get(&t.root, "port-lan4").picture, None);
    s.interfaces.pop();
    assert!(!render(&s, &Options::default()).svg.contains("tpi-internet"));
}

#[test]
fn every_picture_used_is_defined_once() {
    let svg = render(&home(), &Options::default()).svg;
    for reference in svg.split("href=\"#").skip(1) {
        let id = reference.split('"').next().unwrap();
        assert_eq!(svg.matches(&format!("<symbol id=\"{id}\"")).count(), 1, "{id}");
    }
    assert!(!svg.contains("tpi-printer"));
}

#[test]
fn netlink_route_messages() {
    let ip = [192, 168, 1, 9];
    let index = |i: u32| i.to_ne_bytes();

    let mut link = vec![0u8; 4];
    link.extend(index(7));
    link.extend(0x10000u32.to_ne_bytes());
    link.extend([0u8; 4]);
    link.extend([attribute(3, b"lan1\0"), attribute(1, &mac(1)), attribute(10, &index(3))].concat());
    let (i, l, master) = parse_link(&link).unwrap();
    assert_eq!((i, l.name.as_str(), l.mac, l.up, master), (7, "lan1", Some(mac(1)), true, Some(3)));

    let neighbour = |state: u16| {
        let mut m = vec![2, 0, 0, 0];
        m.extend(index(7));
        m.extend(state.to_ne_bytes());
        m.extend([0u8; 2]);
        m.extend([attribute(1, &ip), attribute(2, &mac(1))].concat());
        m
    };
    assert_eq!(parse_neighbour(&neighbour(0x02)), Some((7, mac(1), ip.into(), true)));
    assert_eq!(parse_neighbour(&neighbour(0x04)), Some((7, mac(1), ip.into(), false)), "stale");
    assert_eq!(parse_neighbour(&neighbour(0x40)), None, "no ARP");

    let route = |dst_len: u8, table: u8| {
        let mut m = vec![2, dst_len, 0, 0, table, 3, 0, 1, 0, 0, 0, 0];
        m.extend([attribute(4, &index(7)), attribute(5, &ip), attribute(6, &index(100))].concat());
        m
    };
    assert_eq!(parse_default_route(&route(0, 254)), Some((7, Some(ip.into()), 100)));
    assert_eq!(parse_default_route(&route(24, 254)), None);
    assert_eq!(parse_default_route(&route(0, 100)), None);

    let mut address = vec![2, 24, 0, 0];
    address.extend(index(7));
    address.extend(attribute(1, &ip));
    assert_eq!(parse_address(&address), Some((7, ip.into())));

    for short in [&[][..], &[0u8; 5]] {
        assert!(parse_link(short).is_none() && parse_neighbour(short).is_none());
        assert!(parse_default_route(short).is_none() && parse_address(short).is_none());
    }
}

#[test]
fn odd_arguments_are_ignored() {
    let long = "x".repeat(65);
    let o = rpc::options(&format!("{{\"fold\":\"router,<b>,a b,{long},port-lan1.2\",\"show\":\"ssid,../x\"}}"));
    assert_eq!(o.folded.len(), 2);
    assert!(o.folded.contains("router") && o.folded.contains("port-lan1.2") && o.ssid);
}

/// Any change of the drawing shows up in review. To accept one:
/// `UPDATE_GOLDEN=1 cargo test golden`.
#[test]
fn golden_picture() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.svg");
    let svg = render(&home(), &show("signal,idle")).svg;
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, &svg).unwrap();
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), svg);
}

#[test]
fn weak_wifi_is_flagged_even_without_signal_labels() {
    let mut s = home();
    s.radios[0].stations[0].signal_dbm = Some(-70);
    assert_eq!(get(&build(&s, &Options::default()).root, "c-020000000002").warn, None);
    s.radios[0].stations[0].signal_dbm = Some(-71);
    let node = get(&build(&s, &show("signal")).root, "c-020000000002").clone();
    assert_eq!(node.warn.as_deref(), Some("weak signal -71 dBm"));
    assert!(!node.sub.iter().any(|l| l.contains("dBm")), "said once");
    let svg = render(&s, &Options::default()).svg;
    assert!(svg.contains("class=\"tp-warn\"") && svg.contains(">weak signal -71 dBm</text>"));
}

#[test]
fn a_slow_cable_is_flagged_only_if_the_device_can_do_more() {
    let warn = |speed: u32, peer: Option<u32>| {
        let mut s = home();
        s.links[1].speed_mbps = Some(speed);
        s.links[1].peer_mbps = peer;
        get(&build(&s, &Options::default()).root, "port-lan1").warn.clone()
    };
    assert_eq!(warn(100, Some(1000)).as_deref(), Some("device can do 1 GbE"));
    assert_eq!(warn(10, Some(2500)).as_deref(), Some("device can do 2.5 GbE"));
    assert_eq!(warn(10, Some(100)), None);
    assert_eq!(warn(100, None), None);
    assert_eq!(warn(1000, Some(2500)), None);
}

#[test]
fn the_backup_wan_is_drawn_only_if_configured() {
    let mut s = home();
    s.links[3].up = true;
    assert_eq!(get(&build(&s, &Options::default()).root, "port-lan4").sub, ["WAN · lan4 · DHCP", "standby"]);
    s.interfaces.pop();
    s.links[3].up = false;
    assert!(build(&s, &Options::default()).root.find("port-lan4").is_none());
}

#[test]
fn both_providers_stand_left_of_the_router_and_keep_their_places() {
    let mut s = home();
    s.links[3].up = true;
    let t = build(&s, &Options::default());
    assert!(!t.root.spare);
    assert!(get(&t.root, "port-lan4").spare && get(&t.root, "port-lan4").dimmed);
    let placed = layout::place(&t.root);
    let router = &placed.root.children[0];
    let backup = &router.feeds[0];
    assert_eq!(backup.x, placed.root.x);
    assert!(backup.y > placed.root.y && placed.height > backup.y + 60);
    let svg = render(&s, &Options::default()).svg;
    assert_eq!(svg.matches("tp-line tp-spare").count(), 1);
    assert!(svg.contains(">WAN · lan4 · DHCP</text>"));

    // The traffic moves to the backup: the pictures stay, the lines swap.
    s.links[4].up = false;
    s.routes = vec![DefaultRoute { device: "lan4".into(), gateway: None, metric: 10 }];
    let t = build(&s, &Options::default());
    assert_eq!((t.root.id.as_str(), t.root.spare, t.root.dimmed), ("internet", true, true));
    assert_eq!(t.root.sub, ["WAN · lan5 · PPPoE", "not connected"]);
    assert!(!get(&t.root, "port-lan4").spare);
    assert_eq!(get(&t.root, "port-lan4").sub, ["default route"]);
    assert_eq!(get(&t.root, "router").link, "WAN · lan4 · DHCP");
    assert_eq!(render(&s, &Options::default()).svg.matches("tp-line tp-spare").count(), 1);

    // Folding the router hides the home, not the providers.
    let folded = rpc::options("{\"fold\":\"router\"}");
    assert!(build(&s, &folded).root.find("port-lan4").is_some());
}

#[test]
fn with_several_providers_the_one_carrying_the_traffic_says_so() {
    // One provider only: nothing to tell apart.
    let mut s = home();
    s.interfaces.pop();
    assert!(!build(&s, &Options::default()).root.sub.iter().any(|t| t == "default route"));

    let mut s = home();
    s.links[3].up = true;
    let t = build(&s, &Options::default());
    assert_eq!(t.root.sub.last().map(String::as_str), Some("default route"));
    assert_eq!(get(&t.root, "port-lan4").sub, ["WAN · lan4 · DHCP", "standby"]);
    assert!(render(&s, &Options::default()).svg.contains(">default route</text>"));

    // Nothing carries it while no default route exists.
    s.routes.clear();
    let t = build(&s, &Options::default());
    assert!(!t.root.sub.iter().any(|t| t == "default route"));
    assert!(!get(&t.root, "port-lan4").sub.iter().any(|t| t == "default route"));
}

#[test]
fn without_a_default_route_the_main_provider_is_not_doubled() {
    let mut s = home();
    s.routes.clear();
    let t = build(&s, &Options::default());
    assert!(t.root.spare && t.root.dimmed);
    assert_eq!(t.root.sub, ["WAN · lan5 · PPPoE", "no internet"]);
    let router = get(&t.root, "router");
    assert_eq!(router.link, "no default route");
    assert_eq!(router.feeds.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["port-lan4"]);
    s.interfaces.pop();
    assert!(get(&build(&s, &Options::default()).root, "router").feeds.is_empty());
}

#[test]
fn a_tunnel_as_default_route_does_not_move_the_providers() {
    let mut s = home();
    s.links.push(link("tun0", 9, None, true, None));
    s.interfaces.push(iface("vpn", "tun0", "none"));
    s.routes = vec![DefaultRoute { device: "tun0".into(), gateway: None, metric: 0 }];
    let t = build(&s, &Options::default());
    assert!(!t.root.spare);
    let router = get(&t.root, "router");
    assert_eq!(router.link, "WAN · tun0 · none");
    assert_eq!(router.feeds.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["port-lan5", "port-lan4"]);
}

#[test]
fn the_metric_says_which_provider_is_the_main_one() {
    let mut s = home();
    s.links[3].up = true;
    s.interfaces[1].metric = 20;
    s.interfaces[2].metric = 10;
    let t = build(&s, &Options::default());
    // PPPoE on lan5 carries the traffic although lan4 is preferred: lan4 keeps the first place.
    assert_eq!(t.root.sub, ["WAN · lan4 · DHCP", "standby"]);
    assert!(!get(&t.root, "port-lan5").spare);
    assert_eq!(get(&t.root, "port-lan5").sub, ["default route"]);
    let config = "config interface 'wan'\n\toption device 'lan5'\n\toption proto 'dhcp'\n\toption metric '20'\n";
    assert_eq!(topologifi::collect::interfaces(&uci::parse(config))[0].metric, 20);
}

#[test]
fn new_devices_are_those_nobody_has_recognised() {
    let mut s = home();
    s.fdb.push(learned(3, "phy0-ap0"));
    s.radios[1].stations.push(Station { mac: mac(3), signal_dbm: Some(-40), tx_rate: None, via: None });
    let t = build(&s, &show("new"));
    assert_eq!(t.unknown, ["020000000003"]);
    assert!(get(&t.root, "c-020000000003").unknown && !get(&t.root, "c-020000000002").unknown);
    assert!(render(&s, &show("new")).svg.contains("data-new=\"1\""));
    assert!(build(&s, &Options::default()).unknown.is_empty());
    assert!(!render(&s, &Options::default()).svg.contains("data-new"));
    s.aliases = vec![Alias { mac: mac(3), name: String::new(), icon: String::new(), parent: None }];
    assert!(build(&s, &show("new")).unknown.is_empty());
}

#[test]
fn the_fastest_offered_speed() {
    use topologifi::ethtool::fastest;
    assert_eq!(fastest(&[]), None);
    assert_eq!(fastest(&[0b1111]), Some(100));
    assert_eq!(fastest(&[0b10_1111]), Some(1000));
    assert_eq!(fastest(&[1 << 12 | 0b10_1111]), Some(10000));
    assert_eq!(fastest(&[0b10_1111, 1 << 15]), Some(2500));
    assert_eq!(fastest(&[0, 1 << 16]), Some(5000));
}

#[test]
fn a_slow_socket_of_the_router_is_not_a_bad_cable() {
    use topologifi::ethtool::both;
    let (fast, gigabit) = (&[0b1111], &[0b10_1111]);
    assert_eq!(both(fast, gigabit), Some(100));
    assert_eq!(both(gigabit, fast), Some(100));
    assert_eq!(both(gigabit, gigabit), Some(1000));
    assert_eq!(both(gigabit, &[0]), None);
}

#[test]
fn all_mine_covers_only_what_is_on_the_screen() {
    let mut s = home();
    s.hosts.clear();
    let shown = |s: &Snapshot, o: &str| build(s, &show(o)).unknown;
    assert_eq!(shown(&s, "new"), ["020000000001", "020000000002"]);
    let mut folded = show("new");
    folded.folded.insert("port-lan1".into());
    assert_eq!(build(&s, &folded).unknown, ["020000000002"]);
    assert!(shown(&s, "new,infra").is_empty());
    // Seen in a lease only: off the map until offline devices are asked for.
    s.leases.push(Lease { mac: mac(9), address: "192.168.1.99".parse().unwrap(), name: "gone".into() });
    assert!(!shown(&s, "new").contains(&"020000000009".to_string()));
    assert!(shown(&s, "new,offline").contains(&"020000000009".to_string()));
}

#[test]
fn a_disabled_interface_is_no_backup_uplink() {
    let config = "config interface 'wan2'\n\toption device 'lan4'\n\toption proto 'dhcp'\n\toption disabled '1'\n";
    assert!(topologifi::collect::interfaces(&uci::parse(config)).is_empty());
}

/// Every node of a placed tree, with its position.
fn all<'a>(root: &'a layout::Placed<'a>) -> Vec<&'a layout::Placed<'a>> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        out.push(p);
        stack.extend(p.children.iter().chain(&p.feeds));
    }
    out
}

#[test]
fn the_map_can_grow_downwards() {
    let mut s = home();
    s.links[3].up = true;
    for i in 100..130 {
        s.hosts.push(host(&format!("off-{i}"), &[i], ""));
    }
    for i in 60..75 {
        s.fdb.push(learned(i, "phy1-ap0"));
    }
    let t = build(&s, &show("offline,idle"));
    let l = layout::place_as(&t.root, true);
    assert!(l.down);
    let nodes = all(&l.root);
    for p in &nodes {
        assert!(p.x + layout::COLUMN / 2 <= l.width && p.y + layout::tall(p.node) <= l.height, "{}", p.node.id);
        // A level is a row below its parent.
        assert!(p.children.iter().all(|c| c.y > p.y && c.y == p.children[0].y || p.node.grid), "{}", p.node.id);
    }
    // Nothing overlaps: another column of text, or beyond the height of the one above.
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            let (upper, lower) = if a.y <= b.y { (a, b) } else { (b, a) };
            assert!(
                a.x.abs_diff(b.x) >= layout::COLUMN || lower.y - upper.y >= layout::tall(upper.node),
                "{} {}",
                a.node.id,
                b.node.id
            );
        }
    }
    // A parent stands over the middle of its children; a grid has at most six in a row.
    let router = nodes.iter().find(|p| p.node.id == "router").unwrap();
    let (first, last) = (router.children[0].x, router.children.last().unwrap().x);
    assert!(first < router.x && router.x < last);
    let radio = nodes.iter().find(|p| p.node.id == "radio-phy1-ap0").unwrap();
    assert!(radio.node.grid);
    let mut columns: Vec<u32> = radio.children.iter().map(|c| c.x).collect();
    columns.dedup();
    columns.sort_unstable();
    columns.dedup();
    assert!((3..=6).contains(&columns.len()) && radio.children.iter().any(|c| c.y > radio.children[0].y));
    // The anchor is the router, as it is when growing to the right.
    assert_eq!((l.anchor_x, l.anchor_y), (router.x, router.y + 26));
    // The backup provider stands beside the main one, in its row.
    let backup = &router.feeds[0];
    assert_eq!((backup.y, backup.x > l.root.x), (l.root.y, true));
}

#[test]
fn drawn_downwards_the_lines_run_down() {
    let mut s = home();
    s.links[3].up = true;
    for i in 60..72 {
        s.fdb.push(learned(i, "phy1-ap0"));
    }
    let across = render(&s, &show("signal"));
    let down = render(&s, &show("signal,down"));
    assert_ne!(across.svg, down.svg);
    assert!(down.width > across.width / 2 && down.height < across.height * 2);
    // Text about the link stands beside the line, and every number is a coordinate.
    assert!(down.svg.contains("style=\"text-anchor:start\"") && !across.svg.contains("text-anchor:start"));
    assert!(!down.svg.contains("NaN") && !down.svg.contains("d=\"\""));
    assert_eq!(down.svg.matches("tp-line tp-spare").count(), 1);
    assert_eq!(down.svg.matches("data-fold").count(), across.svg.matches("data-fold").count());
    // The page asks for it by name.
    assert!(rpc::options("{\"show\":\"down\"}").down && !rpc::options("{}").down);
}

#[test]
fn a_folded_node_in_the_last_row_keeps_its_button_inside_the_picture() {
    let s = home();
    let t = build(&s, &rpc::options("{\"fold\":\"router,radio-phy1-ap0\"}"));
    let l = layout::place_as(&t.root, true);
    let nodes = all(&l.root);
    let folded: Vec<_> = nodes.iter().filter(|p| p.node.folded).collect();
    assert!(!folded.is_empty());
    for p in folded {
        assert!(p.y + layout::tall(p.node) + 32 <= l.height, "{}", p.node.id);
    }
}
