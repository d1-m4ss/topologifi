//! Traffic, infrastructure view, renaming and the optional sources.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use topologifi::model::*;
use topologifi::traffic::{self, Sample, Traffic};
use topologifi::tree::{build, Icon, Node, Options};
use topologifi::{alias, dns, json, render, rpc, sources, uci};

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
    s.aliases = vec![Alias { mac: mac(1), name: "Basement".into(), icon: "printer".into() }];
    let t = build(&s, &Options::default());
    let node = get(&t.root, "c-020000000001");
    assert_eq!((node.label.as_str(), node.icon), ("Basement", Icon::Printer));

    // A name alone keeps the picture, unless it says what the device is.
    for (name, icon) in [("Basement", Icon::Server), ("Kitchen TV", Icon::Screen)] {
        s.aliases = vec![Alias { mac: mac(1), name: name.into(), icon: String::new() }];
        let t = build(&s, &Options::default());
        assert_eq!(get(&t.root, "c-020000000001").icon, icon, "{name}");
    }

    let list = alias::change(Vec::new(), mac(1), " it's\u{1} mine ", "nonsense");
    assert_eq!(list, [Alias { mac: mac(1), name: "it's mine".into(), icon: String::new() }]);
    assert_eq!(alias::parse(&alias::format(&list)), list);
    // Clearing both keeps the device recognised; an unnamed one gets no entry.
    assert_eq!(alias::change(list, mac(1), "", ""), [Alias { mac: mac(1), name: String::new(), icon: String::new() }]);
    assert!(alias::change(Vec::new(), mac(1), "", "").is_empty());
    assert!(alias::save("zz:zz", "x", "").is_err());
    assert!(alias::confirm("").is_err() && alias::confirm(",").is_err() && alias::confirm("zz").is_err());

    let many: Vec<Alias> =
        (0..512u16).map(|i| Alias { mac: [2, 0, 0, 0, (i >> 8) as u8, i as u8], name: "x".into(), icon: String::new() }).collect();
    assert!(alias::full(&many, [0x04; 6], "new", ""));
    assert!(!alias::full(&many, mac(7), "renamed", "") && !alias::full(&many, [0x04; 6], "", ""));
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
    assert_eq!(get(&t.root, "peer-tailscale0-1").icon, Icon::Iphone);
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
    s.aliases = vec![Alias { mac: away, name: "Shed".into(), icon: String::new() }];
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
fn a_screen_that_wants_less_motion_gets_the_dashes_without_the_movement() {
    let mut s = home();
    s.traffic = Some(Traffic { wan: Some((5_000_000, 0)), devices: HashMap::new() });
    let moving = render(&s, &show("traffic")).svg;
    let still = render(&s, &show("traffic,still")).svg;
    assert!(moving.contains("<animate"));
    // The dashes stay, so that the way of the traffic is still to be seen.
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
    assert!(svg.contains(&format!("Q{} {} {} {}\"><animate", far.x, far.y - 7, far.x, far.y - 1)));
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
    assert!(get(&t.root, "peer-wg0-0").sub.iter().any(|l| l == rate));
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
    let kinds: Vec<Icon> = (0..4).map(|i| get(&t.root, &format!("peer-tailscale0-{i}")).icon).collect();
    assert_eq!(kinds, [Icon::Tablet, Icon::Iphone, Icon::Tablet, Icon::Phone]);
}
