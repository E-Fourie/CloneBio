//! The trace viewer and the Sanger tool take SCF and ZTR files the way they take .ab1 (the files are io_lib's, see
//! crates/clonebio-core/tests/fixtures/tracefiles/SOURCES.md).
use clonebio_app::views::align::{sanger::*, trace::*};

fn file(n: &str) -> Vec<u8> { std::fs::read(format!("{}/../clonebio-core/tests/fixtures/tracefiles/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

#[test]
fn trace_view_opens_scf_and_ztr() {
    for n in ["tiny-v3.scf", "tiny-v2.scf", "tiny-2.ztr"] {
        TraceView::from_bytes(n, &file(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
    }
    assert!(TraceView::from_bytes("x.scf", b".scf").is_err());
}

#[test]
fn sanger_tool_adds_scf_and_ztr_files() {
    let mut s = SangerModel::default();
    s.add_trace_files(&[("a.scf".into(), file("tiny-v3.scf")), ("b.ztr".into(), file("tiny-3.ztr")), ("bad.scf".into(), b".scf....".to_vec())]);
    assert_eq!(s.added.len(), 2);
    assert!(s.note.contains("bad.scf"));
}
