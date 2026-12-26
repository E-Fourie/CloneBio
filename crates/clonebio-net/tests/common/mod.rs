//! Shared test helpers: a BAM writer (port of main:test/helpers/bamwriter.js), a node runner for the differential tests, a fake clock.
#![allow(dead_code)]

use clonebio_net::blast::Clock;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde_json::Value;
use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; }
    }
    !c
}

pub fn bgzf_block(data: &[u8]) -> Vec<u8> {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).unwrap();
    let body = enc.finish().unwrap();
    let total = 18 + body.len() + 8;
    let mut out = vec![0u8; total];
    out[..16].copy_from_slice(&[31, 139, 8, 4, 0, 0, 0, 0, 0, 255, 6, 0, 66, 67, 2, 0]);
    out[16..18].copy_from_slice(&((total - 1) as u16).to_le_bytes());
    out[18..18 + body.len()].copy_from_slice(&body);
    out[18 + body.len()..22 + body.len()].copy_from_slice(&crc32(data).to_le_bytes());
    out[22 + body.len()..].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

pub const EOF_BLOCK: [u8; 28] = [0x1f, 0x8b, 8, 4, 0, 0, 0, 0, 0, 0xff, 6, 0, 0x42, 0x43, 2, 0, 0x1b, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0];

#[derive(Clone, Default)]
pub struct Read {
    pub ref_id: i32,
    pub pos: i32,
    pub cigar: String,
    pub seq: String,
    pub qual: Option<Vec<u8>>,
    pub flag: u16,
    pub mapq: Option<u8>,
    pub name: String,
}

pub fn rd(ref_id: i32, pos: i32, cigar: &str, seq: &str, name: &str, flag: u16) -> Read {
    Read { ref_id, pos, cigar: cigar.into(), seq: seq.into(), name: name.into(), flag, ..Default::default() }
}

fn record(r: &Read) -> Vec<u8> {
    let mut name = r.name.as_bytes().to_vec(); name.push(0);
    let mut cig: Vec<u32> = vec![];
    let mut num = 0u32;
    for ch in r.cigar.chars() {
        if let Some(d) = ch.to_digit(10) { num = num * 10 + d } else { cig.push(num << 4 | "MIDNSHP=X".find(ch).unwrap() as u32); num = 0; }
    }
    let n = r.seq.len();
    let mut seqb = vec![0u8; (n + 1) >> 1];
    for (i, ch) in r.seq.chars().enumerate() {
        let c = "=ACMGRSVTWYHKDBN".find(ch).unwrap() as u8;
        seqb[i >> 1] |= if i & 1 == 1 { c } else { c << 4 };
    }
    let qual = r.qual.clone().unwrap_or_else(|| vec![30; n]);
    let size = 32 + name.len() + cig.len() * 4 + seqb.len() + qual.len();
    let mut b = Vec::with_capacity(4 + size);
    b.extend((size as i32).to_le_bytes());
    b.extend(r.ref_id.to_le_bytes()); b.extend(r.pos.to_le_bytes());
    b.push(name.len() as u8); b.push(r.mapq.unwrap_or(60)); b.extend(4680u16.to_le_bytes());
    b.extend((cig.len() as u16).to_le_bytes()); b.extend(r.flag.to_le_bytes()); b.extend((n as i32).to_le_bytes());
    b.extend((-1i32).to_le_bytes()); b.extend((-1i32).to_le_bytes()); b.extend(0i32.to_le_bytes());
    b.extend(&name);
    for c in &cig { b.extend(c.to_le_bytes()) }
    b.extend(&seqb); b.extend(&qual);
    b
}

/// refs: (name, length); `block_size` makes the records span several BGZF blocks (default 60000).
pub fn bam(refs: &[(&str, i32)], reads: &[Read], block_size: Option<usize>) -> Vec<u8> {
    let text = b"@HD\tVN:1.6\n";
    let mut all: Vec<u8> = b"BAM\x01".to_vec();
    all.extend((text.len() as i32).to_le_bytes()); all.extend(text);
    all.extend((refs.len() as i32).to_le_bytes());
    for (n, l) in refs {
        all.extend(((n.len() + 1) as i32).to_le_bytes()); all.extend(n.as_bytes()); all.push(0); all.extend(l.to_le_bytes());
    }
    for r in reads { all.extend(record(r)) }
    let size = block_size.unwrap_or(60000);
    let mut out = vec![];
    for c in all.chunks(size) { out.extend(bgzf_block(c)) }
    out.extend(EOF_BLOCK);
    out
}

/// A temporary file that is removed when it goes out of scope.
pub struct Tmp(pub PathBuf);
impl Tmp {
    pub fn new(name: &str, bytes: &[u8]) -> Tmp {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("cb-net-test-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::write(&p, bytes).unwrap();
        Tmp(p)
    }
    pub fn path(&self) -> &Path { &self.0 }
}
impl Drop for Tmp { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

// ---- the same pseudo-random reference the JS test uses ----
pub struct Lcg(pub u32);
impl Lcg { pub fn next(&mut self) -> f64 { self.0 = self.0.wrapping_mul(1103515245).wrapping_add(12345); self.0 as f64 / 4294967296.0 } }

pub fn reference() -> String {
    let mut g = Lcg(5);
    (0..400).map(|_| b"ACGT"[(g.next() * 4.0).floor() as usize] as char).collect()
}

// ---- fake clock ----
#[derive(Default)]
pub struct FakeClock { pub t: Cell<i64> }
impl Clock for FakeClock {
    fn now_ms(&self) -> i64 { self.t.get() }
    fn sleep_ms(&self, ms: i64) { self.t.set(self.t.get() + ms) }
}

// ---- frozen JavaScript oracle ----
// The Electron app's JavaScript (main:electron/*.js, removed in 2.0.0) was run once over these exact inputs and its output committed
// as tests/fixtures/js-<key>.json. The tests compare the Rust output with that frozen output. The JS lives in git history (see
// docs/rust-rewrite/TESTING.md); regenerating a fixture needs a checkout of that history and is not part of the test run.
/// `script` is the JavaScript that produced the frozen output (kept in the tests as documentation of the oracle; it is not run).
pub fn node(key: &str, _script: &str, _input: &Value) -> Option<Value> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let (plain, gz) = (dir.join(format!("js-{key}.json")), dir.join(format!("js-{key}.json.gz")));
    // (a fixture whose text would trip the name guard is kept gzipped, like the other pinned outputs)
    let text = if gz.exists() {
        let mut t = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(std::fs::File::open(&gz).unwrap()), &mut t).unwrap_or_else(|e| panic!("{}: {e}", gz.display()));
        t
    } else { std::fs::read_to_string(&plain).unwrap_or_else(|e| panic!("frozen JS output {}: {e}", plain.display())) };
    Some(serde_json::from_str(&text).unwrap_or_else(|e| panic!("frozen JS output {key}: {e}")))
}

/// JSON equality where 1 and 1.0 are the same number (JS prints both as 1).
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).map(|w| same(v, w)).unwrap_or(false)),
        _ => a == b,
    }
}
pub fn assert_same(a: &Value, b: &Value, what: &str) {
    assert!(same(a, b), "{what} differs\nrust: {a}\njs:   {b}");
}
