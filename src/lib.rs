//! Router state -> device tree -> SVG. Everything here except `collect` is
//! pure, so it is tested on any machine without a router.

pub mod alias;
pub mod classify;
pub mod collector;
pub mod collect;
pub mod dns;
pub mod ethtool;
pub mod json;
pub mod layout;
pub mod model;
pub mod net;
pub mod pictures;
pub mod remote;
pub mod netlink;
pub mod rpc;
pub mod sources;
pub mod svg;
pub mod traffic;
pub mod tree;
pub mod uci;

use model::Snapshot;
use tree::Options;

pub struct Rendered {
    pub svg: String,
    pub width: u32,
    pub height: u32,
    /// Where the router is; the page keeps it still when the tree changes.
    pub anchor_x: u32,
    pub anchor_y: u32,
    pub online: usize,
    pub offline: usize,
    /// Port panel and link log of the infrastructure view.
    pub panel: String,
    pub events: Vec<String>,
    /// MACs of the devices marked as new, as twelve hex digits.
    pub unknown: Vec<String>,
}

pub fn render(snapshot: &Snapshot, options: &Options) -> Rendered {
    let tree = tree::build(snapshot, options);
    let mut placed = layout::place_as(&tree.root, options.down);
    placed.still = options.still;
    Rendered {
        svg: svg::draw(&placed),
        width: placed.width,
        height: placed.height,
        anchor_x: placed.anchor_x,
        anchor_y: placed.anchor_y,
        online: tree.online,
        offline: tree.offline,
        panel: if options.infra { svg::panel(&tree.sockets) } else { String::new() },
        events: snapshot.events.iter().map(|e| format!("{}  {}  {}", e.time, e.device, e.state)).collect(),
        unknown: tree.unknown,
    }
}
