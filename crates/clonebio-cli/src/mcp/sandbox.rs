//! The path policy of the MCP server. A file argument is accepted only when it resolves, after following links, to a place inside
//! one of the folders the user named with `--root`. `..` is refused outright (not resolved), so a path that merely looks inside
//! never reaches the file system. Writes are off unless `--allow-write` is given, go only to a new file beside no existing one
//! (an existing file is never replaced) and only inside a root.
use std::path::{Component, Path, PathBuf};

pub struct ToolErr { pub code: &'static str, pub message: String }
pub fn err(code: &'static str, message: impl Into<String>) -> ToolErr { ToolErr { code, message: message.into() } }

/// `\\?\C:\x` becomes `C:\x` and `\\?\UNC\s\x` becomes `\\s\x` (what Windows `canonicalize` returns, which must not reach a message or a tool result).
pub fn strip_verbatim(s: &str) -> String {
    if let Some(rest) = s.strip_prefix("\\\\?\\UNC\\") { return format!("\\\\{rest}") }
    if let Some(rest) = s.strip_prefix("\\\\?\\") { let b = rest.as_bytes(); if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' { return rest.to_string() } }
    s.to_string()
}
/// `std::fs::canonicalize`, without the Windows verbatim prefix (the same form for the roots and for the files, so the inside-check agrees).
fn canon(p: &Path) -> std::io::Result<PathBuf> {
    let r = std::fs::canonicalize(p)?;
    Ok(if cfg!(windows) { PathBuf::from(strip_verbatim(&r.to_string_lossy())) } else { r })
}

/// [`canon`] for a path that may not exist: the deepest folder that does exist is resolved and the missing tail put back on, so a path that
/// is not there can still be judged inside or outside a root (a short Windows name, a symlinked temp folder) without being opened.
fn canon_lenient(p: &Path) -> PathBuf {
    if let Ok(r) = canon(p) { return r }
    match (p.parent(), p.file_name()) {
        (Some(par), Some(name)) if !par.as_os_str().is_empty() => canon_lenient(par).join(name),
        _ => p.to_path_buf(),
    }
}

pub struct Sandbox { roots: Vec<PathBuf>, pub allow_write: bool, pub max_file_bytes: u64 }

impl Sandbox {
    pub fn new(roots: &[String], allow_write: bool, max_file_bytes: u64) -> Result<Sandbox, String> {
        let mut out = Vec::new();
        for r in roots {
            let p = canon(Path::new(r)).map_err(|e| format!("--root {r}: {e}"))?;
            if !p.is_dir() { return Err(format!("--root {r} is not a folder.")) }
            out.push(p);
        }
        Ok(Sandbox { roots: out, allow_write, max_file_bytes })
    }
    pub fn roots(&self) -> &[PathBuf] { &self.roots }

    /// Lexical checks that need no file system: no NUL, no `..`.
    fn clean(&self, p: &str) -> Result<PathBuf, ToolErr> {
        if p.is_empty() || p.contains('\0') { return Err(err("PATH_REFUSED", "The path is empty or has a NUL character.")) }
        let path = Path::new(p);
        if path.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(err("PATH_REFUSED", "Paths with \"..\" are refused. Give a path inside the allowed folder."));
        }
        if self.roots.is_empty() { return Err(err("NO_ROOT", "No folder is allowed: start the server with --root <folder>.")) }
        // a rooted path with no drive letter ("/etc/passwd" on Windows) is not relative to the folder either: it names a place on the current drive
        Ok(if path.is_absolute() || path.has_root() { path.to_path_buf() } else { self.roots[0].join(path) })
    }
    fn inside(&self, p: &Path) -> bool { self.roots.iter().any(|r| p.starts_with(r)) }

    /// A file to read: it must exist, be a regular file inside a root and not be larger than the size limit.
    pub fn read_path(&self, p: &str) -> Result<PathBuf, ToolErr> {
        let full = self.clean(p)?;
        let real = canon(&full).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound {
            // a missing file outside the folders is refused, not reported missing: whether it exists is none of the caller's business
            if !self.inside(&canon_lenient(&full)) { return err("PATH_REFUSED", format!("{p} is outside the allowed folder(s).")) }
            err("NOT_FOUND", format!("No such file: {p}")) } else { err("READ_FAILED", format!("Could not open {p}: {e}")) })?;
        if !self.inside(&real) { return Err(err("PATH_REFUSED", format!("{p} is outside the allowed folder(s)."))) }
        let m = std::fs::metadata(&real).map_err(|e| err("READ_FAILED", e.to_string()))?;
        if !m.is_file() { return Err(err("NOT_FILE", format!("{p} is not a file."))) }
        if m.len() > self.max_file_bytes { return Err(err("TOO_LARGE", format!("{p} is {} bytes; the limit is {} (--max-file-mb).", m.len(), self.max_file_bytes))) }
        Ok(real)
    }

    pub fn read_bytes(&self, p: &str) -> Result<(PathBuf, Vec<u8>), ToolErr> {
        let real = self.read_path(p)?;
        let b = std::fs::read(&real).map_err(|e| err("READ_FAILED", format!("Could not read {p}: {e}")))?;
        Ok((real, b))
    }

    /// Writes `bytes` to a new file at `p`. Never replaces a file; never writes outside a root; refused unless writes are on.
    pub fn write_new(&self, p: &str, bytes: &[u8]) -> Result<PathBuf, ToolErr> {
        if !self.allow_write { return Err(err("WRITE_DISABLED", "Writing is off. The user must start the server with --allow-write to let a tool create a file.")) }
        let full = self.clean(p)?;
        let name = full.file_name().ok_or_else(|| err("PATH_REFUSED", "The output path has no file name."))?.to_owned();
        let parent = full.parent().ok_or_else(|| err("PATH_REFUSED", "The output path has no folder."))?;
        let parent = canon(parent).map_err(|_| if self.inside(&canon_lenient(parent)) { err("NOT_FOUND", "The output folder does not exist.") } else { err("PATH_REFUSED", format!("{p} is outside the allowed folder(s).")) })?;
        if !self.inside(&parent) { return Err(err("PATH_REFUSED", format!("{p} is outside the allowed folder(s)."))) }
        let target = parent.join(name);
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists { err("EXISTS", format!("{p} already exists; the server never replaces a file. Choose a new name.")) } else { err("WRITE_FAILED", format!("Could not create {p}: {e}")) }
        })?;
        f.write_all(bytes).map_err(|e| err("WRITE_FAILED", format!("Could not write {p}: {e}")))?;
        Ok(target)
    }
}

#[cfg(test)]
mod winpath_tests {
    use super::strip_verbatim;
    #[test]
    fn verbatim_prefix_is_removed() {
        assert_eq!(strip_verbatim(r"\\?\C:\Users\me\a.gb"), r"C:\Users\me\a.gb");
        assert_eq!(strip_verbatim(r"\\?\UNC\srv\share\a.gb"), r"\\srv\share\a.gb");
        assert_eq!(strip_verbatim(r"\\?\Volume{1234}\a"), r"\\?\Volume{1234}\a");
        assert_eq!(strip_verbatim("/home/me/a.gb"), "/home/me/a.gb");
    }
}
