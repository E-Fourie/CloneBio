//! Name and path rules for the two desktop systems, as pure functions (the platform is a parameter, so both can be tested
//! anywhere). Port of `main:app/js/core/pathrules.js`. A platform is any text; only `"win32"` is treated as Windows, as in the JS.
//!
//! JS `String.normalize('NFC')` is done by `nfc()` below without a Unicode library: Hangul syllables by arithmetic, and
//! every other composition by the table `data/nfc_pairs.json` (all base + combining mark pairs of the Basic Multilingual Plane
//! that compose, written from Node by `d415f88:scripts/parity/formats-misc.js`). Not done: reordering of marks that sit in the wrong
//! order, and compositions outside the BMP. For file names these are the rare cases.

use crate::numfmt::is_js_space as is_js_ws;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const SIDECAR: &str = ".clonebio";
pub const TEMP_PREFIX: &str = ".~clonebio-";
pub const SKIP_DIRS: [&str; 2] = ["node_modules", ".git"];
const WIN_MAX_PATH: usize = 260;

fn pairs() -> &'static HashMap<(u32, u32), u32> {
    static T: OnceLock<HashMap<(u32, u32), u32>> = OnceLock::new();
    T.get_or_init(|| {
        let v: Vec<[u32; 3]> = serde_json::from_str(include_str!("../data/nfc_pairs.json")).expect("nfc_pairs.json");
        v.into_iter().map(|[a, b, c]| ((a, b), c)).collect()
    })
}

/// Canonical composition (JS `normalize('NFC')`), within the limits in the module note.
pub fn nfc(s: &str) -> String {
    if s.is_ascii() { return s.to_string(); }
    let t = pairs();
    let mut out: Vec<u32> = Vec::with_capacity(s.len());
    for c in s.chars().map(|c| c as u32) {
        if let Some(&last) = out.last() {
            // Hangul: L + V, then LV + T
            if (0x1100..0x1113).contains(&last) && (0x1161..0x1176).contains(&c) {
                *out.last_mut().unwrap() = 0xAC00 + ((last - 0x1100) * 21 + (c - 0x1161)) * 28;
                continue;
            }
            if (0xAC00..0xD7A4).contains(&last) && (last - 0xAC00) % 28 == 0 && (0x11A8..0x11C3).contains(&c) {
                *out.last_mut().unwrap() = last + (c - 0x11A7);
                continue;
            }
            if let Some(&m) = t.get(&(last, c)) {
                *out.last_mut().unwrap() = m;
                continue;
            }
        }
        out.push(c);
    }
    out.into_iter().filter_map(char::from_u32).collect()
}

// JS `\s` (and `trim`): white space and line terminators.
// the characters JS `.` does not match
fn is_line_terminator(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') }
fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }
fn is_control(c: char) -> bool { c <= '\u{1f}' || c == '\u{7f}' }

// /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i
fn reserved(s: &str) -> bool {
    let (stem, rest) = match s.find('.') { Some(i) => (&s[..i], Some(&s[i + 1..])), None => (s, None) };
    let l = stem.to_ascii_lowercase();
    let b = l.as_bytes();
    let hit = matches!(l.as_str(), "con" | "prn" | "aux" | "nul")
        || (b.len() == 4 && (l.starts_with("com") || l.starts_with("lpt")) && (b'1'..=b'9').contains(&b[3]));
    if !hit { return false; }
    match rest { None => true, Some(r) => !r.chars().any(is_line_terminator) }
}

pub fn is_app_name(name: &str) -> bool { name == SIDECAR || name.starts_with(TEMP_PREFIX) }

/// Should a folder listing show this name at all? Hidden names, the app's own names, and version-control or package folders are not
/// sequence files.
pub fn listable(name: &str, is_dir: bool) -> bool {
    !name.is_empty() && !name.starts_with('.') && !is_app_name(name) && !(is_dir && SKIP_DIRS.contains(&name))
}

/// A safe file name (without folder) for a file the app creates; never empty. `max` defaults to 120 in the JS.
pub fn sanitise_name(text: Option<&str>, platform: &str, max: usize) -> String {
    let win = platform == "win32";
    let s = nfc(text.unwrap_or(""));
    let s: String = s.chars().map(|c| if is_control(c) { ' ' } else { c }).collect();
    let s: String = if win {
        s.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect()
    } else {
        s.chars().map(|c| if c == '/' || c == ':' { '_' } else { c }).collect()
    };
    // \s+ -> ' ', then trim
    let mut collapsed = String::new();
    let mut in_ws = false;
    for c in s.chars() {
        if is_js_ws(c) { if !in_ws { collapsed.push(' '); } in_ws = true; } else { collapsed.push(c); in_ws = false; }
    }
    let mut s = collapsed.trim_matches(is_js_ws).to_string();
    if win { s = s.trim_end_matches(['.', ' ']).to_string(); }
    s = s.trim_start_matches('.').to_string(); // never a hidden name
    if utf16_len(&s) > max {
        s = s.chars().take(max).collect::<String>().trim_matches(is_js_ws).to_string();
    }
    if win && reserved(&s) { s = format!("_{s}"); }
    if s.is_empty() { "Untitled".into() } else { s }
}

/// Is this a relative, '/'-separated path that stays inside its folder? The empty path is the folder itself.
pub fn check_rel(rel: &str) -> bool {
    if rel.is_empty() { return true; }
    if rel.contains(['\u{0}', '\\', ':']) || rel.starts_with('/') { return false; }
    rel.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// One text for "the same file" on a volume that ignores case and Unicode form.
pub fn path_key(p: &str, platform: &str) -> String {
    let mut s = nfc(p);
    if platform == "win32" {
        s = s.replace('/', "\\").trim_end_matches(['.', ' ']).to_string();
    }
    s.to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NameCheck {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
fn name_bad(r: &str) -> NameCheck { NameCheck { ok: false, reason: Some(r.to_string()) } }

/// Is this a name a file or folder may have on that system? (Text as a person or another program typed it.)
pub fn check_name(name: Option<&str>, platform: &str) -> NameCheck {
    let s = name.unwrap_or("");
    if s.is_empty() { return name_bad("The name is empty."); }
    if s.chars().any(is_control) { return name_bad("The name has a control character."); }
    if platform == "win32" {
        if s.chars().any(|c| "<>:\"/\\|?*".contains(c)) { return name_bad("A name cannot contain < > : \" / \\ | ? *"); }
        if s.ends_with('.') || s.ends_with(' ') { return name_bad("A name cannot end with a dot or a space."); }
        if reserved(s) { return name_bad(&format!("\"{s}\" is a name Windows keeps for itself.")); }
        if utf16_len(s) > 255 { return name_bad("The name is longer than 255 characters."); }
    } else {
        if s.contains(['/', ':']) { return name_bad("A name cannot contain / or :"); }
        if s.len() > 255 { return name_bad("The name is longer than 255 bytes."); }
    }
    if s == "." || s == ".." { return name_bad("That is not a name."); }
    NameCheck { ok: true, reason: None }
}

/// A name from a record or another system made safe for this one, keeping its extension (a short run of letters and digits).
///
/// The JS matches `/^(.*?)(\.[A-Za-z0-9]{1,8})?$/`, and `.` does not match a line break, so a name containing one gives a null match and
/// the JS throws a TypeError. That is a bug in the JS; it is reproduced as `Err` here so the caller can decide (never a panic).
pub fn safe_file_name(name: Option<&str>, platform: &str) -> Result<String, String> {
    let s = nfc(name.unwrap_or(""));
    if s.chars().any(is_line_terminator) {
        return Err("TypeError: Cannot read properties of null (reading '1')".into());
    }
    let (stem, ext) = match s.rfind('.') {
        Some(i) if (1..=8).contains(&(s.len() - i - 1)) && s[i + 1..].bytes().all(|b| b.is_ascii_alphanumeric()) => (&s[..i], &s[i..]),
        _ => (s.as_str(), ""),
    };
    let stem = sanitise_name(Some(if stem.is_empty() { "Untitled" } else { stem }), platform, 100);
    Ok(format!("{stem}{ext}"))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LengthCheck {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Is the whole path short enough to write? (Windows: the classic limit of 260.)
pub fn check_length(abs: &str, platform: &str) -> LengthCheck {
    if platform != "win32" || abs.starts_with("\\\\?\\") { return LengthCheck { ok: true, message: None }; }
    let n = utf16_len(abs);
    if n >= WIN_MAX_PATH {
        return LengthCheck { ok: false, message: Some(format!("The full path is {n} characters, and Windows can write at most {} in most places. Save it in a folder with a shorter path.", WIN_MAX_PATH - 1)) };
    }
    LengthCheck { ok: true, message: None }
}

/// The same path in the form that lifts the 260 limit on Windows (`\\?\` prefix); unchanged elsewhere and for short paths.
/// `C:\a\b` becomes `\\?\C:\a\b` and `\\server\share\x` becomes `\\?\UNC\server\share\x`.
pub fn long_path(abs: &str, platform: &str) -> String {
    if platform != "win32" || utf16_len(abs) < 240 || abs.starts_with("\\\\?\\") { return abs.to_string(); }
    let b = abs.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        return format!("\\\\?\\{}", abs.replace('/', "\\"));
    }
    if abs.starts_with("\\\\") {
        if let Some(c) = abs[2..].chars().next() {
            if c != '\\' && c != '?' { return format!("\\\\?\\UNC\\{}", abs[2..].replace('/', "\\")); }
        }
    }
    abs.to_string()
}
