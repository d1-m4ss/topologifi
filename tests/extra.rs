//! Traffic, infrastructure view, renaming and the optional sources.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use topologifi::model::*;
use topologifi::netlink::attribute;
use topologifi::traffic::{self, Sample, Traffic};
use topologifi::tree::{build, peer_id, peer_mac, switch_mac, Icon, Node, Options};
use topologifi::{alias, classify, collect, dns, json, pictures, render, rpc, sources, uci};

const fn mac(last: u8) -> Mac {
    [0x02, 0, 0, 0, 0, last]
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn show(words: &str) -> Options {
    rpc::options(&format!("{{\"show\":\"{words}\"}}"))
}

fn get<'a>(root: &'a Node, id: &str) -> &'a Node {
    root.find(id).unwrap_or_else(|| panic!("no node {id}"))
}

/// A NAS on lan1 and a phone on Wi-Fi, WAN on lan5.
fn home() -> Snapshot {
    let link = |name: &str, own: u8, master: Option<&str>, up: bool, speed: Option<u32>| Link {
        name: name.into(),
        mac: Some([0x02, 0xff, 0, 0, 0, own]),
        master: master.map(String::from),
        up,
        speed_mbps: speed,
        physical: name.starts_with("lan"),
        peer_mbps: None,
    };
    let neighbour = |m: u8, a: &str| Neighbour { mac: mac(m), address: ip(a), device: "br-lan".into(), fresh: true };
    let host = |m: u8, name: &str| StaticHost { name: name.into(), macs: vec![mac(m)], address: None };
    let interface = |name: &str, device: &str, proto: &str| Interface {
        name: name.into(),
        device: device.into(),
        proto: proto.into(),
        gateway: false,
        metric: 0,
    };
    Snapshot {
        links: vec![
            link("br-lan", 0, None, true, None),
            link("lan1", 1, Some("br-lan"), true, Some(2500)),
            link("lan2", 2, Some("br-lan"), false, None),
            link("lan5", 5, None, true, Some(1000)),
            link("phy1-ap0", 7, Some("br-lan"), true, None),
        ],
        fdb: vec![
            FdbEntry { mac: mac(1), port: "lan1".into(), bridge: "br-lan".into() },
            FdbEntry { mac: mac(2), port: "phy1-ap0".into(), bridge: "br-lan".into() },
        ],
        neighbours: vec![neighbour(1, "192.168.1.10"), neighbour(2, "192.168.1.20")],
        routes: vec![DefaultRoute { device: "lan5".into(), gateway: None, metric: 0 }],
        radios: vec![Radio {
            ifname: "phy1-ap0".into(),
            ssid: "net5".into(),
            frequency_mhz: 5500,
            stations: vec![Station { mac: mac(2), signal_dbm: Some(-50), tx_rate: None, via: None }],
        }],
        hosts: vec![host(1, "nas"), host(2, "iphone")],
        interfaces: vec![interface("lan", "br-lan", "static"), interface("wan", "lan5", "dhcp")],
        ..Snapshot::default()
    }
}

fn line(source: &str, target: &str, sport: u16, sent: u64, replier: &str, back: u64) -> String {
    format!(
        "ipv4     2 tcp      6 100 ESTABLISHED src={source} dst={target} sport={sport} dport=443 packets=1 bytes={sent} \
         src={replier} dst=203.0.113.9 sport=443 dport={sport} packets=1 bytes={back} [ASSURED] mark=0 use=2\n"
    )
}

#[test]
fn only_connections_with_the_internet_count() {
    let home: HashSet<IpAddr> = [ip("192.168.1.10"), ip("192.168.1.20")].into();
    let table = [
        line("192.168.1.10", "198.51.100.7", 1000, 10, "198.51.100.7", 500),
        // To the router itself and between two devices of the LAN: not internet.
        line("192.168.1.10", "192.168.1.1", 1001, 1, "192.168.1.1", 2),
        line("192.168.1.10", "192.168.1.20", 1002, 1, "192.168.1.20", 2),
        // A forwarded port: opened from outside, answered by the NAS.
        line("198.51.100.8", "203.0.113.9", 1003, 300, "192.168.1.10", 40),
        "garbage line\n".to_string(),
    ]
    .concat();
    let flows = traffic::parse_conntrack(&table, &home);
    assert_eq!(flows.len(), 2);
    assert_eq!((flows[0].down, flows[0].up), (500, 10));
    assert_eq!((flows[1].down, flows[1].up), (300, 40));
    assert_ne!(flows[0].key, flows[1].key);
}

#[test]
fn rates_come_from_two_samples() {
    let home: HashSet<IpAddr> = [ip("192.168.1.10")].into();
    let flows = |down: u64| {
        let table = line("192.168.1.10", "198.51.100.7", 1000, 0, "198.51.100.7", down);
        traffic::parse_conntrack(&table, &home)
    };
    let sample = |at_ms, wan, list: &[traffic::Flow]| Sample {
        at_ms,
        wan: (wan, 0),
        flows: list.iter().map(|f| (f.key, (f.down, f.up))).collect(),
        ..Sample::default()
    };
    let first = sample(10_000, 1_000_000, &flows(1_000));
    let restored = traffic::decode(&traffic::encode(&first)).unwrap();
    assert_eq!((restored.at_ms, restored.wan, restored.flows.len()), (10_000, (1_000_000, 0), 1));

    let list = flows(626_000);
    let rates = traffic::rates(&restored, &sample(15_000, 2_000_000, &list), &list);
    assert_eq!(rates.wan, Some((1_600_000, 0)));
    assert_eq!(rates.devices[&ip("192.168.1.10")], (1_000_000, 0));
    // A connection the earlier reading skipped does not add its whole life.
    let device = ip("192.168.1.10");
    let skipped = sample(10_000, 1_000_000, &[]);
    let old = flows(4_000_000_000);
    let rates = traffic::rates(&skipped, &sample(15_000, 1_625_000, &old), &old);
    assert_eq!(rates.devices[&device], (1_000_000, 0));
    // ...and one remembered from before gives the exact difference.
    let mut gap = sample(15_000, 2_000_000, &[]);
    traffic::remember(&restored, &mut gap);
    let gap = traffic::decode(&traffic::encode(&gap)).unwrap();
    assert_eq!((gap.flows.len(), gap.missed.len()), (1, 1));
    let rates = traffic::rates(&gap, &sample(20_000, 3_000_000, &list), &list);
    assert_eq!(rates.devices[&device], (1_000_000, 0));
    let mut forgotten = gap;
    for at in 4..8 {
        let mut next = sample(at * 5_000, 3_000_000, &[]);
        traffic::remember(&forgotten, &mut next);
        forgotten = next;
    }
    assert!(forgotten.flows.is_empty());
    // Too old a sample says nothing.
    assert_eq!(traffic::rates(&restored, &sample(90_000, 2_000_000, &list), &list).wan, None);
    assert_eq!(traffic::rate_name(999), "0");
    assert_eq!(traffic::rate_name(2_500_000), "2.5 Mbit/s");
}

#[test]
fn traffic_is_drawn_on_lines_and_summed_up() {
    let mut s = home();
    s.traffic = Some(Traffic {
        wan: Some((5_000_000, 100_000)),
        devices: HashMap::from([(ip("192.168.1.20"), (4_000_000, 50_000))]),
    });
    let t = build(&s, &show("traffic"));
    assert_eq!(get(&t.root, "router").link, "WAN · lan5 · DHCP\n↓ 5.0 Mbit/s ↑ 100 kbit/s");
    assert!(get(&t.root, "c-020000000002").sub.iter().any(|l| l == "↓ 4.0 Mbit/s ↑ 50 kbit/s"));
    assert!(get(&t.root, "radio-phy1-ap0").sub.iter().any(|l| l.starts_with("↓ 4.0")));
    assert!(!get(&t.root, "port-lan1").sub.iter().any(|l| l.starts_with('↓')));
    // Router, radio and phone lines move; the idle NAS does not.
    assert_eq!(render(&s, &show("traffic")).svg.matches("class=\"tp-flow\"").count(), 3);
    assert!(!render(&s, &Options::default()).svg.contains("tp-flow\""));
    s.traffic = Some(Traffic::default());
    assert!(get(&build(&s, &show("traffic")).root, "router").link.ends_with("measuring…"));
}

#[test]
fn infrastructure_view_counts_devices_instead_of_drawing_them() {
    let mut s = home();
    s.events = vec![LinkEvent { time: "Dec  7 10:00:00".into(), device: "lan1".into(), state: "Down".into() }];
    let t = build(&s, &show("infra,offline"));
    assert!(t.root.find("c-020000000001").is_none() && t.root.find("offline").is_none());
    assert_eq!(get(&t.root, "port-lan1").sub, ["2.5 GbE", "1 device"]);
    assert_eq!(get(&t.root, "port-lan2").sub, ["no link"]);
    assert_eq!(get(&t.root, "radio-phy1-ap0").sub, ["1 device"]);
    assert_eq!(t.sockets.iter().map(|s| (s.name.as_str(), s.wan)).collect::<Vec<_>>(), [("lan1", false), ("lan2", false), ("lan5", true)]);
    let r = render(&s, &show("infra"));
    assert!(r.panel.contains("lan5 (WAN)") && r.panel.contains("#22c55e"));
    assert_eq!(r.events, ["Dec  7 10:00:00  lan1  Down"]);
    let answer: serde_json::Value = serde_json::from_str(&rpc::answer(&r)).unwrap();
    assert_eq!(answer["events"][0], "Dec  7 10:00:00  lan1  Down");
    assert!(render(&s, &Options::default()).panel.is_empty());
}

#[test]
fn owner_names_and_pictures_win() {
    let mut s = home();
    s.aliases = vec![Alias { mac: mac(1), name: "Basement".into(), icon: "printer".into(), parent: None }];
    let t = build(&s, &Options::default());
    let node = get(&t.root, "c-020000000001");
    assert_eq!((node.label.as_str(), node.icon), ("Basement", Icon::Printer));

    // A name alone keeps the picture, unless it says what the device is.
    for (name, icon) in [("Basement", Icon::Server), ("Kitchen TV", Icon::Screen)] {
        s.aliases = vec![Alias { mac: mac(1), name: name.into(), icon: String::new(), parent: None }];
        let t = build(&s, &Options::default());
        assert_eq!(get(&t.root, "c-020000000001").icon, icon, "{name}");
    }

    let list = alias::change(Vec::new(), mac(1), " it's\u{1} mine ", "nonsense", None);
    assert_eq!(list, [Alias { mac: mac(1), name: "it's mine".into(), icon: String::new(), parent: None }]);
    assert_eq!(alias::parse(&alias::format(&list)), list);
    // Clearing both keeps the device recognised; an unnamed one gets no entry.
    assert_eq!(alias::change(list, mac(1), "", "", None), [Alias { mac: mac(1), name: String::new(), icon: String::new(), parent: None }]);
    assert!(alias::change(Vec::new(), mac(1), "", "", None).is_empty());
    assert!(alias::save("zz:zz", "x", "", None).is_err());
    assert!(alias::confirm("").is_err() && alias::confirm(",").is_err() && alias::confirm("zz").is_err());

    let many: Vec<Alias> =
        (0..512u16).map(|i| Alias { mac: [2, 0, 0, 0, (i >> 8) as u8, i as u8], name: "x".into(), icon: String::new(), parent: None }).collect();
    assert!(alias::full(&many, [0x04; 6], "new", "", None));
    assert!(!alias::full(&many, mac(7), "renamed", "", None) && !alias::full(&many, [0x04; 6], "", "", None));
}

#[test]
fn unnamed_devices_show_their_vendor() {
    let mut s = home();
    let unnamed: Mac = [0x24, 0x6f, 0x28, 0, 0, 9];
    s.fdb.push(FdbEntry { mac: unnamed, port: "phy1-ap0".into(), bridge: "br-lan".into() });
    s.vendors = sources::parse_oui(
        "# comment\n246F28\tEspressif Inc.\n001122\tOther\n",
        &HashSet::from([[0x24, 0x6f, 0x28]]),
    );
    assert_eq!(s.vendors.len(), 1);
    let t = build(&s, &Options::default());
    let node = get(&t.root, "c-246f28000009");
    assert_eq!((node.label.as_str(), node.icon), ("Espressif", Icon::Plug));
    assert!(node.tooltip.contains("Espressif Inc."));
}

#[test]
fn lldp_names_the_switch() {
    let mut s = home();
    s.lldp = sources::parse_lldp(
        "lldp.lan1.via=LLDP\nlldp.lan1.chassis.mac=02:00:00:00:00:63\nlldp.lan1.chassis.name=office-switch\n\
         lldp.lan1.chassis.descr=Managed switch\nlldp.lan1.chassis.mgmt-ip=192.168.1.2\n",
    );
    s.fdb.push(FdbEntry { mac: mac(99), port: "lan1".into(), bridge: "br-lan".into() });
    let t = build(&s, &Options::default());
    let switch = get(&t.root, "sw-lan1");
    assert_eq!((switch.label.as_str(), switch.sub[0].as_str()), ("office-switch", "192.168.1.2"));
    assert_eq!(switch.children.len(), 1, "the switch itself is not its own client");
}

#[test]
fn wireguard_keeps_no_keys() {
    let network = uci::parse("config wireguard_wg0\n\toption public_key 'PUBA'\n\toption description 'office'\n");
    let names = network.iter().map(|s| (s.get("public_key").unwrap().to_string(), "office".to_string())).collect();
    let dump = "wg0\tPRIVATEKEY\tPUBLIC\t51820\toff\n\
                wg0\tPUBA\tPRESHARED\t198.51.100.1:51820\t10.8.0.2/32\t1000\t5\t6\toff\n\
                wg0\tPUBB\t(none)\t(none)\t0.0.0.0/0,::/0\t0\t0\t0\t25\n";
    let tunnels = sources::parse_wireguard(dump, &names, 1100);
    assert_eq!(tunnels[0].peers.len(), 2);
    assert_eq!((tunnels[0].peers[0].name.as_str(), tunnels[0].peers[0].online), ("office", true));
    assert_eq!((tunnels[0].peers[1].address.as_str(), tunnels[0].peers[1].online), ("default route", false));
    let text = format!("{tunnels:?}");
    assert!(!text.contains("PRIVATE") && !text.contains("PRESHARED"));
}

#[test]
fn tailscale_and_docker_answers() {
    let status = json::parse(
        r#"{"Self":{},"Peer":{"k1":{"HostName":"localhost","DNSName":"phone.tail.ts.net.","OS":"iOS","Online":true,"TailscaleIPs":["100.64.0.2"]},
            "k2":{"HostName":"Box 😀","DNSName":"","OS":"linux","Online":false,"TailscaleIPs":[]}}}"#,
    )
    .unwrap();
    let tunnel = sources::parse_tailscale(&status).unwrap();
    assert_eq!(tunnel.peers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Box 😀", "phone"]);
    let containers = json::parse(
        r#"[{"Names":["/web"],"State":"running","NetworkSettings":{"Networks":{"bridge":{"IPAddress":"172.17.0.2"}}}}]"#,
    )
    .unwrap();
    let docker = sources::parse_docker(&containers).unwrap();
    assert_eq!((docker.peers[0].name.as_str(), docker.peers[0].address.as_str()), ("web", "172.17.0.2"));

    let mut s = home();
    s.tunnels = vec![tunnel, docker];
    let t = build(&s, &show("vpn"));
    assert_eq!(get(&t.root, "net-tailscale0").sub, ["1 of 2 online"]);
    assert_eq!(get(&t.root, "net-tailscale0").children.len(), 1, "offline peers only with Offline");
    assert_eq!(get(&t.root, &peer_id("tailscale0", "phone", 0)).icon, Icon::Iphone);
    assert_eq!(build(&s, &show("vpn,offline")).root.find("net-tailscale0").unwrap().children.len(), 2);
    assert!(build(&s, &Options::default()).root.find("net-docker").is_none());
    assert!(get(&build(&s, &show("vpn,infra")).root, "net-docker").children.is_empty());
}

#[test]
fn json_survives_nonsense() {
    for broken in ["", "{", "[1,", "{\"a\"}", "\"x", "tru", "{\"a\":}", "\"\\u12"] {
        assert_eq!(json::parse(broken), None, "{broken}");
    }
    assert_eq!(json::parse(&"[".repeat(100_000)), None);
}

#[test]
fn link_events_from_the_log() {
    let log = "Mon Dec  7 13:54:56 2026 kern.info kernel: [757.3] mtk_soc_eth 15100000.ethernet eth1: Link is Up - 2.5Gbps/Full - flow control rx/tx\n\
               Mon Dec  7 13:55:00 2026 user.notice test: lan9: Link is Down\n\
               Mon Dec  7 13:56:00 2026 kern.info kernel: [758.0] mt7530-mdio mdio-bus:1f lan1: Link is Down\n";
    let events = sources::parse_events(log);
    assert_eq!(events.len(), 2, "only the kernel is believed");
    assert_eq!((events[0].time.as_str(), events[0].device.as_str(), events[0].state.as_str()), ("Dec  7 13:54:56", "eth1", "Up 2.5Gbps/Full"));
}

#[test]
fn dns_text_answer_and_provider_name() {
    let query = dns::query(7, "a.example", dns::IN);
    let mut answer = query.clone();
    answer[6..8].copy_from_slice(&1u16.to_be_bytes());
    answer.extend([0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, 6, 5]);
    answer.extend(b"hello");
    assert_eq!(dns::answer(&answer, 7).as_deref(), Some("hello"));
    assert_eq!(dns::answer(&answer, 8), None);
    for end in 0..answer.len() {
        dns::answer(&answer[..end], 7);
    }
    assert_eq!(
        sources::provider_name("64500 | US | arin | 2010-07-14 | EXAMPLE-AS - Example Networks, US").as_deref(),
        Some("Example Networks")
    );
    let mut s = home();
    s.provider = Some("Example Networks".into());
    assert_eq!(build(&s, &show("provider")).root.label, "Example Networks");
    assert_eq!(build(&s, &Options::default()).root.label, "Internet");
}

#[test]
fn a_hung_program_does_not_hang_the_page() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    assert_eq!(sources::run("sleep", &["20"], Duration::from_millis(200)), "");
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(sources::run("echo", &["ok"], Duration::from_secs(5)), "ok\n");
}

#[test]
fn long_names_wrap_and_tall_nodes_do_not_overlap() {
    use topologifi::layout::{place, Placed};
    use topologifi::svg::{name_lines, text_rows};
    assert_eq!(name_lines("LivingRoom"), ["LivingRoom"]);
    assert_eq!(name_lines("CAMERA-UNIT-AB12-CD34-EF56"), ["CAMERA-UNIT-AB12-", "CD34-EF56"]);
    assert_eq!(name_lines(&"a".repeat(50)).map_len(), [18, 18]);

    // A port with enough devices to be packed into rows, all with long labels.
    let mut s = home();
    for i in 10..40 {
        s.fdb.push(FdbEntry { mac: mac(i), port: "lan1".into(), bridge: "br-lan".into() });
        s.neighbours.push(Neighbour { mac: mac(i), address: ip(&format!("192.168.1.{i}")), device: "br-lan".into(), fresh: true });
        s.hosts.push(StaticHost { name: format!("a-rather-long-host-name-{i}"), macs: vec![mac(i)], address: None });
    }
    let t = build(&s, &show("signal,ssid,channel,wifi,wired"));
    let layout = place(&t.root);
    fn all<'a>(p: &'a Placed<'a>, out: &mut Vec<&'a Placed<'a>>) {
        out.push(p);
        p.children.iter().for_each(|c| all(c, out));
    }
    let mut nodes = Vec::new();
    all(&layout.root, &mut nodes);
    for a in &nodes {
        // Picture (52), then a line per 16.
        let end = a.y + 52 + 20 + 16 * (text_rows(a.node) - 1);
        assert!(end <= layout.height, "{} leaves the picture", a.node.id);
        for b in nodes.iter().filter(|b| b.x == a.x && b.y > a.y) {
            assert!(end <= b.y, "{} runs into {}", a.node.id, b.node.id);
        }
    }
}

trait Lengths {
    fn map_len(&self) -> Vec<usize>;
}

impl Lengths for Vec<String> {
    fn map_len(&self) -> Vec<usize> {
        self.iter().map(|s| s.chars().count()).collect()
    }
}

#[test]
fn a_click_right_after_a_refresh_keeps_the_traffic() {
    let state = std::env::temp_dir().join(format!("tp-traffic-{}", std::process::id()));
    let state = state.to_str().unwrap();
    let at = |at_ms: u64| {
        let now = Sample { at_ms, wan: (at_ms * 100, 0), ..Sample::default() };
        sources::measure(state, now, &[]).wan
    };
    assert_eq!(at(10_000), None);
    assert_eq!(at(15_000), Some((800_000, 0)));
    // 0.1 s later, and again: compared with the sample before the last one.
    assert_eq!(at(15_100), Some((800_000, 0)));
    assert_eq!(at(15_200), Some((800_000, 0)));
    assert_eq!(at(20_000), Some((800_000, 0)));
    let _ = std::fs::remove_file(state);
    let _ = std::fs::remove_file(format!("{state}.old"));
}

#[test]
fn makers_are_looked_up_for_absent_devices_too() {
    // A globally administered address, known only from an unnamed DHCP lease.
    let away = [0x24, 0x6f, 0x28, 0, 0, 1];
    let mut s = home();
    s.leases = vec![Lease { mac: away, address: ip("192.168.1.30"), name: "*".into() }];
    assert!(topologifi::collect::unnamed(&s).contains(&away));
    s.aliases = vec![Alias { mac: away, name: "Shed".into(), icon: String::new(), parent: None }];
    assert!(!topologifi::collect::unnamed(&s).contains(&away));
}

#[test]
fn every_filter_on_the_page_changes_the_picture() {
    let mut s = home();
    s.radios[0].stations[0].tx_rate = Some(12_000);
    s.hosts.push(StaticHost { name: "gone".into(), macs: vec![mac(9)], address: None });
    s.provider = Some("Example Networks".into());
    s.traffic = Some(Traffic { wan: Some((5_000_000, 0)), devices: HashMap::new() });
    s.tunnels = vec![Tunnel {
        name: "wg0".into(),
        kind: "WireGuard".into(),
        peers: vec![Peer { name: "laptop".into(), address: "10.9.0.2".into(), system: String::new(), online: true }],
    }];
    // What the sidebar offers in each view.
    let views = [
        ("", &["traffic", "offline", "idle", "ssid", "signal", "channel", "wifi", "wired", "vpn", "provider"][..]),
        ("infra", &["traffic", "ssid", "channel", "vpn", "provider"][..]),
    ];
    for (view, filters) in views {
        let plain = render(&s, &show(view)).svg;
        for filter in filters {
            assert_ne!(render(&s, &show(&format!("{view},{filter}"))).svg, plain, "{filter} in view {view:?}");
        }
    }
}

#[test]
fn a_slow_first_dns_answer_is_still_taken() {
    use std::net::UdpSocket;
    let server = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    // A resolver that has to ask around before it knows.
    let slow = std::thread::spawn(move || {
        let mut buffer = [0u8; 512];
        let (length, from) = server.recv_from(&mut buffer).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2200));
        let mut answer = buffer[..length].to_vec();
        answer[6..8].copy_from_slice(&1u16.to_be_bytes());
        answer.extend([0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, 3, 2]);
        answer.extend(b"ok");
        let _ = server.send_to(&answer, from);
    });
    assert_eq!(dns::txt(address, "a.example", dns::IN).as_deref(), Some("ok"));
    slow.join().unwrap();
}

#[test]
fn levels_are_columns_from_left_to_right() {
    use topologifi::layout::{place, Placed};
    let t = build(&home(), &Options::default());
    let layout = place(&t.root);
    let internet = &layout.root;
    let router = &internet.children[0];
    assert!(router.x > internet.x && router.y == internet.y);
    assert_eq!((layout.anchor_x, layout.anchor_y), (router.x, router.y + 26));
    let ys: Vec<u32> = router.children.iter().map(|c| c.y).collect();
    // Siblings share a column, one below the other, around their parent.
    assert!(router.children.iter().all(|c| c.x == router.children[0].x && c.x > router.x));
    assert!(ys.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(router.y, (ys[0] + ys[ys.len() - 1]) / 2);
    fn lowest(p: &Placed) -> u32 {
        p.children.iter().map(lowest).max().unwrap_or(0).max(p.y)
    }
    assert!(lowest(internet) < layout.height);
}

#[test]
fn many_leaves_fill_columns_downwards() {
    use topologifi::layout::{place, ROWS};
    let mut s = home();
    for i in 10..30 {
        s.fdb.push(FdbEntry { mac: mac(i), port: "phy1-ap0".into(), bridge: "br-lan".into() });
    }
    let t = build(&s, &Options::default());
    let layout = place(&t.root);
    let radio = layout.root.children[0].children.iter().find(|c| c.node.id == "radio-phy1-ap0").unwrap();
    let columns: HashSet<u32> = radio.children.iter().map(|c| c.x).collect();
    assert_eq!(columns.len(), 3);
    let first = radio.children.iter().filter(|c| c.x == radio.children[0].x).count();
    assert!(first <= ROWS && radio.children[1].x == radio.children[0].x);
}

#[test]
fn traffic_moves_by_itself() {
    let mut s = home();
    s.traffic = Some(Traffic { wan: Some((5_000_000, 0)), devices: HashMap::new() });
    let svg = render(&s, &show("traffic")).svg;
    // Not a CSS animation: the theme stops those for "reduce motion".
    assert!(svg.contains("<animate attributeName=\"stroke-dashoffset\""));
}

#[test]
fn a_screen_that_wants_less_motion_gets_the_dots_without_the_movement() {
    let mut s = home();
    s.traffic = Some(Traffic { wan: Some((5_000_000, 0)), devices: HashMap::new() });
    let moving = render(&s, &show("traffic")).svg;
    let still = render(&s, &show("traffic,still")).svg;
    assert!(moving.contains("<animate"));
    // The dots stay, so that the way of the traffic is still to be seen.
    assert!(still.contains("class=\"tp-flow\"") && !still.contains("<animate"));
    assert!(rpc::options("{\"show\":\"traffic,still\"}").still);
}

fn temporary(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("topologifi-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path.to_string_lossy().into_owned()
}

#[test]
fn the_provider_name_is_kept_and_never_waited_for() {
    let (name, stamp) = (temporary("name"), temporary("stamp"));
    // Nothing known yet: answer at once and ask in the background, once.
    assert_eq!(sources::stored_provider(&name, &stamp, 100), (None, true));
    assert_eq!(sources::stored_provider(&name, &stamp, 101), (None, false));
    sources::keep_provider(&name, &stamp, 103, Some("Example Networks".into()));
    let known = Some("Example Networks".to_string());
    assert_eq!(sources::stored_provider(&name, &stamp, 5_000), (known.clone(), false));
    // After a reboot the stamp is gone, the name is not.
    std::fs::remove_file(&stamp).unwrap();
    assert_eq!(sources::stored_provider(&name, &stamp, 5), (known.clone(), true));
    // A failed question keeps the old answer.
    sources::keep_provider(&name, &stamp, 8, None);
    assert_eq!(sources::stored_provider(&name, &stamp, 9), (known, false));
}

#[test]
fn the_vendor_list_is_read_only_for_new_prefixes() {
    let (database, cache) = (temporary("oui"), temporary("vendors"));
    std::fs::write(&database, "AABBCC\tMaker\n").unwrap();
    let (known, unknown) = ([0xaa, 0xbb, 0xcc, 0, 0, 1], [0xaa, 0, 0, 0, 0, 2]);
    let found = sources::vendors_from(&database, &cache, &[known, unknown]);
    assert_eq!(found.values().collect::<Vec<_>>(), ["Maker"]);
    // Same size and time, other content: an answer from the cache, not the file.
    let modified = std::fs::metadata(&database).unwrap().modified().unwrap();
    std::fs::write(&database, "AABBCC\tOther\n").unwrap();
    std::fs::File::options().write(true).open(&database).unwrap().set_modified(modified).unwrap();
    assert_eq!(sources::vendors_from(&database, &cache, &[known, unknown]), found);
    // A new database is read again.
    std::fs::write(&database, "AABBCC\tAnother one\n").unwrap();
    assert_eq!(sources::vendors_from(&database, &cache, &[known]).values().collect::<Vec<_>>(), ["Another one"]);
}

#[test]
fn moving_lines_reach_every_column_of_a_grid() {
    use topologifi::layout::place;
    let mut s = home();
    let mut devices = HashMap::new();
    for i in 30..50 {
        s.fdb.push(FdbEntry { mac: mac(i), port: "phy1-ap0".into(), bridge: "br-lan".into() });
        s.neighbours.push(Neighbour { mac: mac(i), address: ip(&format!("192.168.1.{i}")), device: "br-lan".into(), fresh: true });
        devices.insert(ip(&format!("192.168.1.{i}")), (5_000, 0));
    }
    s.traffic = Some(Traffic { wan: Some((100_000, 0)), devices });
    let tree = build(&s, &show("traffic"));
    let placed = place(&tree.root);
    let radio = placed.root.children[0].children.iter().find(|c| c.node.id == "radio-phy1-ap0").unwrap();
    let svg = render(&s, &show("traffic")).svg;
    let far = radio.children.iter().filter(|c| c.node.rate.is_some()).max_by_key(|c| c.x).unwrap();
    assert!(far.x > radio.children[0].x);
    // The moving line runs up the rail, along the bus, down the spine and into the picture.
    let (spine, middle) = (far.x - topologifi::layout::COLUMN / 2 - 2, far.y + 26);
    let tick = format!("Q{spine} {middle} {} {middle}H{}", spine + 14, far.x - 26 - 6);
    assert!(
        path_data(&svg, "tp-flow").iter().any(|d| d.ends_with(&tick)),
        "the moving line does not end in the tick of the picture"
    );
    assert!(svg.contains(&format!("Q{spine} {} {spine} {}V", radio.children[0].y - 7, radio.children[0].y - 7 + 14)));
}

#[test]
fn made_up_addresses_do_not_grow_the_vendor_cache_for_ever() {
    let (database, cache) = (temporary("oui-many"), temporary("vendors-many"));
    std::fs::write(&database, "AABBCC\tMaker\n").unwrap();
    for batch in 0..4u8 {
        let macs: Vec<Mac> = (0..200u8).map(|i| [0x10, batch, i, 0, 0, 1]).collect();
        sources::vendors_from(&database, &cache, &macs);
    }
    assert!(std::fs::read_to_string(&cache).unwrap().lines().count() <= 800);
    assert_eq!(sources::vendors_from(&database, &cache, &[[0xaa, 0xbb, 0xcc, 0, 0, 1]]).len(), 1);
}

#[test]
fn a_vpn_that_carries_everything_shows_the_traffic() {
    let mut s = home();
    s.links.push(Link { name: "wg0".into(), mac: None, master: None, up: true, speed_mbps: None, physical: false, peer_mbps: None });
    s.interfaces.push(Interface { name: "vpn".into(), device: "wg0".into(), proto: "wireguard".into(), gateway: false, metric: 0 });
    s.routes = vec![DefaultRoute { device: "wg0".into(), gateway: None, metric: 0 }];
    s.traffic = Some(Traffic { wan: Some((5_000_000, 100_000)), devices: HashMap::new() });
    s.tunnels = vec![Tunnel {
        name: "wg0".into(),
        kind: "WireGuard".into(),
        peers: vec![Peer { name: "server".into(), address: "default route".into(), system: String::new(), online: true }],
    }];
    let rate = "↓ 5.0 Mbit/s ↑ 100 kbit/s";
    let t = build(&s, &show("traffic,vpn"));
    assert!(get(&t.root, "net-wg0").sub.iter().any(|l| l == rate));
    assert!(get(&t.root, &peer_id("wg0", "server", 0)).sub.iter().any(|l| l == rate));
    // The router, the VPN and its peer move.
    assert!(render(&s, &show("traffic,vpn")).svg.matches("class=\"tp-flow\"").count() >= 3);
    // A VPN that is not the way out carries nothing of it.
    s.routes = vec![DefaultRoute { device: "lan5".into(), gateway: None, metric: 0 }];
    let t = build(&s, &show("traffic,vpn"));
    assert!(!get(&t.root, "net-wg0").sub.iter().any(|l| l.starts_with('↓')));
}

#[test]
fn an_ipad_in_a_vpn_is_a_tablet_not_a_phone() {
    let mut s = home();
    let peer = |name: &str, system: &str| Peer { name: name.into(), address: "100.64.0.9".into(), system: system.into(), online: true };
    s.tunnels = vec![Tunnel {
        name: "tailscale0".into(),
        kind: "Tailscale".into(),
        peers: vec![peer("ipad-pro-11-4th-gen-wifi", "iOS"), peer("iphone182", "iOS"), peer("galaxy-tab-s9", "android"), peer("honor-magic8-pro", "android")],
    }];
    let t = build(&s, &show("vpn"));
    let names = ["ipad-pro-11-4th-gen-wifi", "iphone182", "galaxy-tab-s9", "honor-magic8-pro"];
    let kinds: Vec<Icon> = names.iter().map(|n| get(&t.root, &peer_id("tailscale0", n, 0)).icon).collect();
    assert_eq!(kinds, [Icon::Tablet, Icon::Iphone, Icon::Tablet, Icon::Phone]);
}

/// Every picture of a grid is joined to the line, also when nothing moves on it:
/// rail -> bus above the first row -> a spine per column -> a tick into each picture.
#[test]
fn every_picture_of_a_grid_is_connected_going_right() {
    use topologifi::layout::{place, COLUMN};
    let number_after = |svg: &str, marker: &str| -> u32 {
        let i = svg.find(marker).unwrap_or_else(|| panic!("no {marker} in the lines"));
        svg[i + marker.len()..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
    };
    let mut s = home();
    for i in 30..60 {
        s.fdb.push(FdbEntry { mac: mac(i), port: "phy1-ap0".into(), bridge: "br-lan".into() });
    }
    for options in [Options::default(), show("offline"), show("signal")] {
        let tree = build(&s, &options);
        let placed = place(&tree.root);
        let radio = placed.root.children[0].children.iter().find(|c| c.node.id == "radio-phy1-ap0").unwrap();
        let svg = render(&s, &options).svg;
        let near = radio.children[0].x;
        let far: Vec<_> = radio.children.iter().filter(|c| c.x != near).collect();
        assert!(far.len() > 4, "the grid has several columns");
        let (rail, bus) = (near - COLUMN / 2, radio.children[0].y - 7);
        // The rail climbs to the bus, and the bus runs on to the last spine.
        assert!(svg.contains(&format!("M{rail} {}V", bus + 14)), "the rail does not reach the bus");
        let last = far.iter().map(|c| c.x).max().unwrap() - COLUMN / 2 - 2;
        let reach = number_after(&svg, &format!("Q{rail} {bus} {} {bus}H", rail + 14));
        assert!(reach >= last - 14, "the bus stops at {reach}, short of the last spine {last}");
        for c in &far {
            let (spine, middle) = (c.x - COLUMN / 2 - 2, c.y + 26);
            // The spine hangs from the bus and goes down to at least this picture's tick...
            let down = number_after(&svg, &format!("M{} {bus}Q{spine} {bus} {spine} {}V", spine - 14, bus + 14));
            assert!(down >= middle - 14, "{}: the spine ends at {down}, above its tick at {}", c.node.id, middle - 14);
            // ... which enters the picture from its left.
            let tick = format!("Q{spine} {middle} {} {middle}H{}", spine + 14, c.x - 26 - 6);
            assert!(svg.contains(&tick), "{} has no tick into it", c.node.id);
        }
    }
}

#[test]
fn a_vpn_peer_can_be_given_a_name_and_a_picture() {
    let mut s = home();
    let peer = |name: &str| Peer { name: name.into(), address: "100.64.0.9".into(), system: "linux".into(), online: true };
    s.tunnels = vec![Tunnel { name: "tailscale0".into(), kind: "Tailscale".into(), peers: vec![peer("blackbox"), peer("pass"), peer("pass")] }];
    let plain = build(&s, &show("vpn"));
    assert_eq!(get(&plain.root, &peer_id("tailscale0", "blackbox", 0)).icon, Icon::Server);
    // Two peers of one name stay two nodes.
    assert_ne!(peer_id("tailscale0", "pass", 0), peer_id("tailscale0", "pass", 1));
    assert_eq!(get(&plain.root, "net-tailscale0").children.len(), 3);

    s.aliases.push(Alias { mac: peer_mac("tailscale0", "blackbox", 0), name: "Black box".into(), icon: "bulb".into(), parent: None });
    let named = build(&s, &show("vpn"));
    let node = get(&named.root, &peer_id("tailscale0", "blackbox", 0));
    assert_eq!((node.icon, node.label.as_str()), (Icon::Bulb, "Black box"));
    assert_eq!(node.alias, Some(("Black box".into(), "bulb".into())));
    let svg = render(&s, &show("vpn")).svg;
    assert!(svg.contains(&format!("data-id=\"{}\" data-name=\"Black box\" data-kind=\"bulb\"", peer_id("tailscale0", "blackbox", 0))));
    // What the page sends is what is stored: twelve hex digits.
    let digits = peer_id("tailscale0", "blackbox", 0).strip_prefix("peer-").unwrap().to_string();
    assert_eq!(digits.len(), 12);
    assert_eq!(format_mac(&peer_mac("tailscale0", "blackbox", 0)).replace(':', ""), digits);
}

#[test]
fn an_unnamed_wireguard_peer_keeps_its_name_when_the_list_changes() {
    let names = HashMap::new();
    let peer = |key: &str| format!("wg0\t{key}\t(none)\t(none)\t10.8.0.2/32\t0\t0\t0\toff\n");
    let head = "wg0\tPRIVATEKEY\tPUBLIC\t51820\toff\n";
    let all = sources::parse_wireguard(&format!("{head}{}{}{}", peer("AAAAAAkey1="), peer("BBBBBBkey2="), peer("CCCCCCkey3=")), &names, 0);
    let without_first = sources::parse_wireguard(&format!("{head}{}{}", peer("BBBBBBkey2="), peer("CCCCCCkey3=")), &names, 0);
    let list = |t: &Vec<Tunnel>| t[0].peers.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(list(&all), ["peer AAAAAA", "peer BBBBBB", "peer CCCCCC"]);
    // Removing the first peer does not move the others' names (and so their saved pictures).
    assert_eq!(list(&without_first), ["peer BBBBBB", "peer CCCCCC"]);
}

#[test]
fn a_peer_tooltip_keeps_the_original_name_and_clearing_forgets_the_peer() {
    let mut s = home();
    let peer = |name: &str| Peer { name: name.into(), address: "100.64.0.9".into(), system: "linux".into(), online: true };
    s.tunnels = vec![Tunnel { name: "tailscale0".into(), kind: "Tailscale".into(), peers: vec![peer("blackbox")] }];
    let key = peer_mac("tailscale0", "blackbox", 0);
    s.aliases = alias::change(Vec::new(), key, "Black box", "", None);
    let tree = build(&s, &show("vpn"));
    let node = get(&tree.root, &peer_id("tailscale0", "blackbox", 0));
    assert_eq!(node.label, "Black box");
    assert!(node.tooltip.contains("blackbox"), "the Tailscale name stays in the tooltip: {}", node.tooltip);
    // Clearing both leaves nothing behind: a peer has no "recognised" state.
    assert!(alias::change(s.aliases.clone(), key, "", "", None).is_empty());
}

#[test]
fn link_text_fits_in_the_picture_going_down() {
    let mut s = home();
    let mut devices = HashMap::new();
    devices.insert(ip("192.168.1.10"), (5_000_000, 100_000));
    s.traffic = Some(Traffic { wan: Some((100_000, 0)), devices });
    for fold in ["", "router", "router,radio-phy1-ap0"] {
        let options = rpc::options(&format!("{{\"show\":\"down,traffic\",\"fold\":\"{fold}\"}}"));
        let svg = render(&s, &options).svg;
        let width: u32 = svg.split("width=\"").nth(1).and_then(|r| r.split('"').next()).and_then(|w| w.parse().ok()).unwrap();
        for text in svg.split("<text class=\"tp-link\"").skip(1) {
            let x: u32 = text.split(" x=\"").nth(1).and_then(|r| r.split('"').next()).and_then(|v| v.parse().ok()).unwrap();
            let words = text.split('>').nth(1).and_then(|t| t.split('<').next()).unwrap();
            let end = x + 7 * words.chars().count() as u32;
            assert!(end <= width, "fold={fold:?}: the text {words:?} ends at {end} in a picture {width} wide");
        }
    }
}

fn count(node: &Node, id: &str) -> usize {
    usize::from(node.id == id) + node.children.iter().map(|c| count(c, id)).sum::<usize>()
}

/// Two wired devices on lan1 (a NAS and an access point called "hall") and a phone on Wi-Fi.
fn with_access_point() -> Snapshot {
    let mut s = home();
    s.fdb.push(FdbEntry { mac: mac(3), port: "lan1".into(), bridge: "br-lan".into() });
    s.neighbours.push(Neighbour { mac: mac(3), address: ip("192.168.1.30"), device: "br-lan".into(), fresh: true });
    s.hosts.push(StaticHost { name: "hall".into(), macs: vec![mac(3)], address: None });
    s
}

fn put(m: u8, icon: &str, parent: Option<u8>) -> Alias {
    Alias { mac: mac(m), name: String::new(), icon: icon.into(), parent: parent.map(mac) }
}

fn node_id(m: u8) -> String {
    format!("c-{}", format_mac(&mac(m)).replace(':', ""))
}

#[test]
fn a_device_can_be_put_under_an_access_point() {
    let mut s = with_access_point();
    s.aliases = vec![put(3, "ap", None), put(2, "", Some(3)), put(1, "", Some(3))];
    let tree = build(&s, &Options::default());
    let ap = get(&tree.root, &node_id(3));
    assert_eq!(ap.icon, Icon::AccessPoint);
    let mut under: Vec<_> = ap.children.iter().map(|c| c.id.clone()).collect();
    under.sort();
    assert_eq!(under, [node_id(1), node_id(2)]);
    // Moved, not copied: nothing stays on the radio or the switch.
    for m in [1, 2, 3] {
        assert_eq!(count(&tree.root, &node_id(m)), 1, "{} stands once", node_id(m));
    }
    assert!(get(&tree.root, "radio-phy1-ap0").children.is_empty());
    // The switch counts what is left on it.
    let switch = get(&tree.root, "sw-lan1");
    assert_eq!((switch.children.len(), switch.sub.clone()), (1, vec!["1 device".to_string()]));
    // The page can offer the access point and knows where the phone hangs.
    let svg = render(&s, &Options::default()).svg;
    assert!(svg.contains(&format!("data-id=\"{}\" data-name=\"\" data-kind=\"ap\" data-ap=\"1\"", node_id(3))), "{svg}");
    assert!(svg.contains(&format!("data-parent=\"{}\"", &node_id(3)[2..])));
}

#[test]
fn a_binding_that_cannot_hold_leaves_the_device_where_it_is() {
    let at_radio = |s: &Snapshot| {
        let tree = build(s, &Options::default());
        get(&tree.root, "radio-phy1-ap0").children.iter().any(|c| c.id == node_id(2))
    };
    // The access point is not on the map.
    let mut s = with_access_point();
    s.aliases = vec![put(2, "", Some(99))];
    assert!(at_radio(&s));
    // A device cannot hang on itself.
    s.aliases = vec![put(2, "", Some(2))];
    assert!(at_radio(&s));
    // Two devices on each other: both stay on the map, once.
    s.aliases = vec![put(3, "", Some(2)), put(2, "", Some(3))];
    let tree = build(&s, &Options::default());
    for m in [2, 3] {
        assert_eq!(count(&tree.root, &node_id(m)), 1, "{} stands once", node_id(m));
    }
    // Without the Offline group a parent that is not drawn does not matter either.
    s.aliases = vec![put(2, "", Some(3)), put(3, "", Some(1))];
    let tree = build(&s, &Options::default());
    assert_eq!(count(&tree.root, &node_id(2)), 1);
}

#[test]
fn the_access_point_is_stored_and_survives_a_cleared_name() {
    let list = alias::change(Vec::new(), mac(2), "", "", Some(mac(3)));
    assert_eq!(list, [Alias { mac: mac(2), name: String::new(), icon: String::new(), parent: Some(mac(3)) }]);
    assert_eq!(alias::parse(&alias::format(&list)), list);
    assert!(alias::format(&list).contains("option parent '02:00:00:00:00:03'"), "{}", alias::format(&list));
    // Put back on its own: the entry stays as "recognised", without a parent.
    assert_eq!(alias::change(list, mac(2), "", "", None)[0].parent, None);
    // Not under itself.
    assert_eq!(alias::change(Vec::new(), mac(2), "x", "", Some(mac(2)))[0].parent, None);
}

type Point = (f64, f64);

/// The subpaths of an SVG path made of M, H, V, Q and C, as polylines (curves sampled).
fn polylines(d: &str) -> Vec<Vec<Point>> {
    let mut commands: Vec<(char, Vec<f64>)> = Vec::new();
    let mut current: Option<(char, String)> = None;
    let finish = |current: Option<(char, String)>, commands: &mut Vec<(char, Vec<f64>)>| {
        if let Some((letter, text)) = current {
            commands.push((letter, text.split_whitespace().map(|n| n.parse().unwrap()).collect()));
        }
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            finish(current.take(), &mut commands);
            current = Some((c, String::new()));
        } else if let Some((_, text)) = current.as_mut() {
            text.push(c);
        }
    }
    finish(current.take(), &mut commands);
    let mut paths: Vec<Vec<Point>> = Vec::new();
    let mut at = (0.0, 0.0);
    for (letter, n) in commands {
        match letter {
            'M' => {
                at = (n[0], n[1]);
                paths.push(vec![at]);
            }
            'H' => at.0 = n[0],
            'V' => at.1 = n[0],
            'Q' | 'C' => {
                let mut points = vec![at];
                points.extend(n.chunks(2).map(|p| (p[0], p[1])));
                let end = *points.last().unwrap();
                let sample = |t: f64| {
                    // De Casteljau on the control points.
                    let mut p = points.clone();
                    while p.len() > 1 {
                        p = p.windows(2).map(|w| (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t)).collect();
                    }
                    p[0]
                };
                let line = paths.last_mut().unwrap();
                line.extend((1..64).map(|i| sample(f64::from(i) / 64.0)));
                line.push(end);
                at = end;
                continue;
            }
            _ => panic!("unexpected {letter}"),
        }
        if letter != 'M' {
            paths.last_mut().unwrap().push(at);
        }
    }
    paths
}

fn distance(p: Point, line: &[Point]) -> f64 {
    line.windows(2)
        .map(|w| {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let length = dx * dx + dy * dy;
            let t = if length == 0.0 { 0.0 } else { (((p.0 - w[0].0) * dx + (p.1 - w[0].1) * dy) / length).clamp(0.0, 1.0) };
            ((p.0 - w[0].0 - t * dx).powi(2) + (p.1 - w[0].1 - t * dy).powi(2)).sqrt()
        })
        .fold(f64::MAX, f64::min)
}

fn path_data<'a>(svg: &'a str, class: &str) -> Vec<&'a str> {
    let marker = format!("<path class=\"{class}\" d=\"");
    svg.match_indices(&marker).map(|(i, _)| svg[i + marker.len()..].split('"').next().unwrap()).collect()
}

/// The lines of a horizontal grid form one connected tree from the parent to the left side of
/// every picture, and what moves runs along them in one piece.
#[test]
fn grid_lines_are_one_connected_tree_going_right() {
    use topologifi::layout::place;
    for (count, words) in [(9, ""), (17, "offline"), (30, "traffic"), (41, "traffic,signal")] {
        let mut s = home();
        let mut devices = HashMap::new();
        for i in 30..30 + count {
            s.fdb.push(FdbEntry { mac: mac(i), port: "phy1-ap0".into(), bridge: "br-lan".into() });
            s.neighbours.push(Neighbour { mac: mac(i), address: ip(&format!("192.168.1.{i}")), device: "br-lan".into(), fresh: true });
            if i % 3 == 0 {
                devices.insert(ip(&format!("192.168.1.{i}")), (5_000, 0));
            }
        }
        s.traffic = Some(Traffic { wan: Some((100_000, 0)), devices });
        let options = show(words);
        let placed = place(&build(&s, &options).root).root.children[0].children.iter().find(|c| c.node.id == "radio-phy1-ap0").unwrap().children.iter().map(|c| ((f64::from(c.x) - 32.0, f64::from(c.y) + 26.0), c.node.rate.is_some())).collect::<Vec<_>>();
        let svg = render(&s, &options).svg;
        let statics: Vec<Vec<Vec<Point>>> = path_data(&svg, "tp-line").into_iter().map(polylines).collect();
        // Within one path every subpath hangs on one reached before it.
        let mut tips: Vec<Point> = Vec::new();
        for lines in &statics {
            let mut reached = vec![0];
            while reached.len() < lines.len() {
                let next = (0..lines.len()).find(|j| {
                    !reached.contains(j) && reached.iter().any(|&i| touches(&lines[*j], &lines[i]))
                });
                let Some(next) = next else {
                    panic!("{count} devices, {words:?}: the subpath starting at {:?} hangs on nothing", lines.iter().enumerate().find(|(i, _)| !reached.contains(i)).map(|(_, l)| l[0]));
                };
                reached.push(next);
            }
            tips.extend(lines.iter().map(|l| *l.last().unwrap()));
        }
        // Every picture has the end of a line at its left side.
        for (tip, _) in &placed {
            assert!(tips.iter().any(|t| (t.0 - tip.0).abs() < 0.5 && (t.1 - tip.1).abs() < 0.5), "{count} devices, {words:?}: no line ends at {tip:?}");
        }
        // Every moving line is one piece on the static lines and ends at a busy picture.
        let flat: Vec<&Vec<Point>> = statics.iter().flatten().collect();
        let flows = path_data(&svg, "tp-flow");
        let busy_tips: Vec<Point> = placed.iter().filter(|(_, busy)| *busy).map(|(tip, _)| *tip).collect();
        assert_eq!(flows.iter().filter(|d| polylines(d).last().is_some_and(|l| busy_tips.iter().any(|t| distance(*t, l) < 0.5))).count(), busy_tips.len());
        for d in flows {
            let lines = polylines(d);
            assert_eq!(lines.len(), 1, "a moving line is one piece: {d}");
            for p in &lines[0] {
                assert!(flat.iter().any(|l| distance(*p, l) < 1.0), "{count} devices, {words:?}: the moving line leaves the lines at {p:?}: {d}");
            }
        }
    }
}

/// All the turns of a line together, left and right, in radians.
fn turning(points: &[Point]) -> f64 {
    let ways: Vec<Point> = points.windows(2).map(|w| (w[1].0 - w[0].0, w[1].1 - w[0].1)).filter(|w| w.0.hypot(w.1) > 0.01).collect();
    ways.windows(2).map(|w| (w[0].0 * w[1].1 - w[0].1 * w[1].0).atan2(w[0].0 * w[1].0 + w[0].1 * w[1].1).abs()).sum()
}

/// The lanes of the dots stay in the pipe all the way, whichever way the tree grows, and
/// never turn back on themselves.
#[test]
fn the_lanes_of_dots_follow_their_line() {
    for words in ["traffic", "traffic,down"] {
        let mut s = home();
        let mut devices = HashMap::from([(ip("192.168.1.20"), (4_000_000, 50_000))]);
        for i in 30..60 {
            s.fdb.push(FdbEntry { mac: mac(i), port: "phy1-ap0".into(), bridge: "br-lan".into() });
            s.neighbours.push(Neighbour { mac: mac(i), address: ip(&format!("192.168.1.{i}")), device: "br-lan".into(), fresh: true });
            devices.insert(ip(&format!("192.168.1.{i}")), (5_000, 9_000));
        }
        s.traffic = Some(Traffic { wan: Some((5_000_000, 100_000)), devices });
        let svg = render(&s, &show(words)).svg;
        let pipes: Vec<&str> = svg.split("<path class=\"tp-flow\" ").skip(1).collect();
        assert!(pipes.len() > 30);
        for pipe in pipes {
            let quoted: Vec<&str> = pipe.split('"').collect();
            let (line, width) = (quoted[1], quoted[3].parse::<f64>().unwrap());
            let whole = polylines(line).remove(0);
            for lane in pipe.split("<path id=\"tp-").skip(1).map(|p| p.split('"').nth(2).unwrap()) {
                let points = polylines(lane).remove(0);
                for p in &points {
                    let away = distance(*p, &whole);
                    // The corner of a right angle, where the rail begins, is farther out; so is the pipe.
                    let corner = whole.windows(3).any(|w| (w[0].0 == w[1].0 && w[1].1 == w[2].1 || w[0].1 == w[1].1 && w[1].0 == w[2].0) && (p.0 - w[1].0).hypot(p.1 - w[1].1) < width);
                    assert!(away < width / 2.0 - 0.9 || corner, "{words}: {away} from the line at {p:?}\n{line}\n{lane}");
                }
                for w in points.windows(3) {
                    let (a, b) = ((w[1].0 - w[0].0, w[1].1 - w[0].1), (w[2].0 - w[1].0, w[2].1 - w[1].1));
                    assert!(a.0 * b.0 + a.1 * b.1 > -0.5, "{words}: turns back at {:?}\n{line}\n{lane}", w[1]);
                }
                // A smooth loop has no sharp corner, but it turns more than the line does.
                assert!(turning(&points) < turning(&whole) + 0.2, "{words}: a loop\n{line}\n{lane}");
            }
        }
    }
}

/// Two pieces of line touch where an end of one lies on the other.
fn touches(a: &[Point], b: &[Point]) -> bool {
    let ends = |l: &[Point]| [l[0], *l.last().unwrap()];
    ends(a).iter().any(|p| distance(*p, b) < 0.75) || ends(b).iter().any(|p| distance(*p, a) < 0.75)
}

#[test]
fn a_page_from_before_the_access_point_does_not_forget_it() {
    let stored = vec![Alias { mac: mac(2), name: "Phone".into(), icon: String::new(), parent: Some(mac(3)) }];
    let again = |parent: Option<&str>| alias::apply(stored.clone(), "020000000002", "Renamed", "", parent).unwrap()[0].parent;
    assert_eq!(again(None), Some(mac(3)), "an old page sends no parent");
    assert_eq!(again(Some("")), None, "an empty one takes it away");
    assert_eq!(again(Some("020000000009")), Some(mac(9)));
    assert!(alias::apply(stored.clone(), "020000000002", "x", "", Some("nonsense")).is_err());
}

#[test]
fn an_online_device_does_not_move_under_an_offline_access_point() {
    let mut s = with_access_point();
    // The access point is known only by its lease: it is offline.
    s.fdb.retain(|e| e.mac != mac(3));
    s.neighbours.retain(|n| n.mac != mac(3));
    s.aliases = vec![put(3, "ap", None), put(2, "", Some(3))];
    let tree = build(&s, &show("offline"));
    let radio = get(&tree.root, "radio-phy1-ap0");
    assert!(radio.children.iter().any(|c| c.id == node_id(2)), "the phone stays on its radio");
    assert_eq!(count(&tree.root, &node_id(2)), 1);
    assert!(get(&tree.root, "offline").children.iter().all(|c| c.children.is_empty()));
}

#[test]
fn a_group_the_last_device_left_is_not_drawn() {
    let mut s = with_access_point();
    s.hosts.push(StaticHost { name: "old".into(), macs: vec![mac(4)], address: None });
    s.aliases = vec![put(3, "ap", None), put(4, "", Some(3))];
    let tree = build(&s, &show("offline"));
    assert!(tree.root.find("offline").is_none(), "nothing is left in the Offline group");
    assert!(get(&tree.root, &node_id(3)).children.iter().any(|c| c.id == node_id(4)));
}

#[test]
fn an_lldp_switch_keeps_its_address_when_a_device_moves() {
    let mut s = with_access_point();
    s.lldp = sources::parse_lldp(
        "lldp.lan1.via=LLDP\nlldp.lan1.chassis.mac=02:00:00:00:00:63\nlldp.lan1.chassis.name=office-switch\n\
         lldp.lan1.chassis.descr=Managed switch\nlldp.lan1.chassis.mgmt-ip=192.168.1.2\n",
    );
    s.aliases = vec![put(3, "ap", None), put(2, "", Some(3))];
    let tree = build(&s, &Options::default());
    assert_eq!(get(&tree.root, "sw-lan1").sub, ["192.168.1.2"]);
}

#[test]
fn an_access_point_shows_what_it_carries_in_total() {
    let mut s = with_access_point();
    s.aliases = vec![put(3, "ap", None), put(2, "", Some(3))];
    let rates = |own: Option<(u64, u64)>| {
        let mut devices = HashMap::new();
        devices.insert(ip("192.168.1.20"), (4_000_000, 0));
        if let Some(own) = own {
            devices.insert(ip("192.168.1.30"), own);
        }
        let mut s = s.clone();
        s.traffic = Some(Traffic { wan: Some((100_000, 0)), devices });
        let tree = build(&s, &show("traffic"));
        let ap = get(&tree.root, &node_id(3));
        (ap.rate, ap.sub.iter().filter(|l| l.starts_with('↓')).cloned().collect::<Vec<_>>())
    };
    // Nothing of its own: it still says what the phone below it uses.
    let (rate, lines) = rates(None);
    assert_eq!((rate, lines), (Some((4_000_000, 0)), vec!["↓ 4.0 Mbit/s ↑ 0".to_string()]));
    // Its own traffic and the phone's: one line, the total.
    let (rate, lines) = rates(Some((2_000_000, 0)));
    assert_eq!((rate, lines), (Some((6_000_000, 0)), vec!["↓ 6.0 Mbit/s ↑ 0".to_string()]));
}

#[test]
fn a_guessed_switch_can_be_named_and_made_an_access_point() {
    let mut s = with_access_point();
    let key = format_mac(&switch_mac("lan1")).replace(':', "");
    assert_ne!(switch_mac("lan1"), switch_mac("lan2"));
    assert_ne!(switch_mac("lan1"), peer_mac("lan1", "", 0));

    // Before any edit: editable via data-key, not yet an access point.
    let plain = render(&s, &Options::default()).svg;
    assert!(plain.contains(&format!("data-id=\"sw-lan1\" data-key=\"{key}\"")), "{plain}");
    assert!(!plain.contains("data-ap=\"1\""), "{plain}");

    // Named and given the Access point picture: keeps wired children and takes Wi-Fi clients.
    s.aliases = vec![
        Alias { mac: switch_mac("lan1"), name: "Room AP".into(), icon: "ap".into(), parent: None },
        Alias { mac: mac(2), name: String::new(), icon: String::new(), parent: Some(switch_mac("lan1")) },
    ];
    let tree = build(&s, &Options::default());
    let sw = get(&tree.root, "sw-lan1");
    assert_eq!((sw.label.as_str(), sw.icon), ("Room AP", Icon::AccessPoint));
    assert_eq!(sw.sub, ["3 devices"]);
    let mut under: Vec<_> = sw.children.iter().map(|c| c.id.clone()).collect();
    under.sort();
    assert_eq!(under, [node_id(1), node_id(2), node_id(3)]);
    assert!(get(&tree.root, "radio-phy1-ap0").children.is_empty());
    assert_eq!(count(&tree.root, &node_id(2)), 1);

    let svg = render(&s, &Options::default()).svg;
    assert!(
        svg.contains(&format!("data-id=\"sw-lan1\" data-key=\"{key}\" data-name=\"Room AP\" data-kind=\"ap\" data-ap=\"1\"")),
        "{svg}"
    );
    assert!(svg.contains(&format!("data-parent=\"{key}\"")), "{svg}");

    // Naming it with "AP" guesses the access point picture automatically.
    s.aliases = vec![Alias { mac: switch_mac("lan1"), name: "Hallway AP".into(), icon: String::new(), parent: None }];
    let guessed = build(&s, &Options::default());
    assert_eq!(get(&guessed.root, "sw-lan1").icon, Icon::AccessPoint);

    // Clearing name and picture removes the stand-in entry completely; "switch" is also a valid choice.
    let saved = alias::apply(Vec::new(), &key, "Office", "switch", Some("")).unwrap();
    assert_eq!(saved[0].icon, "switch");
    assert!(alias::apply(saved, &key, "", "", Some("")).unwrap().is_empty());
}

#[test]
fn a_named_switch_stays_on_an_active_port_and_hides_when_unplugged() {
    // Only one wired device on lan1, plus a Wi-Fi client put under the port's named AP.
    let mut s = home();
    s.aliases = vec![
        Alias { mac: switch_mac("lan1"), name: "Room AP".into(), icon: "ap".into(), parent: None },
        Alias { mac: mac(2), name: String::new(), icon: String::new(), parent: Some(switch_mac("lan1")) },
    ];
    let tree = build(&s, &Options::default());
    let sw = get(&tree.root, "sw-lan1");
    assert_eq!((sw.label.as_str(), sw.sub.clone()), ("Room AP", vec!["2 devices".to_string()]));

    // Zero wired devices while the port is still up: the AP stays and keeps its Wi-Fi client.
    s.fdb.retain(|e| e.mac != mac(1));
    s.neighbours.retain(|n| n.mac != mac(1));
    let tree = build(&s, &Options::default());
    let sw = get(&tree.root, "sw-lan1");
    assert_eq!((sw.children.len(), sw.sub.clone()), (1, vec!["1 device".to_string()]));

    // Unplugged port (lan2 is down): no switch is drawn and a client bound to it stays on its radio.
    let mut s = home();
    s.aliases = vec![
        Alias { mac: switch_mac("lan2"), name: "Spare AP".into(), icon: "ap".into(), parent: None },
        Alias { mac: mac(2), name: String::new(), icon: String::new(), parent: Some(switch_mac("lan2")) },
    ];
    let tree = build(&s, &show("idle"));
    assert!(tree.root.find("sw-lan2").is_none());
    assert!(get(&tree.root, "radio-phy1-ap0").children.iter().any(|c| c.id == node_id(2)));
}

#[test]
fn changing_picture_away_from_access_point_detaches_clients() {
    // Device AP changed to router: clients must stay on their radio instead of moving under it.
    let mut s = with_access_point();
    s.aliases = vec![put(3, "router", None), put(2, "", Some(3))];
    let tree = build(&s, &Options::default());
    assert!(get(&tree.root, &node_id(3)).children.is_empty());
    assert!(get(&tree.root, "radio-phy1-ap0").children.iter().any(|c| c.id == node_id(2)));

    // Port switch changed from AP back to switch: Wi-Fi client stays on its radio.
    s.aliases = vec![
        Alias { mac: switch_mac("lan1"), name: "Hall".into(), icon: "switch".into(), parent: None },
        Alias { mac: mac(2), name: String::new(), icon: String::new(), parent: Some(switch_mac("lan1")) },
    ];
    let tree = build(&s, &Options::default());
    assert!(!get(&tree.root, "sw-lan1").children.iter().any(|c| c.id == node_id(2)));
    assert!(get(&tree.root, "radio-phy1-ap0").children.iter().any(|c| c.id == node_id(2)));
}

#[test]
fn own_pictures_match_named_switches_and_vpn_peers() {
    let mut s = with_access_point();
    let sw_key = format_mac(&switch_mac("lan1")).replace(':', "");
    s.aliases = vec![Alias { mac: switch_mac("lan1"), name: "Room AP".into(), icon: "ap".into(), parent: None }];
    s.tunnels = vec![Tunnel {
        name: "tailscale0".into(),
        kind: "Tailscale".into(),
        peers: vec![Peer { name: "travel-laptop".into(), address: "100.64.0.2".into(), system: "macOS".into(), online: true }],
    }];
    let peer_key = peer_id("tailscale0", "travel-laptop", 0).strip_prefix("peer-").unwrap().to_string();
    s.pictures = vec![format!("{sw_key}.png"), format!("{peer_key}.webp")];
    let tree = build(&s, &show("vpn"));
    assert_eq!(get(&tree.root, "sw-lan1").picture.as_deref(), Some(format!("{sw_key}.png").as_str()));
    assert_eq!(get(&tree.root, &peer_id("tailscale0", "travel-laptop", 0)).picture.as_deref(), Some(format!("{peer_key}.webp").as_str()));
}

#[test]
fn infrastructure_does_not_duplicate_device_count_above_a_switch() {
    let s = with_access_point();
    let tree = build(&s, &show("infra"));
    assert_eq!(get(&tree.root, "port-lan1").sub, ["2.5 GbE"]);
    assert_eq!(get(&tree.root, "sw-lan1").sub, ["2 devices"]);
}

#[test]
fn lldp_cache_reuses_before_expiry_and_refreshes_after() {
    let dir = std::env::temp_dir().join(format!("topologifi-lldp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("lldp");
    let path = cache.to_str().unwrap();
    let sample = "lldp.lan1.via=LLDP\nlldp.lan1.chassis.name=sw1\n";
    let mut calls = 0;

    let first = sources::lldp_cached(path, 100, || {
        calls += 1;
        sample.into()
    });
    assert_eq!((calls, first.len(), first[0].name.as_str()), (1, 1, "sw1"));

    let cached = sources::lldp_cached(path, 110, || {
        calls += 1;
        "lldp.lan1.via=LLDP\nlldp.lan1.chassis.name=sw2\n".into()
    });
    assert_eq!((calls, cached.len(), cached[0].name.as_str()), (1, 1, "sw1"));

    let refreshed = sources::lldp_cached(path, 125, || {
        calls += 1;
        "lldp.lan1.via=LLDP\nlldp.lan1.chassis.name=sw2\n".into()
    });
    assert_eq!((calls, refreshed.len(), refreshed[0].name.as_str()), (2, 1, "sw2"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wireguard_recognises_ipv4_and_ipv6_default_routes_only_for_zero_prefix() {
    let dump = "\
wg0\tpriv\tpub\t51820\toff
wg0\tAAAAAAkey1=\tpsk\t1.2.3.4:51820\t0.0.0.0/0\t1000\t0\t0\t25
wg0\tBBBBBBkey2=\tpsk\t1.2.3.4:51820\t::/0\t1000\t0\t0\t25
wg0\tCCCCCCkey3=\tpsk\t1.2.3.4:51820\t0.0.0.0/32\t1000\t0\t0\t25
";
    let tunnels = sources::parse_wireguard(dump, &HashMap::new(), 1050);
    let peers = &tunnels[0].peers;
    assert_eq!(peers[0].address, "default route");
    assert_eq!(peers[1].address, "default route");
    assert_eq!(peers[2].address, "0.0.0.0");
}

#[test]
fn dns_answer_rejects_error_rcode() {
    let query = dns::query(9, "a.example", dns::IN);
    let mut answer = query.clone();
    answer[2..4].copy_from_slice(&0x8183u16.to_be_bytes()); // NXDOMAIN (RCODE=3)
    answer[6..8].copy_from_slice(&1u16.to_be_bytes());
    answer.extend([0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, 6, 5]);
    answer.extend(b"hello");
    assert_eq!(dns::answer(&answer, 9), None);
}

#[test]
fn conntrack_handles_ipv6_and_malformed_lines_without_panicking() {
    let home: HashSet<IpAddr> = [ip("2001:db8::10"), ip("192.168.1.10")].into();
    let table = concat!(
        "ipv6 10 tcp 6 100 ESTABLISHED src=2001:db8::10 dst=2606:4700:4700::1111 sport=1234 dport=443 packets=1 bytes=120 ",
        "src=2606:4700:4700::1111 dst=2001:db8::10 sport=443 dport=1234 packets=2 bytes=900 [ASSURED]\n",
        // Extra src/bytes tokens beyond the expected pair must be skipped cleanly.
        "ipv4 2 tcp 6 10 src=192.168.1.10 dst=198.51.100.7 sport=1 dport=2 bytes=10 ",
        "src=198.51.100.7 dst=192.168.1.10 sport=2 dport=1 bytes=20 src=192.168.1.10 bytes=30\n",
    );
    let flows = traffic::parse_conntrack(table, &home);
    assert_eq!(flows.len(), 1);
    assert_eq!((flows[0].device, flows[0].down, flows[0].up), (ip("2001:db8::10"), 900, 120));
}

#[test]
fn measure_works_with_lockfile_for_sequential_samples() {
    let dir = std::env::temp_dir().join(format!("topologifi-measure-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let state = dir.join("traffic");
    let path = state.to_str().unwrap();

    let first = sources::measure(path, Sample { at_ms: 10_000, wan: (1_000, 500), ..Sample::default() }, &[]);
    assert_eq!(first.wan, None);
    let second = sources::measure(path, Sample { at_ms: 15_000, wan: (6_000, 1_500), ..Sample::default() }, &[]);
    assert_eq!(second.wan, Some((8_000, 1_600)));
    assert!(dir.join("traffic.lock").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pppoe_local_address_wins_and_cgnat_is_not_public() {
    use std::net::Ipv4Addr;
    let mut msg = vec![2, 32, 0, 0];
    msg.extend(9u32.to_ne_bytes());
    // IFA_ADDRESS = ISP peer 10.0.0.1, IFA_LOCAL = router public IP 93.184.216.34
    msg.extend(attribute(1, &[10, 0, 0, 1]));
    msg.extend(attribute(2, &[93, 184, 216, 34]));
    assert_eq!(collect::parse_address(&msg), Some((9, IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)))));

    assert!(!collect::routable_ipv4(Ipv4Addr::new(100, 64, 0, 1)));
    assert!(!collect::routable_ipv4(Ipv4Addr::new(198, 51, 100, 1)));
    assert!(!collect::routable_ipv4(Ipv4Addr::new(192, 168, 1, 1)));
    assert!(collect::routable_ipv4(Ipv4Addr::new(93, 184, 216, 34)));
}

#[test]
fn lldp_switch_with_ip_keeps_device_count_in_infrastructure_view() {
    let mut s = with_access_point();
    s.lldp = sources::parse_lldp(
        "lldp.lan1.via=LLDP\nlldp.lan1.chassis.name=office-switch\nlldp.lan1.chassis.mgmt-ip=192.168.1.2\n",
    );
    let tree = build(&s, &show("infra"));
    assert_eq!(get(&tree.root, "port-lan1").sub, ["2.5 GbE"]);
    assert_eq!(get(&tree.root, "sw-lan1").sub, ["192.168.1.2", "2 devices"]);
}

#[test]
fn unnamed_port_switch_made_an_access_point_uses_access_point_label() {
    let mut s = with_access_point();
    s.aliases = vec![Alias { mac: switch_mac("lan1"), name: String::new(), icon: "ap".into(), parent: None }];
    let tree = build(&s, &Options::default());
    let sw = get(&tree.root, "sw-lan1");
    assert_eq!((sw.label.as_str(), sw.icon), ("Access point", Icon::AccessPoint));
}

#[test]
fn down_port_with_stale_fdb_dims_switch_and_rejects_online_clients() {
    let mut s = with_access_point();
    for link in &mut s.links {
        if link.name == "lan1" {
            link.up = false;
        }
    }
    s.aliases = vec![
        Alias { mac: switch_mac("lan1"), name: "Hall AP".into(), icon: "ap".into(), parent: None },
        Alias { mac: mac(2), name: String::new(), icon: String::new(), parent: Some(switch_mac("lan1")) },
    ];
    let tree = build(&s, &Options::default());
    let sw = get(&tree.root, "sw-lan1");
    assert!(sw.dimmed);
    assert!(get(&tree.root, "radio-phy1-ap0").children.iter().any(|c| c.id == node_id(2)));
    assert!(!sw.children.iter().any(|c| c.id == node_id(2)));
}

#[test]
fn own_pictures_ignore_switch_png_for_unnamed_and_match_lldp_and_named_sw() {
    // Unnamed guessed switch does not pick up switch.png; sw-lan1.png works for both guessed and LLDP.
    let mut s = with_access_point();
    s.pictures = vec!["switch.png".into(), "sw-lan1.png".into(), "room-ap.png".into()];
    let guessed = build(&s, &Options::default());
    assert_eq!(get(&guessed.root, "sw-lan1").picture.as_deref(), Some("sw-lan1.png"));

    // Only switch.png present -> unnamed switch must NOT take it.
    s.pictures = vec!["switch.png".into()];
    let no_generic = build(&s, &Options::default());
    assert_eq!(get(&no_generic.root, "sw-lan1").picture, None);

    // Custom named switch picks up slug of its name (room-ap.png).
    s.pictures = vec!["room-ap.png".into()];
    s.aliases = vec![Alias { mac: switch_mac("lan1"), name: "Room AP".into(), icon: "ap".into(), parent: None }];
    let named = build(&s, &Options::default());
    assert_eq!(get(&named.root, "sw-lan1").picture.as_deref(), Some("room-ap.png"));

    // LLDP switch also matches sw-lan1.png by id.
    let mut lldp = with_access_point();
    lldp.lldp = sources::parse_lldp("lldp.lan1.via=LLDP\nlldp.lan1.chassis.name=core-sw\n");
    lldp.pictures = vec!["sw-lan1.png".into()];
    let lldp_tree = build(&lldp, &Options::default());
    assert_eq!(get(&lldp_tree.root, "sw-lan1").picture.as_deref(), Some("sw-lan1.png"));
}

#[test]
fn wireguard_detects_default_route_in_comma_separated_allowed_ips() {
    let dump = "\
wg0\tpriv\tpub\t51820\toff
wg0\tAAAAAAkey1=\tpsk\t1.2.3.4:51820\t10.9.0.1/32, 0.0.0.0/0, ::/0\t1000\t0\t0\t25
";
    let tunnels = sources::parse_wireguard(dump, &HashMap::new(), 1050);
    assert_eq!(tunnels[0].peers[0].address, "default route");
}

#[test]
fn new_icon_choices_resolve_and_classify() {
    for &icon in &pictures::CHOICES {
        let id = pictures::symbol(icon).0.strip_prefix("tpi-").unwrap();
        assert_eq!(pictures::by_name(id), Some(icon));
    }
    assert_eq!(pictures::by_name("fridge"), Some(Icon::Fridge));
    assert_eq!(pictures::by_name("landline"), Some(Icon::Landline));
    assert_eq!(pictures::by_name("indoorcam"), Some(Icon::IndoorCamera));
    assert_eq!(pictures::by_name("switch"), Some(Icon::Switch));

    assert_eq!(classify::guess_icon("kitchen-fridge", true, 1), Icon::Fridge);
    assert_eq!(classify::guess_icon("baby-cam", true, 1), Icon::IndoorCamera);
    assert_eq!(classify::guess_icon("landline-ata", false, 1), Icon::Landline);
    assert_eq!(classify::guess_icon("miele-dishwasher", true, 1), Icon::Appliance);
    assert_eq!(classify::guess_icon("hikvision-front", false, 1), Icon::Camera);
}
