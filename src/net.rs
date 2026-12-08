//! Which devices of the router face the home network and which face upstream.

use crate::model::{Interface, Snapshot};
use std::collections::{BTreeSet, HashSet};

/// Named or configured as a way out. A bridged "lan" that takes its address by
/// DHCP (a dumb AP) is still the home network.
pub fn upstream(i: &Interface) -> bool {
    i.name.to_ascii_lowercase().contains("wan")
        || matches!(i.proto.as_str(), "pppoe" | "pptp" | "l2tp" | "qmi" | "ncm" | "mbim" | "modemmanager" | "3g" | "wwan" | "dhcpv6")
}

fn base(device: &str) -> &str {
    device.split('.').next().unwrap_or(device)
}

#[derive(Default)]
pub struct Sides<'a> {
    /// Devices on which hosts of the home network are known.
    pub lan: BTreeSet<&'a str>,
    /// LAN devices that are not bridges: a routed port.
    pub routed: BTreeSet<&'a str>,
    /// Ports of a LAN bridge that only carry the VLAN of an upstream interface.
    pub wan_ports: BTreeSet<&'a str>,
}

pub fn sides(s: &Snapshot) -> Sides<'_> {
    let radios: HashSet<&str> = s.radios.iter().map(|r| r.ifname.as_str()).collect();
    let mut out = Sides::default();

    for i in s.interfaces.iter().filter(|i| !upstream(i)) {
        let bridge = base(&i.device);
        let mut members = s.links.iter().filter(|l| l.master.as_deref() == Some(bridge)).peekable();
        if members.peek().is_some() {
            // docker0 and the like: nothing but virtual members and no address of ours.
            if i.proto == "none" && !members.any(|l| l.physical || radios.contains(l.name.as_str())) {
                continue;
            }
            // With bridge VLAN filtering the interface sits on "br-lan.10":
            // hosts are then known under both names.
            out.lan.insert(bridge);
            out.lan.insert(i.device.as_str());
        } else if i.proto == "static"
            && !i.gateway
            && s.links.iter().any(|l| l.name == i.device)
            && !s.routes.iter().any(|r| r.device == i.device)
        {
            out.lan.insert(i.device.as_str());
            out.routed.insert(i.device.as_str());
        }
    }

    let is_upstream_vlan = |bridge: &str, vlan: &str| {
        let device = format!("{bridge}.{vlan}");
        s.interfaces.iter().any(|i| upstream(i) && i.device == device)
    };
    let mut home = HashSet::new();
    for v in &s.bridge_vlans {
        let up = is_upstream_vlan(&v.bridge, &v.vlan);
        for port in &v.ports {
            if up {
                out.wan_ports.insert(port.as_str());
            } else {
                home.insert(port.as_str());
            }
        }
    }
    out.wan_ports.retain(|p| !home.contains(p));
    out
}
