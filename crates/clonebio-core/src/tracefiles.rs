//! Sanger trace files other than ABIF: SCF (versions 2 and 3) and ZTR (versions 1.0 to 1.2), both published by the Staden Package
//! (<https://sourceforge.net/projects/staden/>, the "SCF" and "ZTR" format specifications). Read only. Each gives the same `abif::Trace` the
//! `.ab1` reader gives, so the trace viewer and the Sanger tool open them without knowing which file it was.
//!
//! SCF (all numbers big-endian): a 128-byte header (".scf", sample count and offset, base count and offset, clip points, comments,
//! version text such as "3.00", sample size 1 or 2 bytes). Version 3 keeps each of the four channels (A, C, G, T) in one block,
//! stored as second-order differences, and the bases as separate arrays (peak positions, four probability arrays, the letters).
//! Version 2 interleaves the four channels sample by sample and keeps one 12-byte record per base. The quality of a base is the
//! probability stored for the letter that was called (0 when the letter is not A, C, G or T).
//!
//! ZTR: an 8-byte signature, two version bytes, then chunks (type, metadata, data). The data of a chunk is stored in layers: its
//! first byte names the encoding of what follows (zlib, run length, delta, 16 to 8 bits ...), and decoding peels layers off until the
//! raw layer is reached. The layers read here are those of the 1.2 specification: raw, RLE, ZLIB, XRLE, XRLE2, DELTA1/2/4,
//! 16TO8, 32TO8, FOLLOW1 and ICHEB. ZTR 1.3 and later (which add Huffman, log and shift layers) are refused with a clear message.
//!
//! Every length in a file is checked against what is actually there and against a ceiling before anything is allocated, so a damaged
//! or hostile file gives a message and never a crash or a runaway allocation.

use crate::abif::{Series, Trace};
use std::collections::BTreeMap;
use std::io::Read;

/// Most points or bases accepted from a file, and most bytes any one layer may expand to.
const MAX_POINTS: usize = 20_000_000;
const MAX_BYTES: usize = 256 * 1024 * 1024;

const DAMAGED: &str = "This trace file is damaged or cut short.";

fn err<T>(m: &str) -> Result<T, String> { Err(m.to_string()) }

/// What kind of trace file these bytes are, if any: `abif`, `scf` or `ztr`.
pub fn kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 4 && &bytes[..4] == b"ABIF" { return Some("abif") }
    if bytes.len() >= 4 && &bytes[..4] == b".scf" { return Some("scf") }
    if bytes.len() >= 8 && bytes[..8] == ZTR_MAGIC { return Some("ztr") }
    None
}

/// Reads an ABIF, SCF or ZTR trace file, whichever it is. An ABIF file may have junk before its signature, as `abif::parse` allows.
pub fn parse_any(bytes: &[u8]) -> Result<Trace, String> {
    match kind(bytes) {
        Some("scf") => parse_scf(bytes),
        Some("ztr") => parse_ztr(bytes),
        _ => crate::abif::parse(bytes),
    }
}

// ───────────────────────────── SCF ─────────────────────────────

struct Rd<'a>(&'a [u8]);
impl Rd<'_> {
    fn u32(&self, o: usize) -> Result<u32, String> {
        let s = self.0.get(o..o.checked_add(4).ok_or(DAMAGED)?).ok_or(DAMAGED)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn slice(&self, o: usize, n: usize) -> Result<&[u8], String> {
        self.0.get(o..o.checked_add(n).ok_or(DAMAGED)?).ok_or_else(|| DAMAGED.to_string())
    }
}

fn comment_pairs(text: &[u8]) -> Vec<(String, String)> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    String::from_utf8_lossy(&text[..end]).lines().filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))).collect()
}
fn pick(pairs: &[(String, String)], key: &str) -> String { pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default() }

fn quality_of(base: u8, probs: [u8; 4]) -> i64 {
    (match base.to_ascii_uppercase() { b'A' => probs[0], b'C' => probs[1], b'G' => probs[2], b'T' => probs[3], _ => 0 }) as i64
}

/// Reads an SCF file (version 2 or 3).
pub fn parse_scf(bytes: &[u8]) -> Result<Trace, String> {
    let r = Rd(bytes);
    if bytes.len() < 4 || &bytes[..4] != b".scf" { return err("This is not an SCF trace file.") }
    if bytes.len() < 128 { return err(DAMAGED) }
    let samples = r.u32(4)? as usize;
    let samples_off = r.u32(8)? as usize;
    let nbases = r.u32(12)? as usize;
    let bases_off = r.u32(24)? as usize;
    let comments_size = r.u32(28)? as usize;
    let comments_off = r.u32(32)? as usize;
    let version = &bytes[36..40];
    let sample_size = r.u32(40)? as usize;
    let v3 = match version[0] { b'3' => true, b'2' => false, _ => return err(&format!("This SCF file is version {}, and CloneBio reads versions 2 and 3.", String::from_utf8_lossy(version).trim_end_matches('\0'))) };
    if sample_size != 1 && sample_size != 2 { return err("This SCF file has a sample size that is neither 1 nor 2 bytes.") }
    if samples > MAX_POINTS || nbases > MAX_POINTS { return err("This SCF file claims more samples or bases than CloneBio will read.") }
    if samples == 0 { return err("This trace file has no trace data.") }
    if nbases == 0 { return err("This trace file has no base calls.") }

    // the four channels, A C G T
    let mut chans: [Vec<u16>; 4] = [vec![], vec![], vec![], vec![]];
    let total = samples.checked_mul(4).and_then(|n| n.checked_mul(sample_size)).ok_or(DAMAGED)?;
    let raw = r.slice(samples_off, total)?;
    let at = |i: usize| -> u16 { if sample_size == 1 { raw[i] as u16 } else { u16::from_be_bytes([raw[i * 2], raw[i * 2 + 1]]) } };
    if v3 {
        for (c, ch) in chans.iter_mut().enumerate() {
            let mut v: Vec<u16> = (0..samples).map(|i| at(c * samples + i)).collect();
            // two passes of "add the running total": undoes the second-order difference
            for _ in 0..2 {
                let mut p: u16 = 0;
                for x in v.iter_mut() { *x = if sample_size == 1 { ((*x as u8).wrapping_add(p as u8)) as u16 } else { x.wrapping_add(p) }; p = *x; }
            }
            *ch = v;
        }
    } else {
        for (c, ch) in chans.iter_mut().enumerate() { *ch = (0..samples).map(|i| at(i * 4 + c)).collect(); }
    }

    let (mut peaks, mut letters, mut quality) = (Vec::with_capacity(nbases), Vec::with_capacity(nbases), Vec::with_capacity(nbases));
    if v3 {
        let b = r.slice(bases_off, nbases.checked_mul(4 + 4 + 1 + 3).ok_or(DAMAGED)?)?;
        for i in 0..nbases {
            peaks.push(u32::from_be_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]) as i64);
            let o = nbases * 4;
            let l = b[o + nbases * 4 + i];
            letters.push(l);
            quality.push(quality_of(l, [b[o + i], b[o + nbases + i], b[o + 2 * nbases + i], b[o + 3 * nbases + i]]));
        }
    } else {
        let b = r.slice(bases_off, nbases.checked_mul(12).ok_or(DAMAGED)?)?;
        for i in 0..nbases {
            let s = &b[i * 12..i * 12 + 12];
            peaks.push(u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as i64);
            letters.push(s[8]);
            quality.push(quality_of(s[8], [s[4], s[5], s[6], s[7]]));
        }
    }
    let bases: String = letters.iter().map(|&c| if c.is_ascii_graphic() { (c as char).to_ascii_uppercase() } else { 'N' }).collect();
    let pairs = if comments_size > 0 { comment_pairs(r.slice(comments_off, comments_size)?) } else { vec![] };
    Ok(finish(&bases, quality, peaks, chans, &pairs))
}

fn finish(bases: &str, quality: Vec<i64>, peaks: Vec<i64>, chans: [Vec<u16>; 4], pairs: &[(String, String)]) -> Trace {
    let length = chans.iter().map(Vec::len).max().unwrap_or(0);
    let mut traces = BTreeMap::new();
    for (i, c) in chans.into_iter().enumerate() { traces.insert(["A", "C", "G", "T"][i].to_string(), Series::U16(c)); }
    Trace {
        name: pick(pairs, "NAME"), bases: bases.to_string(), quality, peaks, traces, length, order: "ACGT".to_string(),
        instrument: pick(pairs, "MACH"), run: pick(pairs, "DATE"),
    }
}

// ───────────────────────────── ZTR ─────────────────────────────

const ZTR_MAGIC: [u8; 8] = [0xAE, b'Z', b'T', b'R', 0x0D, 0x0A, 0x1A, 0x0A];

fn le32(b: &[u8], o: usize) -> Option<usize> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize) }

/// Inflates a zlib stream that must give exactly `want` bytes.
fn inflate(data: &[u8], want: usize) -> Result<Vec<u8>, String> {
    if want > MAX_BYTES { return err("This ZTR file claims more data than CloneBio will read.") }
    let mut out = Vec::with_capacity(want.min(1 << 20));
    flate2::read::ZlibDecoder::new(data).take(want as u64 + 1).read_to_end(&mut out).map_err(|_| "This ZTR file has damaged compressed data.".to_string())?;
    if out.len() != want { return err("This ZTR file has damaged compressed data.") }
    Ok(out)
}

fn cap(n: usize) -> Result<usize, String> { if n > MAX_BYTES { err("This ZTR file claims more data than CloneBio will read.") } else { Ok(n) } }

/// One decoding layer: `d` starts with the layer's own format byte. Returns what is inside it (which starts with the next layer's format byte).
fn unlayer(d: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || DAMAGED.to_string();
    match d[0] {
        1 => {
            // RLE: format, uncompressed length (little-endian u32), guard byte, then the data
            let out_len = cap(le32(d, 1).ok_or_else(bad)?)?;
            let guard = *d.get(5).ok_or_else(bad)?;
            let mut out = Vec::with_capacity(out_len.min(1 << 20));
            let mut i = 6;
            while out.len() < out_len {
                let c = *d.get(i).ok_or_else(bad)?;
                i += 1;
                if c != guard { out.push(c); continue }
                let n = *d.get(i).ok_or_else(bad)? as usize;
                i += 1;
                if n == 0 { out.push(guard); continue }
                let v = *d.get(i).ok_or_else(bad)?;
                i += 1;
                if out.len() + n > out_len { return Err(bad()) }
                out.extend(std::iter::repeat_n(v, n));
            }
            Ok(out)
        }
        2 => {
            // ZLIB: format, uncompressed length (little-endian u32), zlib stream
            let n = le32(d, 1).ok_or_else(bad)?;
            inflate(&d[5..], n)
        }
        3 => {
            // XRLE: format, unit size, guard byte; a guard, a count and one unit stands for count copies of the unit
            let (rsz, guard) = (*d.get(1).ok_or_else(bad)? as usize, *d.get(2).ok_or_else(bad)?);
            let mut out = Vec::new();
            let mut i = 3;
            while i < d.len() {
                let c = d[i];
                i += 1;
                if c != guard { out.push(c); continue }
                let n = *d.get(i).ok_or_else(bad)? as usize;
                i += 1;
                if n == 0 { out.push(guard); continue }
                let unit = d.get(i..i + rsz).ok_or_else(bad)?;
                i += rsz;
                cap(out.len() + n * rsz)?;
                for _ in 0..n { out.extend_from_slice(unit); }
            }
            Ok(out)
        }
        4 => {
            // XRLE2: format, unit size (padded to at least 2 bytes), then units; after two equal units in a row a count unit follows
            let rsz = *d.get(1).ok_or_else(bad)? as usize;
            if rsz == 0 { return Err(bad()) }
            let mut i = 2usize.max(rsz).min(d.len());
            let body = &d[i..];
            i = 0;
            let mut out: Vec<u8> = Vec::new();
            let mut last: Option<&[u8]> = None;
            let mut run = 0;
            while i < body.len() {
                let unit = body.get(i..i + rsz).ok_or_else(bad)?;
                out.extend_from_slice(unit);
                run = if last == Some(unit) { run + 1 } else { 1 };
                i += rsz;
                if run >= 2 {
                    let n = *body.get(i).ok_or_else(bad)? as usize;
                    i += rsz;
                    if i > body.len() { return Err(bad()) }
                    cap(out.len() + n * rsz)?;
                    for _ in 0..n { out.extend_from_slice(unit); }
                    run = 0;
                }
                last = Some(&body[i - rsz..i]);
            }
            Ok(out)
        }
        64..=66 => {
            // DELTA1/2/4: format, level (1 to 3), padding to the word size, then words that are differences of that level
            let w = match d[0] { 64 => 1, 65 => 2, _ => 4 };
            let level = *d.get(1).ok_or_else(bad)?;
            if !(1..=3).contains(&level) { return err("This ZTR file uses a delta level CloneBio does not read.") }
            // the header is two bytes (delta1, delta2) or four (delta4)
            let body = d.get(if w == 4 { 4 } else { 2 }..).ok_or_else(bad)?;
            if body.len() % w != 0 { return Err(bad()) }
            let (mut u1, mut u2, mut u3) = (0i32, 0i32, 0i32);
            let mut out = Vec::with_capacity(body.len());
            for c in body.chunks(w) {
                let x = c.iter().fold(0u32, |a, &b| (a << 8) | b as u32) as i32;
                let z = match level { 1 => u1, 2 => u1.wrapping_mul(2).wrapping_sub(u2), _ => u1.wrapping_mul(3).wrapping_sub(u2.wrapping_mul(3)).wrapping_add(u3) };
                let v = x.wrapping_add(z);
                u3 = u2; u2 = u1; u1 = v;
                match w { 1 => out.push(v as u8), 2 => out.extend_from_slice(&(v as u16).to_be_bytes()), _ => out.extend_from_slice(&(v as u32).to_be_bytes()) }
            }
            Ok(out)
        }
        70 => {
            // 16TO8: format, then one signed byte per value; -128 escapes two raw bytes
            let s = &d[1..];
            let mut out = Vec::new();
            let mut i = 0;
            while i < s.len() {
                let b = s[i] as i8;
                i += 1;
                if b == -128 { out.extend_from_slice(s.get(i..i + 2).ok_or_else(bad)?); i += 2 } else { out.push(if b < 0 { 0xFF } else { 0 }); out.push(b as u8) }
                cap(out.len())?;
            }
            Ok(out)
        }
        71 => {
            // 32TO8: as 16TO8 with four-byte values
            let s = &d[1..];
            let mut out = Vec::new();
            let mut i = 0;
            while i < s.len() {
                let b = s[i] as i8;
                i += 1;
                if b == -128 { out.extend_from_slice(s.get(i..i + 4).ok_or_else(bad)?); i += 4 } else { let f = if b < 0 { 0xFF } else { 0 }; out.extend_from_slice(&[f, f, f, b as u8]) }
                cap(out.len())?;
            }
            Ok(out)
        }
        72 => {
            // FOLLOW1: format, a 256-entry table of "the byte that usually follows", the first byte, then differences from the table
            if d.len() < 258 { return Err(bad()) }
            let next = &d[1..257];
            let mut out = Vec::with_capacity(d.len() - 257);
            out.push(d[257]);
            for &x in &d[258..] { let prev = *out.last().unwrap(); out.push(next[prev as usize].wrapping_sub(x)); }
            Ok(out)
        }
        74 => ichebuncomp(d),
        0 => Err(bad()),
        f => err(&format!("This ZTR file uses a compression (code {f}) that CloneBio does not read; ZTR 1.2 and earlier only.")),
    }
}

/// ICHEB: format and one pad byte, then big-endian 16-bit values. The first is kept as it is, then three differences, then every later
/// value is a difference from a prediction made from the three before it with a fixed integer Chebyshev-style formula (constants from the
/// ZTR specification). All the arithmetic is 32-bit signed, as the encoder's is.
fn ichebuncomp(d: &[u8]) -> Result<Vec<u8>, String> {
    const FRAC: [i32; 5] = [139, 57, 75, 93, 11];
    const FZ: [i32; 20] = [42, 42, 42, 42, 42, 39, 24, 0, -24, -39, 33, -12, -42, -12, 33, 24, -39, 0, 39, -24];
    if d.len() < 2 { return err(DAMAGED) }
    let body = &d[2..];
    if !body.len().is_multiple_of(2) { return err(DAMAGED) }
    let c: Vec<i16> = body.chunks(2).map(|b| i16::from_be_bytes([b[0], b[1]])).collect();
    let n = c.len();
    let mut data: Vec<i16> = Vec::with_capacity(n);
    for i in 0..n.min(4) { data.push(if i == 0 { c[0] } else { c[i].wrapping_add(data[i - 1]) }); }
    for i in 4..n {
        let u = |k: usize| (data[k] as u16) as i32;
        let f = [
            u(i - 2).wrapping_mul(FRAC[4]).wrapping_add(u(i - 1).wrapping_mul(FRAC[0])),
            u(i - 2).wrapping_mul(FRAC[3]).wrapping_add(u(i - 1).wrapping_mul(FRAC[1])),
            u(i - 3).wrapping_mul(FRAC[2]).wrapping_add(u(i - 2).wrapping_mul(FRAC[2])),
            u(i - 4).wrapping_mul(FRAC[1]).wrapping_add(u(i - 3).wrapping_mul(FRAC[3])),
            u(i - 4).wrapping_mul(FRAC[0]).wrapping_add(u(i - 3).wrapping_mul(FRAC[4])),
        ];
        let mut coef = [0i32; 4];
        for l in 0..4 {
            let mut s = 0i32;
            for k in 0..5 { s = s.wrapping_add(f[k].wrapping_mul(FZ[l * 5 + k])); }
            coef[l] = s;
        }
        let max = coef.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0);
        let dfac: i32 = if max > (1 << 26) { (max / (1 << 26)) as i32 + 1 } else { 1 };
        if dfac > 1 { for x in coef.iter_mut() { *x /= dfac; } }
        let dd = (coef[3] / 3).wrapping_mul(10).wrapping_add(coef[2]);
        let mut p = ((((dd / 3).wrapping_mul(10)).wrapping_sub(coef[3]).wrapping_add(coef[1])) / 3).wrapping_mul(5).wrapping_sub(dd).wrapping_add(coef[0] / 2) / (150 * 105);
        p = p.wrapping_mul(dfac);
        if p < 0 { p = 0 }
        data.push(c[i].wrapping_add(p as i16));
    }
    let mut out = Vec::with_capacity(n * 2);
    for v in data { out.extend_from_slice(&v.to_be_bytes()); }
    Ok(out)
}

/// Peels every layer off a ZTR chunk's data. What remains starts with the raw format byte (0) followed by the payload.
pub fn decode_layers(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut cur = data.to_vec();
    let mut depth = 0;
    while !cur.is_empty() && cur[0] != 0 {
        cur = unlayer(&cur)?;
        depth += 1;
        if depth > 16 { return err(DAMAGED) }
    }
    if cur.is_empty() { return err(DAMAGED) }
    Ok(cur)
}

struct Chunk { kind: [u8; 4], meta: Vec<u8>, data: Vec<u8> }

fn text_pairs(b: &[u8]) -> Vec<(String, String)> {
    let parts: Vec<&[u8]> = b.split(|&x| x == 0).collect();
    parts.chunks(2).filter(|c| c.len() == 2 && !c[0].is_empty()).map(|c| (String::from_utf8_lossy(c[0]).to_string(), String::from_utf8_lossy(c[1]).to_string())).collect()
}

/// Reads a ZTR file (1.0 to 1.2).
pub fn parse_ztr(bytes: &[u8]) -> Result<Trace, String> {
    if bytes.len() < 8 || bytes[..8] != ZTR_MAGIC { return err("This is not a ZTR trace file.") }
    if bytes.len() < 10 { return err(DAMAGED) }
    let (major, minor) = (bytes[8], bytes[9]);
    if major != 1 || minor > 2 { return err(&format!("This ZTR file is version {major}.{minor}. CloneBio reads ZTR 1.0 to 1.2; newer files use compression it does not have.")) }
    let mut chunks: Vec<Chunk> = vec![];
    let mut p = 10;
    while p < bytes.len() {
        let rd = |o: usize| -> Result<usize, String> { Ok(u32::from_be_bytes(bytes.get(o..o + 4).ok_or(DAMAGED)?.try_into().unwrap()) as usize) };
        let kind: [u8; 4] = bytes.get(p..p + 4).ok_or(DAMAGED)?.try_into().unwrap();
        let ml = rd(p + 4)?;
        let meta = bytes.get(p + 8..p + 8 + ml).ok_or(DAMAGED)?.to_vec();
        let dl = rd(p + 8 + ml)?;
        let start = p + 12 + ml;
        let data = bytes.get(start..start.checked_add(dl).ok_or(DAMAGED)?).ok_or(DAMAGED)?.to_vec();
        p = start + dl;
        chunks.push(Chunk { kind, meta, data });
    }

    let mut chans: [Option<Vec<u16>>; 4] = [None, None, None, None];
    let (mut bases, mut peaks, mut conf): (Option<Vec<u8>>, Vec<i64>, Option<Vec<u8>>) = (None, vec![], None);
    let mut pairs: Vec<(String, String)> = vec![];
    let words = |d: &[u8], skip: usize, w: usize| -> Result<Vec<u32>, String> {
        let b = d.get(skip..).ok_or(DAMAGED)?;
        if b.len() % w != 0 { return err(DAMAGED) }
        Ok(b.chunks(w).map(|c| c.iter().fold(0u32, |a, &x| (a << 8) | x as u32)).collect())
    };
    for c in &chunks {
        match &c.kind {
            b"SAMP" => {
                let d = decode_layers(&c.data)?;
                let meta = text_pairs(&c.meta);
                let ty = meta.iter().find(|(k, _)| k == "TYPE").map(|(_, v)| v.clone()).or_else(|| c.meta.first().map(|&b| (b as char).to_string())).unwrap_or_default();
                if let Some(i) = ["A", "C", "G", "T"].iter().position(|t| *t == ty) {
                    chans[i] = Some(words(&d, 2, 2)?.into_iter().map(|x| x as u16).collect());
                }
            }
            b"SMP4" => {
                let d = decode_layers(&c.data)?;
                let w = words(&d, 2, 2)?;
                if w.len() % 4 != 0 { return err(DAMAGED) }
                let n = w.len() / 4;
                for i in 0..4 { chans[i] = Some(w[i * n..(i + 1) * n].iter().map(|&x| x as u16).collect()); }
            }
            b"BASE" => { let d = decode_layers(&c.data)?; bases = Some(d[1..].to_vec()) }
            b"BPOS" => { peaks = words(&decode_layers(&c.data)?, 4, 4)?.into_iter().map(|x| x as i64).collect() }
            b"CNF4" | b"CNF1" => { let d = decode_layers(&c.data)?; conf = Some(d[1..].to_vec()) }
            b"TEXT" => { let d = decode_layers(&c.data)?; pairs.extend(text_pairs(&d[1..])) }
            _ => {}
        }
    }
    let Some(bases) = bases else { return err("This trace file has no base calls.") };
    if chans.iter().any(Option::is_none) || chans[0].as_ref().is_none_or(Vec::is_empty) { return err("This trace file has no trace data.") }
    let n = bases.len();
    if n > MAX_POINTS { return err("This ZTR file claims more bases than CloneBio will read.") }
    peaks.resize(n, 0);
    let mut quality: Vec<i64> = conf.map(|c| c.iter().take(n).map(|&x| x as i64).collect()).unwrap_or_default();
    quality.resize(n, 0);
    let letters: String = bases.iter().map(|&c| if c.is_ascii_graphic() { (c as char).to_ascii_uppercase() } else { 'N' }).collect();
    let chans = [chans[0].take().unwrap(), chans[1].take().unwrap(), chans[2].take().unwrap(), chans[3].take().unwrap()];
    Ok(finish(&letters, quality, peaks, chans, &pairs))
}
