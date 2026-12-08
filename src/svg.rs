//! Draws a placed tree. Colours come from topologifi.css; text and lines use
//! `currentColor`, so the picture follows the LuCI theme.
//!
//! Host names are chosen by whoever joins the network, so every string goes
//! through [`escape`].

use crate::layout::{Layout, Placed, COLUMN};
use crate::pictures;
use crate::tree::{speed_name, Icon, Node, Socket};
use std::collections::BTreeSet;
use std::fmt::Write;

/// Square taken by a picture; outline icons are smaller inside it.
const ICON: u32 = 52;
const OUTLINE: u32 = 34;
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

/// From the edge of a picture to the button and on to the edge of the child's.
struct Branch {
    /// Height of the parent's line.
    middle: u32,
    start: u32,
    button: u32,
}

impl Branch {
    fn of(p: &Placed) -> Branch {
        Branch { middle: p.y + ICON / 2, start: p.x + ICON / 2 + 6, button: p.x + COLUMN / 2 + BUTTON_OUT }
    }

    fn trunk(&self) -> String {
        format!("M{} {}H{}", self.start, self.middle, self.button)
    }

    /// An S-curve from the button to `height`, done by the time the column starts.
    fn curve(&self, column: u32, height: u32) -> String {
        let half = self.button + (column - self.button) / 2;
        format!("C{half} {m} {half} {height} {column} {height}", m = self.middle)
    }
}

/// Where the line to a node ends, left of its picture.
fn entry(p: &Placed) -> u32 {
    p.x - ICON / 2 - 6
}

/// Moving dashes towards whatever is using the internet right now. The movement
/// is part of the picture: themes stop CSS animations when the system asks for
/// less motion, and this one was asked for with a checkbox.
fn flow(out: &mut String, d: &str) {
    let _ = write!(
        out,
        "<path class=\"tp-glow\" d=\"{d}\"/><path class=\"tp-flow\" d=\"{d}\">\
         <animate attributeName=\"stroke-dashoffset\" from=\"0\" to=\"-16\" dur=\".7s\" repeatCount=\"indefinite\"/></path>"
    );
}

fn busy(p: &Placed) -> bool {
    p.node.rate.is_some_and(|(down, up)| down + up >= 1_000)
}

/// What is known about a connection, written along it. With several providers
/// it goes along the line of the one that carries the traffic.
fn link_text(out: &mut String, branch: &Branch, parent: &Placed, c: &Placed) {
    let end = if c.feeds.is_empty() { entry(c) } else { joined(c) };
    let x = (branch.button + BUTTON_RADIUS + end) / 2;
    let active = c.feeds.iter().find(|f| parent.node.spare && !f.node.spare);
    let middle = active.map_or(branch.middle, |f| f.y + ICON / 2);
    let below = [c.node.side.as_str()].into_iter().filter(|s| !s.is_empty()).chain(c.node.link.lines().skip(1));
    let above = c.node.link.lines().next();
    let rows = above.map(|text| (text, middle - 9));
    for (text, y) in rows.into_iter().chain(below.zip((0..).map(|i| middle + 18 + i * LINE))) {
        let _ = write!(out, "<text class=\"tp-link\" x=\"{x}\" y=\"{y}\">{}</text>", escape(text));
    }
}

/// Where the lines of other providers meet the line of a node.
fn joined(c: &Placed) -> u32 {
    c.x - COLUMN / 2 - MERGE
}

/// From each other provider along its own height, then up into the line of `c`.
fn feeds(out: &mut String, parent: &Placed, c: &Placed) {
    // The dashed ones first, so that the working line lies on top.
    let mut order: Vec<&Placed> = c.feeds.iter().collect();
    order.sort_by_key(|f| !f.node.spare);
    for f in order {
        let (turn, column) = (joined(c), c.x - COLUMN / 2);
        let (half, from, to) = (turn + MERGE / 2, f.y + ICON / 2, c.y + ICON / 2);
        let mut d = format!("M{} {from}H{turn}C{half} {from} {half} {to} {column} {to}", f.x + ICON / 2 + 6);
        if f.node.spare {
            let _ = write!(out, "<path class=\"tp-line tp-spare\" d=\"{d}\"/>");
            continue;
        }
        let _ = write!(d, "H{}", entry(c));
        let _ = write!(out, "<path class=\"tp-line\" d=\"{d}\"/>");
        if parent.node.spare && busy(c) {
            flow(out, &d);
        }
    }
}

fn lines(out: &mut String, p: &Placed) {
    let branch = Branch::of(p);
    if !p.children.is_empty() {
        let mut d = branch.trunk();
        let mut moving = Vec::new();
        if p.node.grid {
            // One curve to a rail beside the first column, and a tick per row.
            let first = &p.children[0];
            let rail = first.x - COLUMN / 2;
            let lowest = p.children.iter().map(|c| c.y).max().unwrap_or(first.y);
            let to_rail = branch.curve(rail, branch.middle);
            let _ = write!(d, "{to_rail}M{rail} {}V{}", first.y + ICON / 2, lowest + ICON / 2);
            for c in &p.children {
                let near = c.x == first.x;
                let middle = c.y + ICON / 2;
                if near {
                    let _ = write!(d, "M{rail} {middle}H{}", entry(c));
                }
                if busy(c) {
                    let way = if near {
                        format!("V{middle}H{}", entry(c))
                    } else {
                        // Farther columns are reached over the pictures in front of them.
                        let way = format!("V{}H{}V{}", c.y - OVER, c.x, c.y - 1);
                        let _ = write!(d, "M{rail} {}H{}V{}", c.y - OVER, c.x, c.y - 1);
                        way
                    };
                    moving.push(format!("{}{to_rail}{way}", branch.trunk()));
                }
            }
        } else {
            for c in &p.children {
                let to_child = format!("{}H{}", branch.curve(c.x - COLUMN / 2, c.y + ICON / 2), entry(c));
                let _ = write!(d, "M{} {}{to_child}", branch.button, branch.middle);
                if busy(c) && !p.node.spare {
                    moving.push(format!("{}{to_child}", branch.trunk()));
                }
            }
        }
        let class = if p.node.spare { "tp-line tp-spare" } else { "tp-line" };
        let _ = write!(out, "<path class=\"{class}\" d=\"{d}\"/>");
        for d in &moving {
            flow(out, d);
        }
        for c in &p.children {
            feeds(out, p, c);
        }
        for c in p.children.iter().filter(|c| !c.node.link.is_empty()) {
            link_text(out, &branch, p, c);
        }
        button_at(out, p, &branch, "−");
    } else if p.node.folded {
        let _ = write!(out, "<path class=\"tp-line\" d=\"{}\"/>", branch.trunk());
        button_at(out, p, &branch, &format!("+{}", p.node.hidden));
    }
    for c in &p.children {
        lines(out, c);
    }
}

fn button_at(out: &mut String, p: &Placed, branch: &Branch, text: &str) {
    let _ = write!(
        out,
        "<g class=\"tp-fold\" data-fold=\"{}\"><circle cx=\"{x}\" cy=\"{y}\" r=\"{BUTTON_RADIUS}\"/><text x=\"{x}\" y=\"{}\">{}</text></g>",
        escape(&p.node.id),
        branch.middle + 4,
        escape(text),
        x = branch.button,
        y = branch.middle,
    );
}

fn nodes(out: &mut String, p: &Placed) {
    let n = p.node;
    let class = if n.dimmed { "tp-node tp-dim" } else { "tp-node" };
    let _ = write!(out, "<g class=\"{class}\" data-id=\"{}\"", escape(&n.id));
    if let Some((name, kind)) = &n.alias {
        let _ = write!(out, " data-name=\"{}\" data-kind=\"{}\"", escape(name), escape(kind));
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
        let size = if pictures::is_outline(icon) { 24 } else { 48 };
        let _ = write!(out, "<symbol id=\"{id}\" viewBox=\"0 0 {size} {size}\">{body}</symbol>");
    }
    for c in p.children.iter().chain(&p.feeds) {
        symbols(out, c, used);
    }
}

fn icon(out: &mut String, p: &Placed) {
    let n = p.node;
    let (class, size) = if pictures::is_outline(n.icon) { ("tp-icon", OUTLINE) } else { ("tp-pic", ICON) };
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
        "<use class=\"{class}\" href=\"#{}\" x=\"{}\" y=\"{}\" width=\"{size}\" height=\"{size}\"/>",
        pictures::symbol(n.icon).0,
        p.x - size / 2,
        p.y + (ICON - size) / 2,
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
    lines(&mut out, &layout.root);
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
