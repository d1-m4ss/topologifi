//! Traffic on a line: a pipe with small dots in it. Blue ones run to the device
//! (download), purple ones back from it (upload), through each other; the more
//! of one kind, the more of the dots have its colour. More traffic makes the pipe
//! wider and the dots faster.
//!
//! The dots run in lanes, each the line itself moved to a side. A stream of dots
//! is a dash pattern of zero-length dashes with round ends, and it moves by its offset.

use crate::traffic::Rate;
use std::fmt::Write;

/// Distance of two lanes, and the room beside the outer ones.
const SPREAD: usize = 2;
const WALL: usize = 2;
/// The dots of a stream repeat after this length, and so many are in it.
const PERIOD: usize = 160;
const DOTS: usize = 8;
/// No two dots of a stream are closer than this.
const APART: usize = 6;
/// Streams start apart from each other, or their first dots would form a row.
const PHASES: [usize; 3] = [0, 53, 107];

type Point = (f64, f64);

enum Step {
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
}

fn between(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn direction(a: Point, b: Point) -> Point {
    let length = (b.0 - a.0).hypot(b.1 - a.1).max(f64::EPSILON);
    ((b.0 - a.0) / length, (b.1 - a.1) / length)
}

fn moved(p: Point, by: Point) -> Point {
    (p.0 + by.0, p.1 + by.1)
}

/// How far the point moves where a line turns from `a` to `b` and its lane runs
/// `side` to the right of it.
fn turn(a: Point, b: Point, side: f64) -> Point {
    let straight = a.0 * b.0 + a.1 * b.1 > 0.99;
    let sum = if straight { a } else { (a.0 + b.0, a.1 + b.1) };
    (-sum.1 * side, sum.0 * side)
}

impl Step {
    fn end(&self) -> Point {
        match *self {
            Step::Line(p) | Step::Quad(_, p) | Step::Cubic(_, _, p) => p,
        }
    }

    /// The directions in which it starts and ends, coming from `at`.
    fn directions(&self, at: Point) -> (Point, Point) {
        match *self {
            Step::Line(p) => (direction(at, p), direction(at, p)),
            Step::Quad(c, p) => (direction(at, c), direction(c, p)),
            Step::Cubic(a, b, p) => (direction(at, a), direction(b, p)),
        }
    }
}

/// Reads one piece of line as svg.rs writes it: `M`, then `H`, `V`, `Q` and `C`.
fn read(d: &str) -> (Point, Vec<Step>) {
    let (mut start, mut at) = ((0.0, 0.0), (0.0, 0.0));
    let mut steps: Vec<Step> = Vec::new();
    // Where the last straight piece began: the next one may only make it longer.
    let mut began = None;
    let mut rest = d;
    while let Some(letter) = rest.chars().next() {
        let tail = &rest[1..];
        let end = tail.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(tail.len());
        let n: Vec<f64> = tail[..end].split_whitespace().filter_map(|n| n.parse().ok()).collect();
        rest = &tail[end..];
        let mut step = match (letter, n.as_slice()) {
            ('M', &[x, y]) => {
                start = (x, y);
                at = start;
                continue;
            }
            ('H', &[x]) => Step::Line((x, at.1)),
            ('V', &[y]) => Step::Line((at.0, y)),
            ('Q', &[a, b, x, y]) => Step::Quad((a, b), (x, y)),
            ('C', &[a, b, c, d, x, y]) => Step::Cubic((a, b), (c, d), (x, y)),
            _ => continue,
        };
        let end = step.end();
        if matches!(step, Step::Cubic(..)) && (end.0 == at.0 || end.1 == at.1) {
            step = Step::Line(end);
        }
        if matches!(step, Step::Line(_)) {
            if end == at {
                continue;
            }
            match began {
                Some(from) if direction(from, at) == direction(at, end) => {
                    steps.pop();
                }
                _ => began = Some(at),
            }
        } else {
            began = None;
        }
        at = end;
        steps.push(step);
    }
    (start, steps)
}

/// The same curve as two.
fn halves([p, a, b, q]: [Point; 4]) -> [[Point; 4]; 2] {
    let (first, top, last) = (between(p, a, 0.5), between(a, b, 0.5), between(b, q, 0.5));
    let (before, after) = (between(first, top, 0.5), between(top, last, 0.5));
    let middle = between(before, after, 0.5);
    [[p, first, before, middle], [middle, after, last, q]]
}

fn number(out: &mut String, n: f64) {
    let _ = write!(out, "{}", (n * 10.0).round() / 10.0);
}

fn points(out: &mut String, letter: char, points: &[Point]) {
    out.push(letter);
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        number(out, p.0);
        out.push(' ');
        number(out, p.1);
    }
}

/// The line moved `side` to the right of where it goes.
pub fn lane(d: &str, side: f64) -> String {
    let (start, steps) = read(d);
    let mut out = String::with_capacity(d.len() * 2);
    // Where every step starts, and at last the end; and how far that point moves.
    let mut stops = vec![start];
    stops.extend(steps.iter().map(Step::end));
    let ways: Vec<(Point, Point)> = steps.iter().zip(&stops).map(|(s, at)| s.directions(*at)).collect();
    let (Some(first), Some(last)) = (ways.first(), ways.last()) else {
        return out;
    };
    let shift = |i: usize| {
        let from = i.checked_sub(1).map_or(first.0, |before| ways[before].1);
        turn(from, ways.get(i).map_or(last.1, |w| w.0), side)
    };
    points(&mut out, 'M', &[moved(start, shift(0))]);
    for (i, step) in steps.iter().enumerate() {
        let (at, from) = (stops[i], moved(stops[i], shift(i)));
        let to = moved(step.end(), shift(i + 1));
        match *step {
            Step::Line(p) if p.1 == at.1 => {
                out.push('H');
                number(&mut out, to.0);
            }
            Step::Line(_) => {
                out.push('V');
                number(&mut out, to.1);
            }
            Step::Quad(c, _) => points(&mut out, 'Q', &[moved(c, turn(ways[i].0, ways[i].1, side)), to]),
            Step::Cubic(a, b, p) => {
                // In four pieces, each as much longer or shorter as its moved ends say.
                let length = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
                let mut start = from;
                for (n, [q, c, d, r]) in halves([at, a, b, p]).into_iter().flat_map(halves).enumerate() {
                    let way = direction(d, r);
                    let end = if n == 3 { to } else { moved(r, turn(way, way, side)) };
                    let scale = length(start, end) / length(q, r).max(f64::EPSILON);
                    let handle = |by: Point, near: Point, of: Point| moved(by, ((of.0 - near.0) * scale, (of.1 - near.1) * scale));
                    points(&mut out, 'C', &[handle(start, q, c), handle(end, r, d), end]);
                    start = end;
                }
            }
        }
    }
    out
}

/// One stream: the distances of its dots look random, but are always the same.
fn stream(seed: usize) -> String {
    let mut state = seed as u32 * 7_919 + 17;
    let random: Vec<usize> = (0..DOTS)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as usize % 100 + 1
        })
        .collect();
    let (sum, spare) = (random.iter().sum::<usize>(), PERIOD - DOTS * APART);
    let mut left = PERIOD;
    let mut out = String::with_capacity(DOTS * 5);
    for (i, r) in random.iter().enumerate() {
        let gap = if i + 1 == DOTS { left } else { APART + r * spare / sum };
        left -= gap;
        let _ = write!(out, "{}0 {gap}", if i > 0 { " " } else { "" });
    }
    out
}

/// Lanes of the pipe, and the seconds in which the dots move on by one period.
/// (All of them fit six seconds, so a film of the map can be a loop.)
fn size(rate: u64) -> (usize, u32) {
    match rate {
        0..100_000 => (3, 6),
        100_000..10_000_000 => (5, 3),
        _ => (7, 2),
    }
}

/// How many of the streams go up: the share of the upload, but there is always
/// enough of both kinds to see that the traffic goes both ways.
fn upwards(down: u64, up: u64, streams: usize) -> usize {
    let share = up as f64 / (down + up).max(1) as f64;
    let count = (share * streams as f64).round() as usize;
    let least = |rate: u64| if rate > 0 { streams.div_ceil(4) } else { 0 };
    count.clamp(least(up), streams - least(down))
}

/// The lane of a stream. Every third stream starts at the same place, and those must
/// not share a lane or fill a row of them: with three lanes each round begins one further.
fn place(stream: usize, lanes: usize) -> usize {
    let round = if lanes == PHASES.len() { stream / lanes } else { 0 };
    (stream + round) % lanes
}

/// Lines with traffic on them, and how much down and up.
pub type Moving = Vec<(String, Rate)>;

/// Draws the traffic along the lines out of one node. Where lines share a piece,
/// the one with the most traffic shows on it. `still`: nothing moves (a theme's CSS
/// cannot stop this kind of animation, so it is left out); the dots then show
/// only where the traffic goes and which way most of it.
pub fn draw(out: &mut String, mut moving: Moving, still: bool) {
    moving.sort_by_key(|(_, (down, up))| down + up);
    for (d, rate) in &moving {
        pipe(out, d, *rate, still);
    }
}

fn pipe(out: &mut String, d: &str, (down, up): Rate, still: bool) {
    let (lanes, seconds) = size(down + up);
    let widest = (lanes - 1) * SPREAD / 2;
    let _ = write!(out, "<path class=\"tp-flow\" d=\"{d}\" stroke-width=\"{}\"/><defs>", 2 * (widest + WALL));
    // Unlike any other in the picture.
    let id = out.len();
    for i in 0..lanes {
        let _ = write!(out, "<path id=\"tp-{id}-{i}\" d=\"{}\"/>", lane(d, (i * SPREAD) as f64 - widest as f64));
    }
    out.push_str("</defs>");
    let streams = 2 * lanes;
    let up = upwards(down, up, streams);
    for (class, sign, count, first) in [("tp-down", "-", streams - up, 0), ("tp-up", "", up, streams - up)] {
        for (group, phase) in PHASES.iter().enumerate().take(count) {
            let _ = write!(out, "<g class=\"tp-dots {class}\" stroke-dashoffset=\"{sign}{phase}\">");
            for i in (first + group..first + count).step_by(PHASES.len()) {
                let _ = write!(out, "<use href=\"#tp-{id}-{}\" stroke-dasharray=\"{}\"/>", place(i, lanes), stream(i));
            }
            if !still {
                let _ = write!(
                    out,
                    "<animate attributeName=\"stroke-dashoffset\" from=\"{sign}{phase}\" to=\"{sign}{}\" dur=\"{seconds}s\" repeatCount=\"indefinite\"/>",
                    phase + PERIOD
                );
            }
            out.push_str("</g>");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lane_runs_beside_the_line() {
        assert_eq!(lane("M0 10H100", 2.5), "M0 12.5H100");
        assert_eq!(lane("M0 10H100", -2.5), "M0 7.5H100");
        // Straight pieces become one, a level curve is straight too.
        assert_eq!(lane("M0 10H20C30 10 30 10 40 10H60", 2.5), "M0 12.5H60");
        // A turn gets narrower inside and wider outside.
        assert_eq!(lane("M0 10H86Q100 10 100 24V80", 2.5), "M0 12.5H86Q97.5 12.5 97.5 24V80");
        assert_eq!(lane("M0 10H86Q100 10 100 24V80", -2.5), "M0 7.5H86Q102.5 7.5 102.5 24V80");
    }

    #[test]
    fn the_lanes_of_a_curve_stay_apart() {
        let of = |side: f64| lane("M0 0C50 0 50 300 100 300", side);
        let (left, right) = (of(-2.5), of(2.5));
        let middle = |d: &str| -> Point {
            let n: Vec<f64> = d[1..].split(['C', ' ']).map(|n| n.parse().unwrap()).collect();
            (n[12], n[13])
        };
        let (a, b) = (middle(&left), middle(&right));
        assert!(((a.0 - b.0).hypot(a.1 - b.1) - 5.0).abs() < 0.2, "{left} {right}");
    }

    #[test]
    fn a_stream_is_as_long_as_its_period() {
        let all: Vec<String> = (0..30).map(stream).collect();
        for text in &all {
            let numbers: Vec<usize> = text.split(' ').map(|n| n.parse().unwrap()).collect();
            assert_eq!((numbers.len(), numbers.iter().sum::<usize>()), (2 * DOTS, PERIOD), "{text}");
            assert!(numbers.chunks(2).all(|n| n[0] == 0 && n[1] >= APART), "{text}");
        }
        assert_eq!(all.iter().collect::<std::collections::BTreeSet<_>>().len(), all.len());
    }

    #[test]
    fn streams_that_start_together_do_not_form_a_row() {
        for lanes in [1_000, 1_000_000, 100_000_000].map(|rate| size(rate).0) {
            let streams = 2 * lanes;
            for up in 0..=100 {
                let down = streams - upwards(100 - up, up, streams);
                for (first, end) in [(0, down), (down, streams)] {
                    for group in first..end.min(first + PHASES.len()) {
                        let mut used: Vec<usize> = (group..end).step_by(PHASES.len()).map(|i| place(i, lanes)).collect();
                        used.sort_unstable();
                        assert!(used.windows(2).all(|w| w[0] < w[1]), "{lanes} lanes, {down} down: one twice in {used:?}");
                        assert!(used.windows(3).all(|w| w[2] - w[0] > 2), "{lanes} lanes, {down} down: a row in {used:?}");
                    }
                }
            }
            assert!((0..lanes).all(|lane| (0..streams).filter(|&i| place(i, lanes) == lane).count() == 2));
        }
    }

    #[test]
    fn the_dots_follow_the_traffic() {
        assert_eq!((upwards(1_000, 0, 14), upwards(0, 1_000, 14)), (0, 14));
        // However little goes one way, it is to be seen.
        assert_eq!((upwards(1_000_000, 10, 14), upwards(10, 1_000_000, 14)), (4, 10));
        assert_eq!(upwards(5_000, 5_000, 14), 7);
        assert!([1_000, 1_000_000, u64::MAX].map(size).windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 > w[1].1));
        let count = |rate, still| {
            let mut out = String::new();
            draw(&mut out, vec![("M0 10H100".into(), rate)], still);
            (out.matches("tp-down").count(), out.matches("tp-up").count(), out.matches("<animate").count())
        };
        assert_eq!(count((20_000_000, 100_000), false), (3, 3, 6));
        assert_eq!(count((20_000_000, 0), false), (3, 0, 3));
        assert_eq!(count((0, 20_000_000), true), (0, 3, 0));
    }
}
