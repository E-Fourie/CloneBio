//! Every character the UI can draw must exist in the fonts we load, in every weight and in the mono face. A character that is missing
//! is drawn as egui's tofu "?" (the owner saw one in front of every folder name: U+25B8 in a Latin-subset Inter). This reads each string and
//! char literal in `src/` (comments skipped), turns `\u{..}` escapes into characters, and asks the loaded fonts for each one.
use clonebio_app::theme;
use eframe::egui::{self, FontId, RawInput};
use std::collections::BTreeMap;

fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { rs_files(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
    }
}

/// The characters inside "..." and '...' literals of one source line (comment tail cut off first, outside of strings).
fn literal_chars(line: &str, found: &mut Vec<char>) {
    let b: Vec<char> = line.chars().collect();
    let (mut i, n) = (0, b.len());
    while i < n {
        match b[i] {
            '/' if i + 1 < n && b[i + 1] == '/' => return,
            '"' => {
                i += 1;
                while i < n && b[i] != '"' {
                    if b[i] == '\\' && i + 1 < n {
                        if b[i + 1] == 'u' && i + 2 < n && b[i + 2] == '{' {
                            let end = (i..n).find(|&k| b[k] == '}').unwrap_or(n - 1);
                            let hex: String = b[i + 3..end].iter().collect();
                            if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) { found.push(c) }
                            i = end + 1; continue;
                        }
                        i += 2; continue;
                    }
                    found.push(b[i]); i += 1;
                }
                i += 1;
            }
            '\'' if i + 2 < n && b[i + 2] == '\'' && b[i + 1] != '\\' => { found.push(b[i + 1]); i += 3 }
            '\'' if i + 3 < n && b[i + 1] == '\\' && b[i + 2] == 'u' && b[i + 3] == '{' => {
                let end = (i..n).find(|&k| b[k] == '}').unwrap_or(n - 1);
                let hex: String = b[i + 4..end].iter().collect();
                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) { found.push(c) }
                i = end + 1;
            }
            _ => i += 1,
        }
    }
}

#[test]
fn every_character_in_the_ui_strings_has_a_glyph() {
    let ctx = egui::Context::default();
    theme::install_bundled_fonts(&ctx);
    let _ = ctx.run(RawInput::default(), |_| {});
    let faces = [("regular", theme::font(13.0)), ("semibold", theme::semibold(13.0)), ("bold", theme::bold(13.0)), ("mono", theme::mono(12.0))];
    let mut files = vec![];
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    rs_files(&manifest.join("src"), &mut files);
    // strings the core crate hands to the UI (notes, warnings, labels) are drawn too
    rs_files(&manifest.join("../clonebio-core/src"), &mut files);
    let mut missing: BTreeMap<(char, &str), Vec<String>> = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for f in files {
        if f.file_name().is_some_and(|n| n == "i18n.rs") { continue } // a folding table for search, never drawn
        let text = std::fs::read_to_string(&f).unwrap();
        for (ln, line) in text.lines().enumerate() {
            let mut cs = vec![];
            literal_chars(line, &mut cs);
            for c in cs {
                if c.is_ascii() || c.is_control() || c.is_whitespace() || c == '\u{fffd}' || ('\u{200b}'..='\u{200f}').contains(&c) { continue } // spaces and zero-width marks are parsing tables, not drawn
                seen.insert(c);
                for (name, id) in &faces {
                    let id: &FontId = id;
                    if !ctx.fonts_mut(|fo| fo.has_glyph(id, c)) {
                        let v = missing.entry((c, name)).or_default();
                        if v.len() < 3 { v.push(format!("{}:{}", f.file_name().unwrap().to_string_lossy(), ln + 1)) }
                    }
                }
            }
        }
    }
    assert!(seen.len() > 25 && seen.contains(&'\u{2032}'), "the scanner should find the UI's non-ASCII characters, found {}", seen.len());
    assert!(missing.is_empty(), "characters with no glyph in the loaded fonts (they would show as \"?\"): {:#?}\nadd them to scripts/gen-fallback-font.py or use another character", missing.iter().map(|((c, face), w)| format!("{c:?} U+{:04X} in {face}: {w:?}", *c as u32)).collect::<Vec<_>>());
}

#[test]
fn the_glyphs_that_were_missing_before_are_there_now() {
    let ctx = egui::Context::default();
    theme::install_bundled_fonts(&ctx);
    let _ = ctx.run(RawInput::default(), |_| {});
    for c in "\u{25b8}\u{25be}\u{2032}\u{26a0}\u{2717}\u{24d8}\u{2702}\u{3b1}\u{3b2}\u{2080}\u{2081}\u{207a}\u{207b}\u{2713}\u{2260}".chars() {
        for id in [theme::font(13.0), theme::semibold(13.0), theme::bold(13.0)] {
            assert!(ctx.fonts_mut(|f| f.has_glyph(&id, c)), "U+{:04X} in {:?}", c as u32, id.family);
        }
    }
}
