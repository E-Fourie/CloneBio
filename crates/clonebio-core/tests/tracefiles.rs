//! SCF and ZTR readers against the Staden io_lib (BSD) decoder and encoders. The fixtures were made by
//! `scripts/fixtures/tracefiles/mkfixtures.c` and `mkvectors.c` (sources in `tests/fixtures/tracefiles/SOURCES.md`): the files are written
//! by io_lib from Biopython's 310.ab1 and the expected values are what io_lib's own reader gives for each of them.
mod common;

use clonebio_core::abif::Series;
use clonebio_core::tracefiles::{self, decode_layers};
use serde_json::Value;

fn dir() -> String { format!("{}/tests/fixtures/tracefiles", env!("CARGO_MANIFEST_DIR")) }
fn file(n: &str) -> Vec<u8> { std::fs::read(format!("{}/{n}", dir())).unwrap() }
fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }
fn nums(v: &Value) -> Vec<i64> { v.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect() }

#[test]
fn scf_and_ztr_match_io_lib() {
    let expected: Value = serde_json::from_str(&common::read_fixture(&format!("{}/tiny-expected.json", dir()))).unwrap();
    for name in ["tiny-v3.scf", "tiny-v2.scf", "tiny-1.ztr", "tiny-2.ztr", "tiny-3.ztr"] {
        let e = &expected[name];
        let t = tracefiles::parse_any(&file(name)).unwrap_or_else(|m| panic!("{name}: {m}"));
        assert_eq!(t.bases, e["bases"].as_str().unwrap().to_uppercase(), "{name} bases");
        assert_eq!(t.peaks, nums(&e["peaks"]), "{name} peaks");
        assert_eq!(t.length, e["npoints"].as_u64().unwrap() as usize, "{name} length");
        assert_eq!(t.order, "ACGT");
        for ch in ["A", "C", "G", "T"] {
            let Series::U16(got) = &t.traces[ch] else { panic!("{name}: channel {ch} is not 16-bit") };
            assert_eq!(got.iter().map(|&x| x as i64).collect::<Vec<_>>(), nums(&e[ch]), "{name} channel {ch}");
        }
        // quality is the probability of the called letter; io_lib gives 0 for a non-ACGT letter and the file may store something else there
        let conf = nums(&e["conf"]);
        assert_eq!(t.quality.len(), t.bases.len());
        for (i, c) in t.bases.chars().enumerate() {
            if "ACGT".contains(c) { assert_eq!(t.quality[i], conf[i], "{name} quality at {i}"); }
        }
    }
}

#[test]
fn the_two_scf_versions_and_all_ztr_levels_agree() {
    let a = tracefiles::parse_any(&file("tiny-v3.scf")).unwrap();
    let b = tracefiles::parse_any(&file("tiny-v2.scf")).unwrap();
    assert_eq!((&a.bases, &a.peaks, &a.traces, &a.quality), (&b.bases, &b.peaks, &b.traces, &b.quality));
    for n in ["tiny-1.ztr", "tiny-2.ztr", "tiny-3.ztr"] {
        let z = tracefiles::parse_any(&file(n)).unwrap();
        assert_eq!((&z.bases, &z.peaks, &z.traces), (&a.bases, &a.peaks, &a.traces), "{n}");
    }
}

#[test]
fn comments_become_the_trace_details() {
    let t = tracefiles::parse_any(&file("tiny-v3.scf")).unwrap();
    assert_eq!(t.name, "D11F");
    let z = tracefiles::parse_any(&file("tiny-2.ztr")).unwrap();
    assert_eq!(z.name, "D11F");
}

#[test]
fn every_layer_decodes_what_the_io_lib_encoders_made() {
    let text = common::read_fixture(&format!("{}/ztr-layer-vectors.jsonl", dir()));
    let mut n = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap();
        let name = v["name"].as_str().unwrap();
        let got = decode_layers(&hex(v["encoded"].as_str().unwrap())).unwrap_or_else(|m| panic!("{name}: {m}"));
        assert_eq!(got, hex(v["decoded"].as_str().unwrap()), "{name}");
        n += 1;
    }
    assert!(n >= 30, "only {n} vectors");
}

fn ztr_header(major: u8, minor: u8) -> Vec<u8> { let mut v = vec![0xAE, b'Z', b'T', b'R', 0x0D, 0x0A, 0x1A, 0x0A]; v.extend([major, minor]); v }

#[test]
fn refusals_are_clear() {
    assert!(tracefiles::parse_any(&ztr_header(1, 3)).unwrap_err().contains("1.3"));
    assert!(tracefiles::parse_any(&ztr_header(2, 0)).unwrap_err().contains("2.0"));
    assert!(tracefiles::parse_any(&ztr_header(1, 2)).unwrap_err().contains("no base calls"));
    // a chunk with a layer code from ZTR 1.3 (STHUFF = 77) is named, not guessed
    let mut z = ztr_header(1, 2);
    z.extend(*b"BASE"); z.extend(0u32.to_be_bytes()); z.extend(3u32.to_be_bytes()); z.extend([77, 0, 0]);
    assert!(tracefiles::parse_any(&z).unwrap_err().contains("code 77"));
    let scf = file("tiny-v3.scf");
    let mut v4 = scf.clone(); v4[36..40].copy_from_slice(b"4.00");
    assert!(tracefiles::parse_any(&v4).unwrap_err().contains("4.00"));
}

#[test]
fn truncated_and_hostile_files_fail_cleanly() {
    for name in ["tiny-v3.scf", "tiny-v2.scf", "tiny-1.ztr", "tiny-2.ztr", "tiny-3.ztr"] {
        let b = file(name);
        // every prefix: an error, never a panic
        for cut in (0..b.len()).step_by(7) { let _ = tracefiles::parse_any(&b[..cut]); }
        // a byte flipped anywhere
        for i in (0..b.len()).step_by(13) { let mut c = b.clone(); c[i] ^= 0xA5; let _ = tracefiles::parse_any(&c); }
    }
    // an SCF that claims four billion samples
    let mut b = file("tiny-v3.scf");
    b[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(tracefiles::parse_any(&b).is_err());
    // an RLE layer that claims four billion bytes
    let mut d = vec![1u8]; d.extend(u32::MAX.to_le_bytes()); d.extend([255, 1, 2]);
    assert!(decode_layers(&d).is_err());
    // a zlib layer that claims more than it holds
    let mut d = vec![2u8]; d.extend(1000u32.to_le_bytes()); d.extend([0x78, 0x9c, 3, 0, 0, 0, 0, 1]);
    assert!(decode_layers(&d).is_err());
}

#[test]
fn kind_tells_the_three_apart() {
    assert_eq!(tracefiles::kind(&file("tiny-v3.scf")), Some("scf"));
    assert_eq!(tracefiles::kind(&file("tiny-2.ztr")), Some("ztr"));
    assert_eq!(tracefiles::kind(b"ABIF...."), Some("abif"));
    assert_eq!(tracefiles::kind(b"LOCUS"), None);
}
