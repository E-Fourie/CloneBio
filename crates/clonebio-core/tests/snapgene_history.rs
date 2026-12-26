//! SnapGene history (packets 0x07 tree, 0x0B nodes). REAL: `looped_feature.dna` is the only one of the five Biopython samples with any
//! history (the other four have no 0x07/0x0B packet). Its one node stores no sequence packet. HAND-MADE: files built here with a node
//! that does store a sequence, because no real file with that was available.
use clonebio_core::formats::{self, WriteOpts};
use clonebio_core::snapgene::{self, Kind};

fn fixture(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/fixtures/snapgene/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
const FILES: [&str; 5] = ["sample-d.dna", "sample-e.dna", "sample-f.dna", "pFA-KanMX4.dna", "looped_feature.dna"];
fn packets(b: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let (mut p, mut v) = (0, vec![]);
    while p < b.len() { let l = u32::from_be_bytes([b[p + 1], b[p + 2], b[p + 3], b[p + 4]]) as usize; v.push((b[p], b[p + 5..p + 5 + l].to_vec())); p += 5 + l }
    v
}
fn pk(t: u8, d: &[u8]) -> Vec<u8> { let mut v = vec![t]; v.extend((d.len() as u32).to_be_bytes()); v.extend(d); v }
fn xz(d: &[u8]) -> Vec<u8> { let mut o = vec![]; lzma_rs::xz_compress(&mut std::io::BufReader::new(d), &mut o).unwrap(); o }

#[test]
fn real_fixture_history() {
    let h = snapgene::history(&fixture("looped_feature.dna")).unwrap();
    assert_eq!(h.len(), 2);
    // oldest first: node 0 (the starting state) then node 1 (made from it by changeTopology)
    assert_eq!((h[0].id, h[0].operation.as_str(), h[0].circular, h[0].seq_len), (0, "invalid", Some(false), Some(10)));
    assert_eq!((h[1].id, h[1].operation.as_str(), h[1].circular, h[1].parents.clone()), (1, "changeTopology", Some(true), vec![0]));
    assert_eq!(h[0].child, Some(1));
    assert!(h[0].has_data && !h[1].has_data);
    let m = h[0].manipulation.as_ref().unwrap();
    assert_eq!(m.redo, ["PROPERTIES", "ADDITIONAL_PROPERTIES"]);
    assert_eq!(m.undo, ["PROPERTIES"]);
    assert_eq!(h[0].modified.as_deref(), Some("2026.2.18"));
    // the node stores no sequence packet, so no earlier document is claimed
    assert!(h[0].doc.is_none());
    let s = h[0].summary();
    assert_eq!(s["document"]["sequenceStored"], false);
    // same answer from the document's kept packets
    let d = snapgene::read(&fixture("looped_feature.dna")).unwrap();
    let h2 = snapgene::history_of_doc(&d);
    assert_eq!(h2.iter().map(|n| n.id).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn other_fixtures_have_no_history_and_packet_8_is_not_a_node() {
    for n in FILES.iter().filter(|n| **n != "looped_feature.dna") {
        let b = fixture(n);
        assert!(!packets(&b).iter().any(|p| p.0 == 7 || p.0 == 0x0b), "{n}");
        assert!(snapgene::history(&b).unwrap().is_empty(), "{n}");
        assert!(packets(&b).iter().any(|p| p.0 == 8 && p.1.starts_with(b"<AdditionalSequenceProperties>")), "{n}");
    }
}

#[test]
fn history_packets_survive_an_edit_untouched() {
    let b = fixture("looped_feature.dna");
    let mut d = snapgene::read(&b).unwrap();
    d.name = "renamed".into();
    d.seq.push_str("ACGT");
    let w = snapgene::write(&d, Kind::Dna, &mut WriteOpts::default()).unwrap();
    let (before, after) = (packets(&b), packets(&w));
    for t in [7u8, 0x0b] {
        assert_eq!(before.iter().filter(|p| p.0 == t).collect::<Vec<_>>(), after.iter().filter(|p| p.0 == t).collect::<Vec<_>>(), "packet {t:#x}");
    }
    assert_eq!(snapgene::history(&w).unwrap().len(), 2);
}

#[test]
fn hand_made_node_with_a_sequence() {
    let tree = xz(br#"<HistoryTree><Node name="pX.dna" type="DNA" seqLen="12" strandedness="double" ID="5" circular="1" operation="insertFragment"><InputSummary/><Node name="pX.dna" type="DNA" seqLen="8" strandedness="double" ID="4" circular="0" operation="invalid"/></Node></HistoryTree>"#);
    let mut seqp = vec![3u8]; seqp.extend(b"ACGTACGT");
    let notes = b"<Notes><LastModified UTC=\"1:2:3\">2020.1.2</LastModified><Comments>before insert</Comments></Notes>";
    let stream = [pk(0, &seqp), pk(6, notes)].concat();
    let node = [4u32.to_be_bytes().to_vec(), pk(0x1d, &xz(b"<Manipulation><Redo><Action type=\"INSERT\"/></Redo><Undo/></Manipulation>")), pk(0x1e, &xz(&stream))].concat();
    let mut ck = vec![9, 0, 0, 0, 14]; ck.extend(b"SnapGene"); ck.extend([0, 1, 0, 15, 0, 15]);
    let mut seq12 = vec![3u8]; seq12.extend(b"ACGTACGTAAAA");
    let file = [ck, pk(0, &seq12), pk(7, &tree), pk(0x0b, &node)].concat();
    let h = snapgene::history(&file).unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].id, 4);
    assert_eq!(h[0].comment.as_deref(), Some("before insert"));
    let d = h[0].doc.as_ref().unwrap();
    assert_eq!((d.seq.as_str(), d.circular), ("ACGTACGT", true)); // flags byte 3 = circular in this hand-made packet
    assert_eq!(h[1].operation, "insertFragment");
    // each earlier version can be written as GenBank
    assert!(formats::write_genbank(d, &mut WriteOpts::default()).contains("ACGTACGT") || formats::write_genbank(d, &mut WriteOpts::default()).contains("acgtacgt"));
    // and the whole file keeps the history packets when written back
    let doc = snapgene::read(&file).unwrap();
    let w = snapgene::write(&doc, Kind::Dna, &mut WriteOpts::default()).unwrap();
    let keep = |b: &[u8]| packets(b).into_iter().filter(|p| p.0 == 7 || p.0 == 0x0b).collect::<Vec<_>>();
    assert!(keep(&file).len() == 2 && keep(&w) == keep(&file));
}

#[test]
fn damaged_input_never_panics() {
    for n in FILES {
        let b = fixture(n);
        for cut in (0..b.len()).step_by(7) { let _ = snapgene::history(&b[..cut]); }
        // flip bytes inside the history packets
        let mut c = b.clone();
        for i in (0..c.len()).step_by(13) { c[i] ^= 0x5a; let _ = snapgene::history(&c); c[i] ^= 0x5a; }
    }
    assert!(snapgene::history(b"nope").is_err());
}
