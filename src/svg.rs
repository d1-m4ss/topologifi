//! Draws a placed tree. Colours come from topologifi.css; text and lines use
//! `currentColor`, so the picture follows the LuCI theme.
//!
//! Host names are chosen by whoever joins the network, so every string goes
//! through [`escape`].

use crate::flow::{self, Moving};
use crate::layout::{link_rows, tall, Layout, Placed, BESIDE, COLUMN, STRAIGHT};
use crate::pictures;
use crate::traffic::Rate;
use crate::tree::{speed_name, Icon, Node, Socket};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Square taken by a picture.
pub const ICON: u32 = 52;
/// Where the owner of the router may put pictures of their own devices.
const OWN_PICTURES: &str = "/luci-static/resources/topologifi/devices/";
/// Characters of a name per line, and of a line below it: what fits a column.
const NAME_WIDTH: usize = 18;
const SUB_LIMIT: usize = 26;
const LINE: u32 = 16;
/// How far over a picture a line passes to the column behind it.
const OVER: u32 = 7;
/// The fold button: how far right of the column, and its size.
const BUTTON_OUT: u32 = 12;
const BUTTON_RADIUS: u32 = 11;
/// Width of the curve that takes another provider's line into the router's.
const MERGE: u32 = 56;
/// Going down: the spines of a grid start this far above its first row.
const GRID_TOP: u32 = 10;
/// Radius of the rounded turns of the lines of a grid.
const CORNER: u32 = 14;

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push_str("&#10;"),
            // Other control characters and non-characters are invalid in XML.
            c if c.is_control() || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit - 1).collect();
    out.push('…');
    out
}

/// A long name takes a second line, broken after a `-`, `_`, `.` or space.
pub fn name_lines(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= NAME_WIDTH {
        return vec![name.to_string()];
    }
    let cut = chars[..NAME_WIDTH]
        .iter()
        .rposition(|c| "-_. ".contains(*c))
        .filter(|&i| i >= 5)
        .map_or(NAME_WIDTH, |i| i + 1);
    let first: String = chars[..cut].iter().collect();
    let rest: String = chars[cut..].iter().collect();
    vec![first.trim_end().to_string(), shorten(&rest, NAME_WIDTH)]
}

/// Lines of text below the picture of a node.
pub fn text_rows(node: &Node) -> u32 {
    (name_lines(&node.label).len() + node.sub.len() + usize::from(node.warn.is_some())) as u32
}

/// Which way the tree grows. Lines are worked out along the way of growth (`u`:
/// to the right, or down) and across it (`v`); the frame turns that into x and y.
#[derive(Clone, Copy)]
struct Frame {
    down: bool,
    /// Nothing moves.
    still: bool,
}

impl Frame {
    fn xy(self, u: u32, v: u32) -> (u32, u32) {
        if self.down {
            (v, u)
        } else {
            (u, v)
        }
    }

    fn push_point(self, out: &mut String, u: u32, v: u32) {
        let (x, y) = self.xy(u, v);
        let _ = write!(out, "{x} {y}");
    }

    fn push_at(self, out: &mut String, u: u32, v: u32) {
        out.push('M');
        self.push_point(out, u, v);
    }

    fn push_along(self, out: &mut String, u: u32) {
        out.push(if self.down { 'V' } else { 'H' });
        let _ = write!(out, "{u}");
    }

    fn push_curve(self, out: &mut String, a: (u32, u32), b: (u32, u32), end: (u32, u32)) {
        out.push('C');
        self.push_point(out, a.0, a.1);
        out.push(' ');
        self.push_point(out, b.0, b.1);
        out.push(' ');
        self.push_point(out, end.0, end.1);
    }

    /// Where the line of a node leaves it: beside the picture, or below the text.
    fn exit(self, p: &Placed) -> u32 {
        if self.down {
            p.y + tall(p.node) + 4
        } else {
            p.x + ICON / 2 + 6
        }
    }

    /// Where the line to a node ends, short of its picture.
    fn entry(self, p: &Placed) -> u32 {
        if self.down {
            p.y - 6
        } else {
            p.x - ICON / 2 - 6
        }
    }

    /// The line of a node, across the way of growth.
    fn middle(self, p: &Placed) -> u32 {
        if self.down {
            p.x
        } else {
            p.y + ICON / 2
        }
    }

    fn button(self, p: &Placed) -> u32 {
        if self.down {
            self.exit(p) + 6 + BUTTON_RADIUS
        } else {
            p.x + COLUMN / 2 + BUTTON_OUT
        }
    }

    /// Where the curve to a node is done and its straight piece starts, which
    /// is where the text about the link goes.
    fn column(self, c: &Placed) -> u32 {
        if self.down {
            c.y - 6 - STRAIGHT - 16 * link_rows(c.node)
        } else {
            c.x - COLUMN / 2
        }
    }

    /// Length of the curve that takes another provider's line into the router's.
    fn merge(self) -> u32 {
        if self.down {
            72
        } else {
            MERGE
        }
    }
}

/// From the edge of a picture to the button and on to the edge of the child's.
struct Branch {
    frame: Frame,
    /// The parent's line, across the way of growth.
    middle: u32,
    start: u32,
    button: u32,
}

impl Branch {
    fn of(p: &Placed, frame: Frame) -> Branch {
        Branch { frame, middle: frame.middle(p), start: frame.exit(p), button: frame.button(p) }
    }

    fn push_trunk(&self, out: &mut String) {
        self.frame.push_at(out, self.start, self.middle);
        self.frame.push_along(out, self.button);
    }

    /// An S-curve from the button to `height`, done by the time the column starts.
    fn push_curve(&self, out: &mut String, column: u32, height: u32) {
        let half = self.button + (column - self.button) / 2;
        self.frame.push_curve(out, (half, self.middle), (half, height), (column, height));
    }
}

/// Down and up, for a node that is using the internet right now.
fn busy(p: &Placed) -> Option<Rate> {
    p.node.rate.filter(|(down, up)| down + up >= 1_000)
}

/// What is known about a connection, written along it. With several providers
/// it goes along the line of the one that carries the traffic.
fn link_text(out: &mut String, branch: &Branch, parent: &Placed, c: &Placed) {
    let f = branch.frame;
    if f.down {
        // Beside the straight piece of line before the node, from the top.
        let first = c.node.link.lines().take(1);
        let side = [c.node.side.as_str()].into_iter().filter(|s| !s.is_empty());
        for (row, text) in first.chain(side).chain(c.node.link.lines().skip(1)).enumerate() {
            let _ = write!(
                out,
                "<text class=\"tp-link\" style=\"text-anchor:start\" x=\"{}\" y=\"{}\">{}</text>",
                c.x + BESIDE,
                f.column(c) + STRAIGHT + 16 * row as u32,
                escape(text)
            );
        }
        return;
    }
    let end = if c.feeds.is_empty() { f.entry(c) } else { f.column(c) - f.merge() };
    let x = (branch.button + BUTTON_RADIUS + end) / 2;
    let active = c.feeds.iter().find(|f| parent.node.spare && !f.node.spare);
    let middle = active.map_or(branch.middle, |f| f.y + ICON / 2);
    let below = [c.node.side.as_str()].into_iter().filter(|s| !s.is_empty()).chain(c.node.link.lines().skip(1));
    let above = c.node.link.lines().next();
    let rows = above.map(|text| (text, middle - 13));
    for (text, y) in rows.into_iter().chain(below.zip((0..).map(|i| middle + 21 + i * LINE))) {
        let _ = write!(out, "<text class=\"tp-link\" x=\"{x}\" y=\"{y}\">{}</text>", escape(text));
    }
}

/// From each other provider along its own line, then into the line of `c`.
fn feeds(out: &mut String, f: Frame, parent: &Placed, c: &Placed) {
    // The dashed ones first, so that the working line lies on top.
    let mut order: Vec<&Placed> = c.feeds.iter().collect();
    order.sort_by_key(|o| !o.node.spare);
    for feed in order {
        let column = f.column(c);
        let (turn, half) = (column - f.merge(), column - f.merge() / 2);
        let (from, to) = (f.middle(feed), f.middle(c));
        let mut d = String::with_capacity(64);
        f.push_at(&mut d, f.exit(feed), from);
        f.push_along(&mut d, turn);
        f.push_curve(&mut d, (half, from), (half, to), (column, to));
        if feed.node.spare {
            let _ = write!(out, "<path class=\"tp-line tp-spare\" d=\"{d}\"/>");
            continue;
        }
        f.push_along(&mut d, f.entry(c));
        let _ = write!(out, "<path class=\"tp-line\" d=\"{d}\"/>");
        if parent.node.spare {
            if let Some(rate) = busy(c) {
                flow::draw(out, vec![(d, rate)], f.still);
            }
        }
    }
}

/// To the right, like the grid going down turned on its side: a curve to a rail beside
/// the first column, a bus above the first row, a spine down the left of every farther
/// column, and a tick from its spine into every picture. Nothing turns at a right angle.
fn grid_right(branch: &Branch, p: &Placed, d: &mut String, moving: &mut Moving) {
    let first = &p.children[0];
    let rail = first.x - COLUMN / 2;
    let mut to_rail = String::with_capacity(32);
    branch.push_curve(&mut to_rail, rail, branch.middle);
    let bus = first.y - OVER;
    let farther: BTreeSet<u32> = p.children.iter().map(|c| c.x).filter(|&x| x != first.x).collect();
    let spine = |c: &Placed| if c.x == first.x { rail } else { spine_x(c) };
    let middle = |c: &Placed| c.y + ICON / 2;
    // A tick leaves the spine on the side the traffic comes from: from below for the
    // pictures of the first column above the parent, straight for the one level with it.
    let off = |c: &Placed| match middle(c).cmp(&branch.middle) {
        Ordering::Less if c.x == first.x => middle(c) + CORNER,
        Ordering::Equal if c.x == first.x => middle(c),
        _ => middle(c) - CORNER,
    };
    // Off the spine and on into the picture.
    let push_tick = |out: &mut String, c: &Placed| {
        let s = spine(c);
        let m = middle(c);
        if off(c) != m {
            let _ = write!(out, "Q{s} {m} {} {m}", s + CORNER);
        }
        let _ = write!(out, "H{}", branch.frame.entry(c));
    };
    // The lowest tick of a column ends its spine.
    let end = |x: u32| p.children.iter().filter(|c| c.x == x).map(|c| middle(c) - CORNER).max().unwrap_or(bus);
    // With farther columns the rail climbs to the bus, which runs along over the pictures.
    let top = if farther.is_empty() { middle(first) - CORNER } else { bus + CORNER };
    let _ = write!(d, "{to_rail}M{rail} {top}V{}", end(first.x));
    let mut to_bus = String::new();
    if let Some(&last) = farther.last() {
        let reach = last - COLUMN / 2 - 2;
        let _ = write!(to_bus, "V{}Q{rail} {bus} {} {bus}", bus + CORNER, rail + CORNER);
        let _ = write!(d, "M{rail} {}Q{rail} {bus} {} {bus}H{}", bus + CORNER, rail + CORNER, reach - CORNER);
    }
    for &x in &farther {
        let s = x - COLUMN / 2 - 2;
        let _ = write!(d, "M{} {bus}Q{s} {bus} {s} {}V{}", s - CORNER, bus + CORNER, end(x));
    }
    for c in &p.children {
        let _ = write!(d, "M{} {}", spine(c), off(c));
        push_tick(d, c);
        if let Some(rate) = busy(c) {
            let mut path = String::with_capacity(96);
            branch.push_trunk(&mut path);
            path.push_str(&to_rail);
            if c.x == first.x {
                let _ = write!(path, "V{}", off(c));
            } else {
                let s = spine_x(c);
                let _ = write!(path, "{to_bus}H{}Q{s} {bus} {s} {}V{}", s - CORNER, bus + CORNER, middle(c) - CORNER);
            }
            push_tick(&mut path, c);
            moving.push((path, rate));
        }
    }
}

/// Where the spine of the column of a node runs, left of its text.
fn spine_x(c: &Placed) -> u32 {
    c.x - COLUMN / 2 - 2
}

/// Downwards: a curve from the button to the top of a spine down the left of
/// each column, and a tick from it to every picture. Nothing turns at a right angle.
fn grid_down(branch: &Branch, p: &Placed, d: &mut String, moving: &mut Moving) {
    let top = p.children[0].y - GRID_TOP;
    let columns: BTreeSet<u32> = p.children.iter().map(spine_x).collect();
    for s in &columns {
        let mut column = p.children.iter().filter(|c| spine_x(c) == *s).collect::<Vec<_>>();
        column.sort_by_key(|c| c.y);
        // The spine ends in the tick of its lowest picture.
        let push_down_to = |out: &mut String, c: &Placed| {
            let mid = c.y + ICON / 2;
            let _ = write!(out, "V{}Q{s} {mid} {} {mid}H{}", mid - CORNER, s + CORNER, c.x - ICON / 2 - 6);
        };
        let mut way = String::with_capacity(32);
        branch.push_curve(&mut way, top, *s);
        branch.frame.push_at(d, branch.button, branch.middle);
        d.push_str(&way);
        push_down_to(d, column[column.len() - 1]);
        for c in &column[..column.len() - 1] {
            let mid = c.y + ICON / 2;
            let _ = write!(d, "M{s} {}Q{s} {mid} {} {mid}H{}", mid - CORNER, s + CORNER, c.x - ICON / 2 - 6);
        }
        for (c, rate) in column.iter().filter_map(|c| Some((c, busy(c)?))) {
            let mut path = String::with_capacity(80);
            branch.push_trunk(&mut path);
            path.push_str(&way);
            push_down_to(&mut path, c);
            moving.push((path, rate));
        }
    }
}

fn lines(out: &mut String, f: Frame, p: &Placed) {
    let branch = Branch::of(p, f);
    if !p.children.is_empty() {
        let mut d = String::with_capacity(128);
        branch.push_trunk(&mut d);
        let mut moving = Vec::new();
        if p.node.grid {
            if f.down {
                grid_down(&branch, p, &mut d, &mut moving);
            } else {
                grid_right(&branch, p, &mut d, &mut moving);
            }
        } else {
            for c in &p.children {
                f.push_at(&mut d, branch.button, branch.middle);
                let mark = d.len();
                branch.push_curve(&mut d, f.column(c), f.middle(c));
                f.push_along(&mut d, f.entry(c));
                if let Some(rate) = busy(c).filter(|_| !p.node.spare) {
                    let mut path = String::with_capacity(64);
                    branch.push_trunk(&mut path);
                    path.push_str(&d[mark..]);
                    moving.push((path, rate));
                }
            }
        }
        let class = if p.node.spare { "tp-line tp-spare" } else { "tp-line" };
        let _ = write!(out, "<path class=\"{class}\" d=\"{d}\"/>");
        flow::draw(out, moving, f.still);
        for c in &p.children {
            feeds(out, f, p, c);
        }
        for c in p.children.iter().filter(|c| !c.node.link.is_empty()) {
            link_text(out, &branch, p, c);
        }
        button_at(out, p, &branch, "−");
    } else if p.node.folded {
        let mut trunk = String::with_capacity(24);
        branch.push_trunk(&mut trunk);
        let _ = write!(out, "<path class=\"tp-line\" d=\"{trunk}\"/>");
        button_at(out, p, &branch, &format!("+{}", p.node.hidden));
    }
    for c in &p.children {
        lines(out, f, c);
    }
}

fn button_at(out: &mut String, p: &Placed, branch: &Branch, text: &str) {
    let (x, y) = branch.frame.xy(branch.button, branch.middle);
    let _ = write!(
        out,
        "<g class=\"tp-fold\" data-fold=\"{}\"><circle cx=\"{x}\" cy=\"{y}\" r=\"{BUTTON_RADIUS}\"/><text x=\"{x}\" y=\"{}\">{}</text></g>",
        escape(&p.node.id),
        y + 4,
        escape(text),
    );
}

fn nodes(out: &mut String, p: &Placed) {
    let n = p.node;
    let class = if n.dimmed { "tp-node tp-dim" } else { "tp-node" };
    let _ = write!(out, "<g class=\"{class}\" data-id=\"{}\"", escape(&n.id));
    if let Some(key) = &n.key {
        let _ = write!(out, " data-key=\"{}\"", escape(key));
    }
    if let Some((name, kind)) = &n.alias {
        let _ = write!(out, " data-name=\"{}\" data-kind=\"{}\"", escape(name), escape(kind));
    }
    if let Some(parent) = &n.parent {
        let _ = write!(out, " data-parent=\"{}\"", escape(parent));
    }
    // The page lists these as the places a device can be put under.
    if n.icon == Icon::AccessPoint && (n.id.starts_with("c-") || n.key.is_some()) {
        out.push_str(" data-ap=\"1\"");
    }
    if n.unknown {
        out.push_str(" data-new=\"1\"");
    }
    out.push('>');
    if !n.tooltip.is_empty() {
        let _ = write!(out, "<title>{}</title>", escape(&n.tooltip));
    }
    icon(out, p);
    if n.unknown {
        let (x, y) = (p.x + 14, p.y);
        let _ = write!(
            out,
            "<rect class=\"tp-new\" x=\"{x}\" y=\"{y}\" width=\"30\" height=\"15\" rx=\"7.5\"/>\
             <text class=\"tp-new-text\" x=\"{}\" y=\"{}\">new</text>",
            x + 15,
            y + 11,
        );
    }
    let mut y = p.y + ICON + 18;
    for line in name_lines(&n.label) {
        let _ = write!(out, "<text class=\"tp-label\" x=\"{}\" y=\"{y}\">{}</text>", p.x, escape(&line));
        y += LINE;
    }
    for sub in &n.sub {
        let _ = write!(out, "<text class=\"tp-sub\" x=\"{}\" y=\"{y}\">{}</text>", p.x, escape(&shorten(sub, SUB_LIMIT)));
        y += LINE;
    }
    if let Some(warn) = &n.warn {
        let _ = write!(out, "<text class=\"tp-warn\" x=\"{}\" y=\"{y}\">{}</text>", p.x, escape(&shorten(warn, SUB_LIMIT)));
    }
    out.push_str("</g>");
    for c in p.children.iter().chain(&p.feeds) {
        nodes(out, c);
    }
}

fn symbols(out: &mut String, p: &Placed, used: &mut BTreeSet<&'static str>) {
    let icon: Icon = p.node.icon;
    let (id, body) = pictures::symbol(icon);
    if p.node.picture.is_none() && used.insert(id) {
        let _ = write!(out, "<symbol id=\"{id}\" viewBox=\"0 0 48 48\">{body}</symbol>");
    }
    for c in p.children.iter().chain(&p.feeds) {
        symbols(out, c, used);
    }
}

fn icon(out: &mut String, p: &Placed) {
    let n = p.node;
    if let Some(file) = &n.picture {
        let _ = write!(
            out,
            "<image href=\"{OWN_PICTURES}{}\" x=\"{}\" y=\"{}\" width=\"{ICON}\" height=\"{ICON}\"/>",
            escape(file),
            p.x - ICON / 2,
            p.y,
        );
        return;
    }
    let _ = write!(
        out,
        "<use class=\"tp-pic\" href=\"#{}\" x=\"{}\" y=\"{}\" width=\"{ICON}\" height=\"{ICON}\"/>",
        pictures::symbol(n.icon).0,
        p.x - ICON / 2,
        p.y,
    );
}

pub fn draw(layout: &Layout) -> String {
    let mut out = String::with_capacity(32 * 1024);
    let (w, h) = (layout.width, layout.height);
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"tp-svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs>"
    );
    out.push_str(pictures::GRADIENTS);
    // Only what this picture uses goes over the wire.
    let mut used = BTreeSet::new();
    symbols(&mut out, &layout.root, &mut used);
    out.push_str("</defs>");
    lines(&mut out, Frame { down: layout.down, still: layout.still }, &layout.root);
    nodes(&mut out, &layout.root);
    out.push_str("</svg>");
    out
}

/// The sockets of the case, three in a row.
pub fn panel(sockets: &[Socket]) -> String {
    const CELL: (usize, usize) = (56, 62);
    if sockets.is_empty() {
        return String::new();
    }
    let rows = sockets.len().div_ceil(3);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"tp-ports\" width=\"{}\" height=\"{}\">",
        3 * CELL.0,
        rows * CELL.1
    );
    for (i, s) in sockets.iter().enumerate() {
        let (x, y) = (i % 3 * CELL.0 + 4, i / 3 * CELL.1 + 2);
        let (colour, speed) = match s.speed_mbps {
            _ if !s.up => ("#6b7280", "off".to_string()),
            Some(m) if m >= 2500 => ("#22c55e", speed_name(m)),
            Some(m) if m >= 1000 => ("#3b82f6", speed_name(m)),
            Some(m) => ("#f59e0b", speed_name(m)),
            None => ("#3b82f6", "up".to_string()),
        };
        let role = if s.wan { " (WAN)" } else { "" };
        let _ = write!(
            out,
            "<g><title>{name}{role}: {speed}</title><rect x=\"{x}\" y=\"{y}\" width=\"48\" height=\"30\" rx=\"4\" fill=\"{colour}\"/>\
             <path fill=\"#111827\" d=\"M{} {}h28v14h-5v5h-18v-5h-5z\"/><text x=\"{cx}\" y=\"{}\">{name}{role}</text>\
             <text class=\"tp-sub\" x=\"{cx}\" y=\"{}\">{speed}</text></g>",
            x + 10,
            y + 5,
            y + 43,
            y + 56,
            name = escape(&s.name),
            cx = x + 24,
        );
    }
    out.push_str("</svg>");
    out
}
