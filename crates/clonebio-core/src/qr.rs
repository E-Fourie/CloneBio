//! QR Code encoder for the labels of tubes and plates: byte mode, versions 1 to 10, error correction levels L, M, Q and H.
//! Port of `main:app/js/core/qr.js`, written from the symbology specification (ISO/IEC 18004): Reed-Solomon over GF(256) with the polynomial 0x11D,
//! the block structure of table 9, the format and version information with their BCH codes, the eight masks and the four penalty rules.
//! The matrices are bit-for-bit the ones the JS makes.

use crate::scene::js_num;
use serde::Serialize;

pub const MAX_VERSION: usize = 10;

/// Table 9 of ISO/IEC 18004 for one version and level: the error correction codewords of every block, and the block groups as
/// `(blocks, data codewords per block)`.
pub struct Blocks {
    pub ec_len: usize,
    pub groups: Vec<(usize, usize)>,
}

fn level_index(ecc: &str) -> Option<usize> {
    match ecc { "L" => Some(0), "M" => Some(1), "Q" => Some(2), "H" => Some(3), _ => None }
}

/// `TABLE[version][level]` as in the JS: `[ec per block, [blocks, data per block], ...]`.
pub fn table(version: usize, ecc: &str) -> Vec<Vec<usize>> {
    const T: [[&[&[usize]]; 4]; 10] = [
        [&[&[7], &[1, 19]], &[&[10], &[1, 16]], &[&[13], &[1, 13]], &[&[17], &[1, 9]]],
        [&[&[10], &[1, 34]], &[&[16], &[1, 28]], &[&[22], &[1, 22]], &[&[28], &[1, 16]]],
        [&[&[15], &[1, 55]], &[&[26], &[1, 44]], &[&[18], &[2, 17]], &[&[22], &[2, 13]]],
        [&[&[20], &[1, 80]], &[&[18], &[2, 32]], &[&[26], &[2, 24]], &[&[16], &[4, 9]]],
        [&[&[26], &[1, 108]], &[&[24], &[2, 43]], &[&[18], &[2, 15], &[2, 16]], &[&[22], &[2, 11], &[2, 12]]],
        [&[&[18], &[2, 68]], &[&[16], &[4, 27]], &[&[24], &[4, 19]], &[&[28], &[4, 15]]],
        [&[&[20], &[2, 78]], &[&[18], &[4, 31]], &[&[18], &[2, 14], &[4, 15]], &[&[26], &[4, 13], &[1, 14]]],
        [&[&[24], &[2, 97]], &[&[22], &[2, 38], &[2, 39]], &[&[22], &[4, 18], &[2, 19]], &[&[26], &[4, 14], &[2, 15]]],
        [&[&[30], &[2, 116]], &[&[22], &[3, 36], &[2, 37]], &[&[20], &[4, 16], &[4, 17]], &[&[24], &[4, 12], &[4, 13]]],
        [&[&[18], &[2, 68], &[2, 69]], &[&[26], &[4, 43], &[1, 44]], &[&[24], &[6, 19], &[2, 20]], &[&[28], &[6, 15], &[2, 16]]],
    ];
    T[version - 1][level_index(ecc).unwrap()].iter().map(|r| r.to_vec()).collect()
}

fn blocks_of(v: usize, ecc: &str) -> Blocks {
    let t = table(v, ecc);
    Blocks { ec_len: t[0][0], groups: t[1..].iter().map(|g| (g[0], g[1])).collect() }
}

/// The two bits that name the level in the format information.
fn ecc_bits(ecc: &str) -> u32 { match ecc { "L" => 1, "M" => 0, "Q" => 3, "H" => 2, _ => 0 } }

/// Alignment pattern centres per version.
pub fn align(version: usize) -> Vec<usize> {
    match version { 1 => vec![], 2 => vec![6, 18], 3 => vec![6, 22], 4 => vec![6, 26], 5 => vec![6, 30], 6 => vec![6, 34], 7 => vec![6, 22, 38], 8 => vec![6, 24, 42], 9 => vec![6, 26, 46], _ => vec![6, 28, 50] }
}

fn size_of(v: usize) -> usize { 17 + 4 * v }

/// The data codewords of a version at a level.
pub fn data_codewords(v: usize, ecc: &str) -> usize { blocks_of(v, ecc).groups.iter().map(|g| g.0 * g.1).sum() }

/// The codewords a symbol of this version holds, from its geometry (not from the table).
pub fn total_codewords(v: usize) -> usize {
    let a = (v / 7 + 2) as i64;
    let v = v as i64;
    let mut n = (16 * v + 128) * v + 64;
    if v >= 2 { n -= (25 * a - 10) * a - 55 }
    if v >= 7 { n -= 36 }
    (n / 8) as usize
}

/// Bytes of text that fit in byte mode: 4 bits of mode, 8 or 16 of count, then 8 per byte.
pub fn capacity(v: usize, ecc: &str) -> usize {
    let bits = data_codewords(v, ecc) as i64 * 8 - 4 - if v <= 9 { 8 } else { 16 };
    (bits.div_euclid(8)) as usize
}

// ── Reed-Solomon over GF(256), polynomial x^8 + x^4 + x^3 + x^2 + 1 ──

struct Gf { exp: [u8; 512], log: [u8; 256] }

fn gf() -> Gf {
    let mut g = Gf { exp: [0; 512], log: [0; 256] };
    let mut x: u32 = 1;
    for i in 0..255 {
        g.exp[i] = x as u8;
        g.log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 { x ^= 0x11d }
    }
    for i in 255..512 { g.exp[i] = g.exp[i - 255] }
    g
}

fn gmul(g: &Gf, a: u8, b: u8) -> u8 { if a == 0 || b == 0 { 0 } else { g.exp[g.log[a as usize] as usize + g.log[b as usize] as usize] } }

/// The generator polynomial of the given degree, highest power first without the leading 1.
fn generator(g: &Gf, degree: usize) -> Vec<u8> {
    let mut p = vec![1u8];
    for i in 0..degree {
        let mut next = vec![0u8; p.len() + 1];
        for j in 0..p.len() {
            next[j] ^= p[j];
            next[j + 1] ^= gmul(g, p[j], g.exp[i]);
        }
        p = next;
    }
    p[1..].to_vec()
}

/// The error correction codewords of one block of data codewords.
pub fn rs_remainder(data: &[u8], ecc_length: usize) -> Vec<u8> {
    let g = gf();
    let gen = generator(&g, ecc_length);
    let mut rem = vec![0u8; ecc_length];
    for d in data {
        let first = if rem.is_empty() { 0 } else { rem.remove(0) };
        let f = d ^ first;
        rem.push(0);
        if f != 0 { for j in 0..ecc_length { rem[j] ^= gmul(&g, gen[j], f) } }
    }
    rem
}

// ── format and version information ──

/// 15 bits: 5 data bits (level, mask) and 10 of BCH(15,5) with the generator 0x537, XOR 0x5412.
pub fn format_bits(ecc: &str, mask: u32) -> u32 {
    let data = (ecc_bits(ecc) << 3) | mask;
    let mut rem = data;
    for _ in 0..10 { rem = (rem << 1) ^ ((rem >> 9) * 0x537) }
    ((data << 10) | (rem & 0x3ff)) ^ 0x5412
}

/// 18 bits for versions 7 and up: 6 bits of version and 12 of BCH(18,6) with the generator 0x1F25.
pub fn version_bits(v: u32) -> u32 {
    let mut rem = v;
    for _ in 0..12 { rem = (rem << 1) ^ ((rem >> 11) * 0x1f25) }
    (v << 12) | (rem & 0xfff)
}

// ── the matrix ──

struct Base { size: usize, modules: Vec<Vec<u8>>, fnm: Vec<Vec<bool>> }

fn empty_matrix(version: usize) -> Base {
    let size = size_of(version);
    let mut modules = vec![vec![0u8; size]; size];
    let mut fnm = vec![vec![false; size]; size];
    let set = |m: &mut Vec<Vec<u8>>, f: &mut Vec<Vec<bool>>, r: usize, c: usize, dark: u8| { m[r][c] = dark; f[r][c] = true };
    for i in 0..size {
        set(&mut modules, &mut fnm, 6, i, if i % 2 == 0 { 1 } else { 0 });
        set(&mut modules, &mut fnm, i, 6, if i % 2 == 0 { 1 } else { 0 });
    }
    for (r0, c0) in [(0i64, 0i64), (0, size as i64 - 7), (size as i64 - 7, 0)] {
        for dr in -1i64..=7 {
            for dc in -1i64..=7 {
                let (r, c) = (r0 + dr, c0 + dc);
                if r < 0 || c < 0 || r >= size as i64 || c >= size as i64 { continue }
                let ring = (dr - 3).abs().max((dc - 3).abs());
                set(&mut modules, &mut fnm, r as usize, c as usize, if ring == 4 || ring == 2 { 0 } else { 1 });
            }
        }
    }
    let pos = align(version);
    for i in 0..pos.len() {
        for j in 0..pos.len() {
            if (i == 0 && j == 0) || (i == 0 && j == pos.len() - 1) || (i == pos.len() - 1 && j == 0) { continue }
            for dr in -2i64..=2 {
                for dc in -2i64..=2 {
                    set(&mut modules, &mut fnm, (pos[i] as i64 + dr) as usize, (pos[j] as i64 + dc) as usize, if dr.abs().max(dc.abs()) == 1 { 0 } else { 1 });
                }
            }
        }
    }
    for i in 0..9 { if i != 6 { fnm[8][i] = true; fnm[i][8] = true } }
    for i in 0..8 { fnm[8][size - 1 - i] = true; fnm[size - 1 - i][8] = true }
    set(&mut modules, &mut fnm, size - 8, 8, 1);
    if version >= 7 { for i in 0..6 { for j in 0..3 { fnm[i][size - 11 + j] = true; fnm[size - 11 + j][i] = true } } }
    Base { size, modules, fnm }
}

fn bit(x: u32, i: usize) -> u8 { ((x >> i) & 1) as u8 }

fn draw_format(modules: &mut Vec<Vec<u8>>, size: usize, ecc: &str, mask: u32) {
    let f = format_bits(ecc, mask);
    for i in 0..=5 { modules[i][8] = bit(f, i) }
    modules[7][8] = bit(f, 6);
    modules[8][8] = bit(f, 7);
    modules[8][7] = bit(f, 8);
    for i in 9..15 { modules[8][14 - i] = bit(f, i) }
    for i in 0..8 { modules[8][size - 1 - i] = bit(f, i) }
    for i in 8..15 { modules[size - 15 + i][8] = bit(f, i) }
    modules[size - 8][8] = 1;
}

fn draw_version(modules: &mut Vec<Vec<u8>>, size: usize, version: usize) {
    if version < 7 { return }
    let v = version_bits(version as u32);
    for i in 0..18 {
        let b = bit(v, i);
        let (a, c) = (size - 11 + (i % 3), i / 3);
        modules[c][a] = b;
        modules[a][c] = b;
    }
}

/// The data modules in the zigzag order of the specification, two columns at a time from the right, skipping the timing column.
fn data_positions(size: usize, fnm: &[Vec<bool>]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut upward = true;
    let mut right = size as i64 - 1;
    while right >= 1 {
        if right == 6 { right = 5 }
        for k in 0..size {
            let r = if upward { size - 1 - k } else { k };
            for dc in 0..2 {
                let c = (right - dc) as usize;
                if !fnm[r][c] { out.push((r, c)) }
            }
        }
        upward = !upward;
        right -= 2;
    }
    out
}

/// Does mask number `mask` (0 to 7) flip the module at row `r`, column `c`?
pub fn mask_applies(mask: usize, r: usize, c: usize) -> bool {
    match mask {
        0 => (r + c).is_multiple_of(2),
        1 => r.is_multiple_of(2),
        2 => c.is_multiple_of(3),
        3 => (r + c).is_multiple_of(3),
        4 => (r / 2 + c / 3).is_multiple_of(2),
        5 => (r * c) % 2 + (r * c) % 3 == 0,
        6 => ((r * c) % 2 + (r * c) % 3).is_multiple_of(2),
        _ => (((r + c) % 2) + ((r * c) % 3)).is_multiple_of(2),
    }
}

/// The four penalty rules used to choose a mask (ISO/IEC 18004, section 7.8.3).
pub fn penalty(m: &[Vec<u8>]) -> u32 {
    let size = m.len();
    let mut p: u32 = 0;
    for a in 0..size {
        for horizontal in [true, false] {
            let get = |i: usize| if horizontal { m[a][i] } else { m[i][a] };
            let mut run = 1;
            for i in 1..=size {
                if i < size && get(i) == get(i - 1) { run += 1 } else {
                    if run >= 5 { p += 3 + (run - 5) as u32 }
                    run = 1;
                }
            }
        }
    }
    for r in 0..size.saturating_sub(1) {
        for c in 0..size.saturating_sub(1) {
            if m[r][c] == m[r][c + 1] && m[r][c] == m[r + 1][c] && m[r][c] == m[r + 1][c + 1] { p += 3 }
        }
    }
    const P1: [u8; 11] = [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0];
    const P2: [u8; 11] = [0, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1];
    for a in 0..size {
        let mut i = 0;
        while i + 11 <= size {
            let (mut h1, mut h2, mut v1, mut v2) = (true, true, true, true);
            for k in 0..11 {
                if m[a][i + k] != P1[k] { h1 = false }
                if m[a][i + k] != P2[k] { h2 = false }
                if m[i + k][a] != P1[k] { v1 = false }
                if m[i + k][a] != P2[k] { v2 = false }
            }
            p += 40 * (h1 as u32 + h2 as u32 + v1 as u32 + v2 as u32);
            i += 1;
        }
    }
    let dark: usize = m.iter().map(|r| r.iter().map(|x| *x as usize).sum::<usize>()).sum();
    p += 10 * ((dark as i64 * 20 - (size * size) as i64 * 10).unsigned_abs() as usize / (size * size)) as u32;
    p
}

/// The data codewords of a byte-mode message: mode 0100, the count, the bytes, the terminator, padding to the byte and the pad codewords 0xEC 0x11.
pub fn data_stream(bytes: &[u8], version: usize, ecc: &str) -> Vec<u8> {
    let mut bits: Vec<u8> = vec![];
    let mut put = |v: u32, n: usize| { for i in (0..n).rev() { bits.push(((v >> i) & 1) as u8) } };
    put(4, 4);
    put(bytes.len() as u32, if version <= 9 { 8 } else { 16 });
    for b in bytes { put(*b as u32, 8) }
    let cap = data_codewords(version, ecc) * 8;
    let term = 4.min(cap.saturating_sub(bits.len()));
    for _ in 0..term { bits.push(0) }
    while !bits.len().is_multiple_of(8) { bits.push(0) }
    let mut out: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0u8, |b, x| (b << 1) | x)).collect();
    let mut pad = 0xecu8;
    while out.len() < cap / 8 { out.push(pad); pad ^= 0xec ^ 0x11 }
    out
}

/// The data codewords split into blocks, a Reed-Solomon block for each, and everything interleaved.
pub fn interleave(data: &[u8], version: usize, ecc: &str) -> Vec<u8> {
    let Blocks { ec_len, groups } = blocks_of(version, ecc);
    let mut blocks: Vec<&[u8]> = vec![];
    let mut at = 0;
    for (count, len) in groups { for _ in 0..count { blocks.push(&data[at.min(data.len())..(at + len).min(data.len())]); at += len } }
    let ecs: Vec<Vec<u8>> = blocks.iter().map(|b| rs_remainder(b, ec_len)).collect();
    let mut out = vec![];
    let longest = blocks.iter().map(|b| b.len()).max().unwrap_or(0);
    for i in 0..longest { for b in &blocks { if i < b.len() { out.push(b[i]) } } }
    for i in 0..ec_len { for e in &ecs { out.push(e[i]) } }
    out
}

/// A finished symbol: version, side in modules, level, the mask chosen, and the modules (`modules[row][col]` is 1 for dark).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Symbol {
    pub version: usize,
    pub size: usize,
    pub ecc: String,
    pub mask: usize,
    pub modules: Vec<Vec<u8>>,
}

/// A symbol from its final codewords, with the mask chosen by the penalty rules unless one is given.
pub fn from_codewords(words: &[u8], version: usize, ecc: &str, forced: Option<usize>) -> Symbol {
    let mut base = empty_matrix(version);
    let positions = data_positions(base.size, &base.fnm);
    for (i, (r, c)) in positions.iter().enumerate() {
        base.modules[*r][*c] = if i < words.len() * 8 { bit(words[i >> 3] as u32, 7 - (i & 7)) } else { 0 };
    }
    let mut best: Option<(u32, usize, Vec<Vec<u8>>)> = None;
    for mask in 0..8 {
        if let Some(f) = forced { if mask != f { continue } }
        let mut m = base.modules.clone();
        for (r, c) in &positions { if mask_applies(mask, *r, *c) { m[*r][*c] ^= 1 } }
        draw_format(&mut m, base.size, ecc, mask as u32);
        draw_version(&mut m, base.size, version);
        let score = penalty(&m);
        if best.as_ref().is_none_or(|b| score < b.0) { best = Some((score, mask, m)) }
    }
    let (_, mask, modules) = best.expect("a mask in 0..8");
    Symbol { version, size: base.size, ecc: ecc.to_string(), mask, modules }
}

/// Encodes text (as UTF-8 bytes) in byte mode. `ecc` is "L", "M", "Q" or "H" ("M" when `None`); `min_version` is at least 1.
pub fn encode(text: &str, ecc: Option<&str>, min_version: Option<usize>) -> Result<Symbol, String> {
    let ecc = ecc.unwrap_or("M");
    if !["L", "M", "Q", "H"].contains(&ecc) { return Err("The error correction level must be L, M, Q or H.".into()) }
    let bytes = text.as_bytes();
    let mut version = 1.max(match min_version { Some(v) if v != 0 => v, _ => 1 });
    while version <= MAX_VERSION && capacity(version, ecc) < bytes.len() { version += 1 }
    if version > MAX_VERSION {
        return Err(format!("That is too long for a label code: at most {} bytes at level {} (this is {}).", capacity(MAX_VERSION, ecc), ecc, bytes.len()));
    }
    let words = interleave(&data_stream(bytes, version, ecc), version, ecc);
    Ok(from_codewords(&words, version, ecc, None))
}

/// The dark modules as one SVG path in module units, with `border` modules of quiet zone on the top and left.
pub fn svg_path(sym: &Symbol, border: f64) -> String {
    let mut d = String::new();
    for r in 0..sym.size {
        let mut c = 0;
        while c < sym.size {
            if sym.modules[r][c] == 0 { c += 1; continue }
            let mut e = c;
            while e < sym.size && sym.modules[r][e] != 0 { e += 1 }
            d.push_str(&format!("M{} {}h{}v1h-{}z", js_num(c as f64 + border), js_num(r as f64 + border), e - c, e - c));
            c = e;
        }
    }
    d
}

fn esc(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"), '\'' => out.push_str("&#39;"), _ => out.push(c) }
    }
    out
}

/// Options of `to_svg`: quiet zone in modules (4), size of a module (4), the dark and light colours, and a title for screen readers.
#[derive(Debug, Clone, Default)]
pub struct SvgOpts {
    pub border: Option<f64>,
    pub scale: Option<f64>,
    pub dark: Option<String>,
    pub light: Option<String>,
    pub title: Option<String>,
}

/// An SVG of the symbol: one path of dark squares on a light square with the quiet zone round it.
pub fn to_svg(sym: &Symbol, o: &SvgOpts) -> String {
    let border = o.border.unwrap_or(4.0);
    let scale = match o.scale { Some(s) if s != 0.0 && !s.is_nan() => s, _ => 4.0 };
    let dark = o.dark.as_deref().filter(|s| !s.is_empty()).unwrap_or("#000000");
    let light = o.light.as_deref().filter(|s| !s.is_empty()).unwrap_or("#ffffff");
    let n = sym.size as f64 + 2.0 * border;
    let d = svg_path(sym, border);
    let label = match o.title.as_deref() { Some(t) if !t.is_empty() => format!(" aria-label=\"{}\"", esc(t)), _ => String::new() };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\" width=\"{w}\" height=\"{w}\" shape-rendering=\"crispEdges\" role=\"img\"{label}><rect width=\"{n}\" height=\"{n}\" fill=\"{light}\"/><path d=\"{d}\" fill=\"{dark}\"/></svg>",
        n = js_num(n), w = js_num(n * scale), label = label, light = esc(light), d = d, dark = esc(dark))
}
