//! Layout helpers shared by the views and the figures: lanes, spreading labels apart, tick steps, primer room, part overlaps.
//! Port of `main:app/js/core/layout.js`. Pure functions. Positions are `f64` because the JS takes any number (a label's room along a map is fractional).

use crate::scene::{JsMath, js_max, js_min, js_sort};
use serde::{Deserialize, Serialize};

/// A stretch along the sequence, `from` to `to` (0-based, half-open); `from > to` runs over the origin of a circular sequence.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

/// One thing that needs a lane: the stretches it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneItem {
    pub parts: Vec<Span>,
}

/// Splits a range into plain intervals; one that runs over the origin gives two.
pub fn intervals(r: Span, n: f64) -> Vec<[f64; 2]> {
    if r.from > r.to { vec![[r.from, n], [0.0, r.to]] } else { vec![[r.from, r.to]] }
}

/// Gives each item a lane (0, 1, 2 ...) so that items sharing a lane never overlap. Earlier-starting and longer items get the lower lanes.
/// Returns the lane numbers in the order the items were given.
pub fn assign_lanes(items: &[LaneItem], n: f64) -> Vec<usize> {
    #[derive(Clone)]
    struct O { i: usize, start: f64, len: f64 }
    let mut order: Vec<O> = items.iter().enumerate().map(|(i, it)| O {
        i,
        start: js_min(&it.parts.iter().map(|p| p.from).collect::<Vec<_>>()),
        len: it.parts.iter().map(|p| (p.to - p.from).abs()).sum(),
    }).collect();
    // `a.start - b.start || b.len - a.len`: zero and NaN both fall through to the length
    js_sort(&mut order, |a, b| { let d = a.start - b.start; if d != 0.0 && !d.is_nan() { d } else { b.len - a.len } });
    let mut lanes: Vec<Vec<[f64; 2]>> = vec![];
    let mut out = vec![0usize; items.len()];
    for o in &order {
        let iv: Vec<[f64; 2]> = items[o.i].parts.iter().flat_map(|p| intervals(*p, n)).collect();
        let mut k = 0;
        while k < lanes.len() {
            if !iv.iter().any(|a| lanes[k].iter().any(|b| a[0] < b[1] && b[0] < a[1])) { break }
            k += 1;
        }
        if k == lanes.len() { lanes.push(vec![]) }
        lanes[k].extend(iv);
        out[o.i] = k;
    }
    out
}

/// Moves angles (radians, on a circle) apart until neighbours are at least `min_gap` apart, where the room allows. Order around the circle
/// is kept. Returns new angles in the input order.
pub fn spread_angles(angles: &[f64], min_gap: f64) -> Vec<f64> {
    let n = angles.len();
    if n < 2 { return angles.to_vec() }
    let tau = std::f64::consts::PI * 2.0;
    let mut idx: Vec<usize> = (0..n).collect();
    js_sort(&mut idx, |p, q| angles[*p] - angles[*q]);
    let mut pos: Vec<f64> = idx.iter().map(|i| angles[*i]).collect();
    if n as f64 * min_gap >= tau {
        for k in 0..n { pos[k] = pos[0] + (k as f64 * tau) / n as f64 }
    } else {
        for _ in 0..200 {
            let mut moved = false;
            for k in 0..n {
                let next = (k + 1) % n;
                let gap = if k == n - 1 { pos[next] + tau - pos[k] } else { pos[next] - pos[k] };
                if gap < min_gap - 1e-9 {
                    let push = (min_gap - gap) / 2.0;
                    pos[k] -= push;
                    pos[next] += push;
                    moved = true;
                }
            }
            if !moved { break }
        }
    }
    let mut out = vec![0.0; n];
    for (k, orig) in idx.iter().enumerate() { out[*orig] = pos[k] }
    out
}

/// Same for positions on a line: keeps at least `min_gap` between neighbours, within `[lo, hi]`.
pub fn spread_line(values: &[f64], min_gap: f64, lo: f64, hi: f64) -> Vec<f64> {
    let n = values.len();
    let mut idx: Vec<usize> = (0..n).collect();
    js_sort(&mut idx, |a, b| values[*a] - values[*b]);
    let mut pos: Vec<f64> = idx.iter().map(|i| values[*i]).collect();
    for _ in 0..200 {
        let mut moved = false;
        for k in 0..n.saturating_sub(1) {
            let gap = pos[k + 1] - pos[k];
            if gap < min_gap - 1e-9 {
                let push = (min_gap - gap) / 2.0;
                pos[k] -= push;
                pos[k + 1] += push;
                moved = true;
            }
        }
        if n > 0 && pos[0] < lo { let d = lo - pos[0]; for p in pos.iter_mut() { *p += d } moved = true; }
        if n > 0 && pos[n - 1] > hi { let d = pos[n - 1] - hi; for p in pos.iter_mut() { *p -= d } moved = true; }
        if !moved { break }
    }
    let mut out = vec![0.0; n];
    for (k, orig) in idx.iter().enumerate() { out[*orig] = pos[k] }
    out
}

/// A round tick spacing that gives roughly `target` ticks across `n` bases (10 when `target` is 0 or not given).
pub fn tick_step(n: f64, target: Option<f64>) -> f64 {
    let t = match target { Some(t) if t != 0.0 && !t.is_nan() => t, _ => 10.0 };
    let raw = n / t;
    let pow = 10f64.js_pow(js_max(&[raw, 1.0]).js_log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if m * pow >= raw { return js_max(&[1.0, m * pow]) }
    }
    pow * 10.0
}

/// A position range as a person reads it, 1-based: "101..250", or "2601..3000, 1..50" over the origin (`coords.toUiText`).
pub fn range_text(from: i64, to: i64, n: i64) -> String {
    if from == to { return format!("between {} and {}", from, from + 1) }
    if from > to { format!("{}..{}, 1..{}", from + 1, n, to) } else { format!("{}..{}", from + 1, to) }
}

/// Several ranges as text, joined with ", ".
pub fn locations_text(locs: &[(i64, i64)], n: i64) -> String {
    locs.iter().map(|(f, t)| range_text(*f, *t, n)).collect::<Vec<_>>().join(", ")
}

/// Stack labels in a column: each wants to sit at `wanted[i]` (a height), none may sit closer than `gap` to the next, and the order is kept.
/// Labels that crowd each other are moved together as a block about their own wishes, so nothing overlaps and each label strays as little as it
/// must. Returns the heights in the order given.
pub fn pack_column(wanted: &[f64], gap: f64) -> Vec<f64> {
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    js_sort(&mut order, |a, b| { let d = wanted[*a] - wanted[*b]; if d != 0.0 && !d.is_nan() { d } else { *a as f64 - *b as f64 } });
    struct Block { first: usize, count: usize, top: f64 }
    let mut blocks: Vec<Block> = vec![];
    for (k, idx) in order.iter().enumerate() {
        blocks.push(Block { first: k, count: 1, top: wanted[*idx] });
        while blocks.len() > 1 {
            let (a, b) = (&blocks[blocks.len() - 2], &blocks[blocks.len() - 1]);
            if a.top + a.count as f64 * gap <= b.top + 1e-9 { break }
            // merge b into a: their wishes, each less its place in the run, are averaged
            let mut sum = 0.0;
            for j in a.first..b.first + b.count { sum += wanted[order[j]] - (j - a.first) as f64 * gap }
            let count = a.count + b.count;
            let top = sum / count as f64;
            blocks.pop();
            let last = blocks.len() - 1;
            blocks[last].count = count;
            blocks[last].top = top;
        }
    }
    let mut out = vec![0.0; wanted.len()];
    for b in &blocks { for j in 0..b.count { out[order[b.first + j]] = b.top + j as f64 * gap } }
    out
}

/// How a primer sits: forward or reverse, how many bases of its site's 5' side do not pair, how many unpaired bases hang off its 5' end, and
/// how many bases past the 3' end the arrowhead and name take.
#[derive(Debug, Clone, Copy)]
pub struct PrimerRoom {
    pub fwd: bool,
    pub trim: f64,
    pub tail: f64,
    pub label: f64,
}

/// The room a primer takes along the sequence, as plain stretches that do not wrap: its own bases, a 5' tail beyond them, and `label` bases
/// for the arrowhead and name past the 3' end. On a circular sequence a tail or a name that reaches past one end carries on at the other, so it
/// is split there; on a linear one it stops at the end.
pub fn primer_spans(locations: &[Span], n: f64, circular: bool, o: PrimerRoom) -> Vec<Span> {
    let mut out = vec![];
    for l in locations {
        let own = if l.from <= l.to { l.to - l.from } else { n - l.from + l.to };
        let start = if o.fwd { l.from + o.trim - o.tail } else { l.from - o.label };
        let len = js_min(&[n, own - o.trim + o.tail + o.label]);
        if !circular {
            let a = js_max(&[0.0, start]);
            let b = js_min(&[n, start + len]);
            if b > a { out.push(Span { from: a, to: b }) }
            continue;
        }
        let a = ((start % n) + n) % n;
        if a + len <= n { out.push(Span { from: a, to: a + len }) } else {
            out.push(Span { from: a, to: n });
            out.push(Span { from: 0.0, to: a + len - n });
        }
    }
    out
}

/// The first pair of parts of an annotation that share bases; see `parts_overlap`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Overlap {
    pub a: usize,
    pub b: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
    #[serde(rename = "endAtMost", skip_serializing_if = "Option::is_none")]
    pub end_at_most: Option<f64>,
}

/// The parts of one annotation may not share bases. `parts` are as typed in the annotation window: `from` and `to` counting from 1, both ends
/// included, with `from > to` for a part that runs over the end of a circular sequence and carries on from the start. Returns `None` when no
/// two parts overlap; otherwise the first pair that do and, when one part simply runs on into the other's start, which part and the last
/// position it can end at.
pub fn parts_overlap(parts: &[Span], n: f64) -> Option<Overlap> {
    let spans = |g: &Span| -> Vec<[f64; 2]> { if g.from <= g.to { vec![[g.from, g.to]] } else { vec![[g.from, n], [1.0, g.to]] } };
    let covers = |g: &Span, pos: f64| spans(g).iter().any(|[x, y]| pos >= *x && pos <= *y);
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (a, b) = (&parts[i], &parts[j]);
            if !spans(a).iter().any(|[a1, a2]| spans(b).iter().any(|[b1, b2]| a1 <= b2 && b1 <= a2)) { continue }
            let mut found = Overlap { a: i, b: j, part: None, end_at_most: None };
            // `x - 1 || n`: when the part before is zero, the end is the last base
            let before = |x: f64| { let v = x - 1.0; if v == 0.0 || v.is_nan() { n } else { v } };
            if covers(a, b.from) && !covers(b, a.from) { found.part = Some(i); found.end_at_most = Some(before(b.from)) }
            else if covers(b, a.from) && !covers(a, b.from) { found.part = Some(j); found.end_at_most = Some(before(a.from)) }
            return Some(found);
        }
    }
    None
}
