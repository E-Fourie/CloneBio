//! Sequence logos and conservation from an alignment. Port of `main:app/js/core/logo.js`.
//!
//! Information content of a column is R = log2(s) - (H + e), where s is the alphabet size (4 or 20), H = -sum f log2 f over the
//! letters seen in the column, and e = (s - 1) / (2 ln2 n) is the small-sample correction for n sequences (Schneider TD,
//! Stephens RM (1990) Nucleic Acids Res 18:6097-6100; Schneider et al. 1986, J Mol Biol 188:415-431). Turn `correction` off for
//! R = log2(s) - H. A letter is drawn f x R tall. Gaps are left out of the frequencies, and a column that is mostly gaps is
//! scaled down by the share of rows that have a letter. R is never shown below 0. `identity` is the share of all rows (gaps
//! counted against) that carry the commonest letter.

use serde::Serialize;
use serde_json::{json, Value};

use crate::align::jsnum;

const LN2: f64 = std::f64::consts::LN_2;

/// The width used for placing text in a figure (`scene::text_width`): Helvetica metrics, bold a little wider, monospace 0.6 em.
pub(crate) fn text_width(s: &str, size: f64, font: &str, bold: bool) -> f64 { crate::scene::text_width(s, size, Some(font), bold) }

/// Which letters are counted and how big the alphabet is.
#[derive(Clone, Debug)]
pub struct ColumnOpts {
    /// Protein (20 letters) rather than DNA (4).
    pub protein: bool,
    /// Apply the small-sample correction (default true).
    pub correction: bool,
    /// The columns to take, `from..to` (default all). Whole numbers.
    pub from: Option<f64>,
    pub to: Option<f64>,
}

impl Default for ColumnOpts {
    fn default() -> Self { ColumnOpts { protein: false, correction: true, from: None, to: None } }
}

/// One letter in a column: its share and its height in bits.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Letter { pub ch: String, pub freq: f64, pub bits: f64 }

/// One column of the logo.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Column { pub column: usize, pub n: usize, pub bits: f64, pub identity: f64, pub letters: Vec<Letter> }

/// The information in each column of an alignment.
pub fn columns(rows: &[String], opts: &ColumnOpts) -> Result<Vec<Column>, String> {
    if rows.is_empty() { return Err("A logo needs an alignment with at least one sequence.".into()) }
    let grid_len = rows[0].chars().count();
    if grid_len == 0 || rows.iter().any(|r| r.chars().count() != grid_len) {
        return Err("The sequences are not an alignment (the rows differ in length).".into());
    }
    let len = grid_len as f64;
    let from = opts.from.unwrap_or(0.0);
    let to = opts.to.unwrap_or(len);
    if !(from >= 0.0 && to <= len && from < to) { return Err(format!("The columns to draw must lie inside the alignment (0 to {}).", grid_len)) }
    let s: f64 = if opts.protein { 20.0 } else { 4.0 };
    let valid = if opts.protein { "ACDEFGHIKLMNPQRSTVWY" } else { "ACGT" };
    let grid: Vec<Vec<char>> = rows.iter().map(|r| {
        let up = r.to_uppercase();
        up.chars().map(|c| if c == 'U' && !opts.protein { 'T' } else { c }).collect()
    }).collect();
    let mut out = Vec::new();
    let (from, to) = (from as usize, to as usize);
    for c in from..to {
        // counts in the order the letters are first seen: the entropy sum below is taken in that order
        let mut count: Vec<(char, usize)> = Vec::new();
        let (mut n, mut top) = (0usize, 0usize);
        for r in &grid {
            let Some(&ch) = r.get(c) else { continue };
            if valid.contains(ch) {
                let e = match count.iter_mut().find(|(k, _)| *k == ch) { Some(e) => e, None => { count.push((ch, 0)); count.last_mut().unwrap() } };
                e.1 += 1;
                n += 1;
                if e.1 > top { top = e.1 }
            }
        }
        if n == 0 { out.push(Column { column: c, n: 0, bits: 0.0, identity: 0.0, letters: vec![] }); continue }
        let mut h = 0.0;
        for (_, k) in &count { let f = *k as f64 / n as f64; h -= f * f.log2(); }
        let e = if opts.correction { (s - 1.0) / (2.0 * LN2 * n as f64) } else { 0.0 };
        let occupancy = n as f64 / grid.len() as f64;
        let bits = (s.log2() - (h + e)).max(0.0) * occupancy;
        let mut letters: Vec<Letter> = count.iter().map(|(ch, k)| Letter { ch: ch.to_string(), freq: *k as f64 / n as f64, bits: (*k as f64 / n as f64) * bits }).collect();
        letters.sort_by(|a, b| a.bits.partial_cmp(&b.bits).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.ch.cmp(&b.ch)));
        out.push(Column { column: c, n, bits, identity: top as f64 / grid.len() as f64, letters });
    }
    Ok(out)
}

/// The same figures as plain arrays.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Conservation { pub bits: Vec<f64>, pub identity: Vec<f64>, pub mean: f64 }

/// Bits and identity per column, and the mean bits.
pub fn conservation(rows: &[String], opts: &ColumnOpts) -> Result<Conservation, String> {
    let cols = columns(rows, opts)?;
    let bits: Vec<f64> = cols.iter().map(|c| c.bits).collect();
    let identity = cols.iter().map(|c| c.identity).collect();
    let mean = bits.iter().fold(0.0, |a, b| a + b) / bits.len() as f64;
    Ok(Conservation { bits, identity, mean })
}

/// Options of the drawn logo (see `columns` for the others).
#[derive(Clone, Debug)]
pub struct LogoOpts {
    pub cw: f64,
    pub bit_height: f64,
    pub margin: f64,
    pub title: String,
    pub columns: ColumnOpts,
}

impl Default for LogoOpts {
    fn default() -> Self { LogoOpts { cw: 18.0, bit_height: 40.0, margin: 30.0, title: "Sequence logo".into(), columns: ColumnOpts::default() } }
}

fn colour(protein: bool, ch: &str) -> &'static str {
    if !protein {
        match ch { "A" => "#2e8b57", "C" => "#2b6cb0", "G" => "#c77d0a", "T" | "U" => "#c0392b", _ => "#444444" }
    } else {
        match ch {
            "D" | "E" => "#c0392b", "K" | "R" | "H" => "#2b6cb0", "S" | "T" | "N" | "Q" | "C" | "Y" => "#2e8b57",
            "G" | "P" => "#444444", "A" | "V" | "L" | "I" | "M" | "F" | "W" => "#111111", _ => "#444444",
        }
    }
}

/// A figure for the scene module (SVG or PDF); letters are text. Returns the scene as JSON, the same shape the JS builds.
pub fn logo_scene(rows: &[String], opts: &LogoOpts) -> Result<Value, String> {
    let o = opts;
    let cols = columns(rows, &o.columns)?;
    let protein = o.columns.protein;
    let max_bits = (if protein { 20.0f64 } else { 4.0 }).log2();
    let top = o.margin;
    let plot_h = max_bits * o.bit_height;
    let base = top + plot_h;
    let width = o.margin * 2.0 + cols.len() as f64 * o.cw;
    let height = base + o.margin + 14.0;
    let mut items: Vec<Value> = Vec::new();
    let ink = "#222222";
    items.push(json!({ "t": "line", "x1": o.margin, "y1": top, "x2": o.margin, "y2": base, "stroke": ink, "sw": 1 }));
    items.push(json!({ "t": "line", "x1": o.margin, "y1": base, "x2": width - o.margin / 2.0, "y2": base, "stroke": ink, "sw": 1 }));
    let mut b = 0.0f64;
    while b <= max_bits + 1e-9 {
        items.push(json!({ "t": "line", "x1": o.margin - 4.0, "y1": base - b * o.bit_height, "x2": o.margin, "y2": base - b * o.bit_height, "stroke": ink, "sw": 1 }));
        items.push(json!({ "t": "text", "x": o.margin - 7.0, "y": base - b * o.bit_height + 4.0, "s": jsnum::to_string(b), "size": 10, "anchor": "end", "fill": ink, "font": "sans" }));
        b += 1.0;
    }
    items.push(json!({ "t": "text", "x": 10, "y": top + plot_h / 2.0, "s": "bits", "size": 11, "anchor": "middle", "fill": ink, "font": "sans", "rotate": -90 }));
    const CAP: f64 = 0.718; // cap height of the sans face, as a share of its size
    for (k, c) in cols.iter().enumerate() {
        let x = o.margin + k as f64 * o.cw + o.cw / 2.0;
        let mut y = base;
        for l in &c.letters {
            let h = l.bits * o.bit_height;
            if h >= 1.0 {
                let size = h / CAP;
                let w = text_width(&l.ch, size, "sans", true);
                let natural = if w != 0.0 { w } else { size * 0.6 };
                let title = format!("{}: {} bits in column {}", l.ch, jsnum::to_string(jsnum::round(l.bits * 1000.0) / 1000.0), c.column + 1);
                items.push(json!({ "t": "text", "x": x, "y": y, "s": l.ch, "size": size, "anchor": "middle", "fill": colour(protein, &l.ch), "font": "sans", "bold": true, "sx": (o.cw - 2.0) / natural, "title": title }));
            }
            y -= h;
        }
        if k == 0 || (c.column + 1) % 10 == 0 {
            items.push(json!({ "t": "text", "x": x, "y": base + 13.0, "s": (c.column + 1).to_string(), "size": 9, "anchor": "middle", "fill": ink, "font": "sans" }));
        }
    }
    Ok(json!({
        "width": width, "height": height, "title": o.title,
        "description": format!("A sequence logo of {} aligned sequences over {} columns. Each letter is as tall as the information it carries, in bits.", rows.len(), cols.len()),
        "items": items
    }))
}
