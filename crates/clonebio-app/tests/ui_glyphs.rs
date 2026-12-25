//! The bundled fonts are Inter (Latin subset) and Hack. A character they lack is drawn as a "?" in the real window, which the offscreen
//! screenshots of earlier audits never showed. This keeps the characters found missing out of the tool views and dialogs' text.
//! (`scripts/ui-glyph-check.py` lists every character in the sources that the fonts lack.)
use std::path::Path;

const BANNED: &[char] = &['\u{26a0}', '\u{24d8}', '\u{2702}', '\u{2717}', '\u{3b1}', '\u{3b2}', '\u{2080}', '\u{2081}', '\u{207a}', '\u{207b}', '\u{25b6}', '\u{25c0}', '\u{25bc}', '\u{25b2}', '\u{2715}', '\u{25cf}'];

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { walk(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
    }
}

#[test]
fn view_and_dialog_text_uses_only_glyphs_the_fonts_have() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    for d in ["views", "glue"] { walk(&root.join(d), &mut files); }
    files.push(root.join("help_data.rs"));
    let mut bad = vec![];
    for f in files {
        // other agents own the map drawing and the folder pane; they have their own checks
        let s = f.to_string_lossy().replace('\\', "/");
        if s.contains("views/seqview") || s.contains("folderpane") { continue }
        for (i, l) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
            if l.trim_start().starts_with("//") { continue }
            if let Some(c) = l.chars().find(|c| BANNED.contains(c)) { bad.push(format!("{}:{}: U+{:04X}", s, i + 1, c as u32)); }
        }
    }
    assert!(bad.is_empty(), "characters the bundled fonts lack: {bad:#?}");
}
