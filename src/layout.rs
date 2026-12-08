//! Left-to-right tree layout: every level is a column, siblings are stacked and
//! a parent stands level with the middle of its children. Each node takes only
//! the height its own text needs. A `grid` node packs many leaves into a few
//! columns instead of one tall one.

use crate::svg::text_rows;
use crate::tree::Node;

/// Width of a node: what its text may take.
pub const COLUMN: u32 = 168;
/// Room between two columns for the connecting lines.
pub const GAP: u32 = 72;
/// More leaves than this under one parent are packed into a grid.
pub const ROWS: usize = 8;
const GRID_COLUMNS: u32 = 3;
/// Space between the columns of a grid, so that long lines do not touch.
const GRID_GAP: u32 = 16;
const HALF_PICTURE: u32 = 26;
const MARGIN: u32 = 24;
/// Character width of the text on a line, which may need a wider gap.
const LINK_CHARACTER: u32 = 7;
/// Extra room before the router where the lines of other providers join.
const JOIN: u32 = 80;

pub struct Placed<'a> {
    pub node: &'a Node,
    /// Horizontal centre of the node.
    pub x: u32,
    /// Top of the node.
    pub y: u32,
    pub children: Vec<Placed<'a>>,
    /// Other providers of this node, in the column of its parent.
    pub feeds: Vec<Placed<'a>>,
}

pub struct Layout<'a> {
    pub root: Placed<'a>,
    pub width: u32,
    pub height: u32,
    /// Middle of the router picture, which the page keeps still when the tree changes.
    pub anchor_x: u32,
    pub anchor_y: u32,
}

/// Height of a node with its text and the space to the next one.
fn block(node: &Node) -> u32 {
    88 + 16 * (text_rows(node) - 1)
}

/// Distance from the column of a node to the column of its children. A fan of
/// many curves gets more room, or they run into one thick bundle.
fn gap(node: &Node) -> u32 {
    let fan = if node.grid { 0 } else { (8 * (node.children.len() as u32).saturating_sub(1)).min(64) };
    let text = node
        .children
        .iter()
        .flat_map(|c| c.link.lines().chain([c.side.as_str()]))
        .map(|l| l.chars().count() as u32 * LINK_CHARACTER)
        .max()
        .unwrap_or(0);
    let join = if node.children.iter().any(|c| !c.feeds.is_empty()) { JOIN } else { 0 };
    (GAP + fan).max(text) + join
}

/// Returns the placed subtree and the height it takes, starting at `top`.
fn walk<'a>(node: &'a Node, left: u32, top: u32, right: &mut u32) -> (Placed<'a>, u32) {
    let x = left + COLUMN / 2;
    *right = (*right).max(left + COLUMN);
    if node.children.is_empty() {
        return (Placed { node, x, y: top, children: Vec::new(), feeds: Vec::new() }, block(node));
    }
    let beside = left + COLUMN + gap(node);
    let mut children = Vec::with_capacity(node.children.len());
    let mut height = 0;
    if node.grid {
        let count = node.children.len() as u32;
        let columns = count.div_ceil(ROWS as u32).min(GRID_COLUMNS);
        let rows = count.div_ceil(columns);
        let row = node.children.iter().map(block).max().unwrap_or(0);
        for (i, child) in node.children.iter().enumerate() {
            // Down the first column, then the next: names stay in order.
            let (column, line) = (i as u32 / rows, i as u32 % rows);
            let x = beside + column * (COLUMN + GRID_GAP) + COLUMN / 2;
            *right = (*right).max(x + COLUMN / 2);
            children.push(Placed { node: child, x, y: top + line * row, children: Vec::new(), feeds: Vec::new() });
        }
        height = rows * row;
    } else {
        for child in &node.children {
            let (placed, h) = walk(child, beside, top + height, right);
            height += h;
            children.push(placed);
        }
    }
    let lowest = children.iter().map(|c| c.y).max().unwrap_or(top);
    let y = (children[0].y + lowest) / 2;
    let mut height = height.max(y - top + block(node));
    let mut below = y + block(node);
    for child in &mut children {
        for feed in &child.node.feeds {
            child.feeds.push(Placed { node: feed, x, y: below, children: Vec::new(), feeds: Vec::new() });
            below += block(feed);
            height = height.max(below - top);
        }
    }
    (Placed { node, x, y, children, feeds: Vec::new() }, height)
}

fn router<'a>(p: &'a Placed) -> Option<&'a Placed<'a>> {
    if p.node.id == "router" {
        return Some(p);
    }
    p.children.iter().find_map(router)
}

pub fn place(root: &Node) -> Layout<'_> {
    let mut right = 0;
    let (placed, height) = walk(root, MARGIN, MARGIN, &mut right);
    let centre = router(&placed).unwrap_or(&placed);
    let (anchor_x, anchor_y) = (centre.x, centre.y + HALF_PICTURE);
    Layout { root: placed, width: right + MARGIN, height: height + 2 * MARGIN, anchor_x, anchor_y }
}
