//! ApE (A plasmid Editor, `.ape`) and Vector NTI text exports: both are GenBank files with private qualifiers.
//!
//! ApE keeps a feature's colour in `/ApEinfo_fwdcolor` and `/ApEinfo_revcolor` (and its label in `/ApEinfo_label`); pStash's
//! GenBank codec (MIT, see NOTICE.md) reads and writes the same two colour qualifiers, and the GenBank reader here has always kept
//! them as the feature's colour. This module adds the writer that puts them in for every feature, the colour text conversion, and
//! the sniffers that name the file's program. Vector NTI's text export is plain GenBank with `/vntifkey` qualifiers: read as
//! GenBank, written as GenBank (Vector NTI opens it).
//!
//! Not done: ApE's `/ApEinfo_graphicformat` arrow drawing instructions are kept as read but never made up, because no sample file
//! or description of them could be checked. Tk colour names other than the eight primary ones are left as the file wrote them
//! (pStash's name table lists `green` as the CSS green, but Tk's is `#00ff00`, so that table was not copied).

use crate::formats::{write_genbank, Doc, WriteOpts};

pub fn is_ape(text: &str) -> bool { text.contains("/ApEinfo_") }
pub fn is_vnti(text: &str) -> bool { text.contains("/vntifkey=") || text.contains("VNTNAME|") || text.contains("Vector NTI") }

/// A colour as `#rrggbb` (lower case): `#rgb` / `#rrggbb` text, `rgb(r,g,b)`, `r,g,b` (the DNA Strider form) or one of the eight
/// names whose value is the same in Tk, X11 and CSS. Anything else is `None` (kept as the file wrote it).
pub fn resolve_colour(raw: &str) -> Option<String> {
    let t = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if let Some(h) = t.strip_prefix('#') {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) { return None }
        return match h.len() {
            6 => Some(format!("#{}", h.to_ascii_lowercase())),
            3 => { let b: Vec<char> = h.to_ascii_lowercase().chars().collect(); Some(format!("#{0}{0}{1}{1}{2}{2}", b[0], b[1], b[2])) }
            _ => None,
        };
    }
    let inner = t.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')).unwrap_or(t);
    let n: Vec<&str> = inner.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
    if n.len() == 3 && n.iter().all(|x| x.bytes().all(|b| b.is_ascii_digit())) {
        let v: Option<Vec<u8>> = n.iter().map(|x| x.parse::<u8>().ok()).collect();
        return v.map(|v| format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2]));
    }
    Some(match t.to_ascii_lowercase().as_str() {
        "red" => "#ff0000", "green" => "#00ff00", "blue" => "#0000ff", "yellow" => "#ffff00",
        "cyan" => "#00ffff", "magenta" => "#ff00ff", "white" => "#ffffff", "black" => "#000000",
        _ => return None,
    }.into())
}

/// Turns the colour of every feature that read as text other than `#rrggbb` into `#rrggbb` where it can be resolved, and back to the
/// feature type's own colour where it cannot, so the screen never gets a colour it cannot draw.
pub fn normalise_colours(docs: &mut [Doc]) {
    for d in docs {
        for f in &mut d.features {
            let Some(c) = f.color.clone() else { continue };
            let ok = c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
            if ok { continue }
            f.color = Some(resolve_colour(&c).unwrap_or_else(|| crate::formats::color_for_type(&f.r#type).to_string()));
        }
    }
}

/// A copy of the document in which every feature carries `/ApEinfo_fwdcolor` and `/ApEinfo_revcolor` set to its colour.
pub fn with_ape_colours(doc: &Doc) -> Doc {
    let mut d = doc.clone();
    for f in &mut d.features {
        if f.r#type == "source" { continue }
        let col = f.color.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| crate::formats::color_for_type(&f.r#type).to_string());
        f.qualifiers.set("ApEinfo_fwdcolor", vec![col.clone()]);
        f.qualifiers.set("ApEinfo_revcolor", vec![col]);
        f.q_order = None;
    }
    d
}

/// Writes ApE's file: GenBank with the colour qualifiers on every feature.
pub fn write(doc: &Doc, opts: &mut WriteOpts) -> String { write_genbank(&with_ape_colours(doc), opts) }
