//! Left-to-right tree layout: every level is a column, siblings are stacked and
//! a parent stands level with the middle of its children. Each node takes only
//! the height its own text needs. A `grid` node packs many leaves into a few
//! columns instead of one tall one. For a wide, not so tall screen the same tree
//! can grow downwards: every level a row, siblings side by side.

use crate::svg::{text_rows, ICON};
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
    /// The tree grows downwards, not to the right.
    pub down: bool,
    /// Nothing moves in the picture.
    pub still: bool,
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

/// Width of a node going down: its column and the space beside it.
pub const CELL: u32 = COLUMN + GRID_GAP;
/// Between a row of a grid and the next, going down.
const GRID_ROW: u32 = 20;
/// Space for the fold button, the curves and the end of the line going down.
const RISE: u32 = 110;
/// A straight piece of line before a node, and per line of text beside it.
pub const STRAIGHT: u32 = 12;
/// What the fold button of a node going down takes below its text.
const FOLD_ROOM: u32 = 32;

/// Height of a node going down: its picture and the text below it.
pub fn tall(node: &Node) -> u32 {
    ICON + 22 + 16 * (text_rows(node) - 1)
}

/// Text beside a line going down starts this far from it, clear of the traffic.
pub const BESIDE: u32 = 12;

/// Lines of text along the link to a node.
pub fn link_rows(node: &Node) -> u32 {
    (node.link.lines().count() + usize::from(!node.side.is_empty())) as u32
}

/// Distance from the text of a node to the row of its children.
fn rise(node: &Node) -> u32 {
    let rows = node.children.iter().map(link_rows).max().unwrap_or(0);
    let join = if node.children.iter().any(|c| !c.feeds.is_empty()) { JOIN + 10 } else { 0 };
    RISE + 16 * rows + join
}

/// A grid going down: this many nodes in a row.
fn grid_width(count: u32) -> u32 {
    (f64::from(count) * 2.0).sqrt().ceil().clamp(3.0, 6.0) as u32
}

/// The tree grows downwards: a level is a row, siblings stand side by side and
/// a parent is level with the middle of its children. Returns the subtree and
/// the width it takes, starting at `left`.
fn walk_down<'a>(node: &'a Node, left: u32, top: u32, bottom: &mut u32) -> (Placed<'a>, u32) {
    // A folded node has its button below the text.
    *bottom = (*bottom).max(top + tall(node) + if node.folded { FOLD_ROOM } else { 0 });
    let alone = |x| Placed { node, x, y: top, children: Vec::new(), feeds: Vec::new() };
    if node.children.is_empty() {
        return (alone(left + CELL / 2), CELL);
    }
    // The other providers of a child stand in this row and may need more text.
    let text = node.children.iter().flat_map(|c| &c.feeds).map(tall).fold(tall(node), u32::max);
    let below = top + text + rise(node);
    let mut children = Vec::with_capacity(node.children.len());
    let mut width = 0;
    let x = if node.grid {
        let count = node.children.len() as u32;
        let columns = grid_width(count);
        let row = node.children.iter().map(tall).max().unwrap_or(0) + GRID_ROW;
        for (i, child) in node.children.iter().enumerate() {
            let (line, column) = (i as u32 / columns, i as u32 % columns);
            let at = left + column * CELL + CELL / 2;
            let y = below + line * row;
            *bottom = (*bottom).max(y + tall(child));
            children.push(Placed { node: child, x: at, y, children: Vec::new(), feeds: Vec::new() });
        }
        width = count.min(columns) * CELL;
        let used = children.len().min(columns as usize);
        (children[0].x + children[used - 1].x) / 2
    } else {
        for child in &node.children {
            let (placed, w) = walk_down(child, left + width, below, bottom);
            width += w;
            children.push(placed);
        }
        (children[0].x + children[children.len() - 1].x) / 2
    };
    // Other providers stand to the right of this one, in its row.
    let mut beside = x;
    for child in &mut children {
        for feed in &child.node.feeds {
            beside += CELL;
            child.feeds.push(Placed { node: feed, x: beside, y: top, children: Vec::new(), feeds: Vec::new() });
        }
    }
    // The text beside the line of a child starts right of the line and must fit too.
    let text = |c: &Placed| {
        let longest = c.node.link.lines().chain([c.node.side.as_str()]).map(|l| l.chars().count() as u32).max().unwrap_or(0);
        if longest == 0 { 0 } else { (c.x + BESIDE + longest * LINK_CHARACTER).saturating_sub(left) }
    };
    let room = children.iter().map(text).max().unwrap_or(0);
    (Placed { node, x, y: top, children, feeds: Vec::new() }, width.max(beside + CELL / 2 - left).max(room))
}

pub fn place(root: &Node) -> Layout<'_> {
    place_as(root, false)
}

/// `down`: the tree grows downwards instead of to the right.
pub fn place_as(root: &Node, down: bool) -> Layout<'_> {
    let (placed, width, height) = if down {
        let mut bottom = 0;
        let (placed, width) = walk_down(root, MARGIN, MARGIN, &mut bottom);
        (placed, width, bottom - MARGIN)
    } else {
        let mut right = 0;
        let (placed, height) = walk(root, MARGIN, MARGIN, &mut right);
        (placed, right - MARGIN, height)
    };
    let centre = router(&placed).unwrap_or(&placed);
    let (anchor_x, anchor_y) = (centre.x, centre.y + HALF_PICTURE);
    Layout { root: placed, width: width + 2 * MARGIN, height: height + 2 * MARGIN, anchor_x, anchor_y, down, still: false }
}
