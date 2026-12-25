//! The small path and file helpers the JS gets from `node:path` and `fs.realpathSync.native`.
//! All real-path work goes through [`real`], so one resolver is used everywhere (the Windows `\\?\` form is stripped, as Node's
//! native resolver does not return it). Platform-specific string work is kept in pure functions so it can be tested anywhere.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// `\\?\C:\x` becomes `C:\x` and `\\?\UNC\s\x` becomes `\\s\x`; anything else is returned as it is.
pub fn strip_verbatim(s: &str) -> String {
    if let Some(rest) = s.strip_prefix("\\\\?\\UNC\\") { return format!("\\\\{rest}") }
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        let b = rest.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' { return rest.to_string() }
    }
    s.to_string()
}

/// Keeps a helper program (PowerShell, attrib) from flashing a console window: the app has no console of its own on Windows, so each
/// child would otherwise open one. Does nothing on other systems.
pub fn no_window(c: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000 /* CREATE_NO_WINDOW */); }
    c
}

/// `fs.realpathSync.native(p)`, or `p` itself when it cannot be resolved (a path that is not there).
pub fn real(p: &Path) -> PathBuf {
    match std::fs::canonicalize(p) {
        Ok(r) => {
            if cfg!(windows) { PathBuf::from(strip_verbatim(&r.to_string_lossy())) } else { r }
        }
        Err(_) => p.to_path_buf(),
    }
}

/// [`real`] for a path that may have just been deleted: the folders above it are still resolved (a short Windows name such as `RUNNER~1`,
/// a symlinked temp folder), so a vanished file is still found under the same key it was recorded with while it existed.
pub fn real_or_parent(p: &Path) -> PathBuf {
    if std::fs::symlink_metadata(p).is_ok() { return real(p) }
    match (p.parent(), p.file_name()) {
        (Some(par), Some(name)) if !par.as_os_str().is_empty() => real_or_parent(par).join(name),
        _ => p.to_path_buf(),
    }
}

/// Like [`real`] but an error when the path cannot be resolved (`fs.realpath` in the JS where it is awaited).
pub fn real_strict(p: &Path) -> std::io::Result<PathBuf> {
    let r = std::fs::canonicalize(p)?;
    Ok(if cfg!(windows) { PathBuf::from(strip_verbatim(&r.to_string_lossy())) } else { r })
}

/// `path.resolve(p)`: absolute (against the current folder) and with `.` and `..` folded away, without touching the disk.
pub fn resolve(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() || p.has_root() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    normalize(&abs)
}

/// Folds `.` and `..` lexically.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out: Vec<Component> = vec![];
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => { out.pop(); }
                Some(Component::RootDir) | Some(Component::Prefix(_)) => {}
                _ => out.push(c),
            },
            _ => out.push(c),
        }
    }
    let mut r = PathBuf::new();
    for c in out { r.push(c.as_os_str()) }
    r
}

fn comp_key(c: &Component, ci: bool) -> OsString {
    if ci { OsString::from(c.as_os_str().to_string_lossy().to_lowercase()) } else { c.as_os_str().to_os_string() }
}

/// `path.relative(from, to)`; `ci` compares case-insensitively (what Node does on Windows).
pub fn relative(from: &Path, to: &Path, ci: bool) -> PathBuf {
    let (na, nb) = (normalize(from), normalize(to));
    let (a, b): (Vec<_>, Vec<_>) = (na.components().collect(), nb.components().collect());
    let mut i = 0;
    while i < a.len() && i < b.len() && comp_key(&a[i], ci) == comp_key(&b[i], ci) { i += 1 }
    // different drives: no relative path exists, Node returns the target
    if i == 0 && (matches!(a.first(), Some(Component::Prefix(_))) || matches!(b.first(), Some(Component::Prefix(_)))) { return to.to_path_buf() }
    let mut r = PathBuf::new();
    for _ in i..a.len() { r.push("..") }
    for c in &b[i..] { r.push(c.as_os_str()) }
    r
}

/// Is `full_real` strictly inside `root_real`? (`rel` not empty, not starting with `..`, not absolute.)
pub fn inside_of(root_real: &Path, full_real: &Path) -> bool {
    inside_of_ci(root_real, full_real, cfg!(windows))
}
pub fn inside_of_ci(root_real: &Path, full_real: &Path, ci: bool) -> bool {
    let rel = relative(root_real, full_real, ci);
    let s = rel.to_string_lossy();
    if s.is_empty() || rel.is_absolute() || rel.has_root() { return false }
    !matches!(rel.components().next(), Some(Component::ParentDir)) && !(s.starts_with("..") && s[2..].is_empty())
        && !rel.components().next().is_some_and(|c| matches!(c, Component::Prefix(_)))
}

/// `path.basename(p)`.
pub fn basename(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

/// `path.dirname(p)`.
pub fn dirname(p: &Path) -> PathBuf {
    match p.parent() {
        Some(d) if d.as_os_str().is_empty() => PathBuf::from("."),
        Some(d) => d.to_path_buf(),
        None => p.to_path_buf(),
    }
}

/// `path.extname(p).slice(1).toLowerCase()`.
pub fn ext_of(p: &str) -> String {
    let name = p.rsplit(['/', '\\']).next().unwrap_or("");
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// The relative path as `a/b/c` text.
pub fn to_slash(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

pub fn is_dir(p: &Path) -> bool { std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false) }
pub fn is_file(p: &Path) -> bool { std::fs::metadata(p).map(|m| m.is_file()).unwrap_or(false) }

pub fn mtime_ms(m: &std::fs::Metadata) -> f64 {
    match m.modified() {
        Ok(t) => match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_secs() as f64 * 1000.0 + d.subsec_nanos() as f64 / 1e6,
            Err(e) => -(e.duration().as_secs() as f64 * 1000.0 + e.duration().subsec_nanos() as f64 / 1e6),
        },
        Err(_) => 0.0,
    }
}

/// Base-36 text of a number (JS `n.toString(36)`).
pub fn base36(mut n: u64) -> String {
    if n == 0 { return "0".into() }
    let mut out = vec![];
    while n > 0 { out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]); n /= 36 }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/// Lower-case hex of bytes.
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

pub fn sha256(b: &[u8]) -> String { clonebio_core::sha256::sha256_hex(b) }

/// The Windows long-path form where the path is long enough to need it (see `pathrules::long_path`).
pub fn long(p: &Path, os: &str) -> PathBuf { PathBuf::from(clonebio_core::pathrules::long_path(&p.to_string_lossy(), os)) }

/// `Intl.Collator(undefined, { numeric: true }).compare` for file names: runs of digits compare as numbers, other text ignoring
/// case first (lower case before upper on a tie). Punctuation sorts before digits and digits before letters, as in the ICU rules.
pub fn natural_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = vec![];
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() { Some((k, t)) if *k == d => t.push(c), _ => out.push((d, c.to_string())) }
        }
        out
    }
    fn class(c: char) -> u8 { if c.is_alphabetic() { 2 } else if c.is_ascii_digit() { 1 } else { 0 } }
    fn plain(s: &str) -> String {
        // punctuation first, then letters ignoring case
        s.chars().map(|c| if class(c) == 0 { c } else { c.to_ascii_lowercase() }).collect()
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(cb.iter()) {
        let o = if x.0 && y.0 {
            let (tx, ty) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
            tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty))
        } else if x.0 != y.0 {
            let other = if x.0 { &y.1 } else { &x.1 };
            let punct_first = other.chars().next().is_some_and(|c| class(c) == 0);
            // a digit run against text: punctuation comes before the digits, letters after
            if (x.0 && !punct_first) || (y.0 && punct_first) { Less } else { Greater }
        } else {
            let (px, py) = (plain(&x.1), plain(&y.1));
            px.chars().map(|c| (class(c), c)).cmp(py.chars().map(|c| (class(c), c)))
        };
        if o != Equal { return o }
    }
    let o = ca.len().cmp(&cb.len());
    if o != Equal { return o }
    clonebio_core::enzymes::locale_compare(a, b)
}
