//! Sync conflicts, on the host side. Port of `main:electron/conflicts-host.js`. When a sync tool or a shared drive finds two versions of
//! one file, it leaves an extra copy beside it ("x (conflicted copy).gb", "x-DESKTOP-ABC.gb", "x (1).gb"). This finds such pairs (the
//! name rules are in `clonebio_store::conflictnames`), describes how the two differ (`clonebio_store::seqcompare`) and carries out the
//! person's choice. It decides nothing by itself and never merges:
//!
//!   [`ConflictsHost::siblings`]      what `file` is a copy of (when it is one), and the copies made of `file`
//!   [`ConflictsHost::describe`]      how the two differ
//!   [`ConflictsHost::keep_original`] the copy goes to the trash; the original is not touched
//!   [`ConflictsHost::use_copy`]      the original is replaced by the copy's bytes (the old version is first kept as a backup, and the
//!                                    replacement checks that the original is still what was just read), then the copy goes to the trash
//! Only files in folders the person has granted are looked at; the page passes paths and the host checks them with `allows`.

use crate::drafts::TrashFn;
use crate::error::{HostError, Result};
use crate::fsutil::{basename, mtime_ms, natural_compare, sha256};
use crate::savefile::{save_file_safely, SaveOpts, SaveResult, Session};
use clonebio_core::{formats, pathrules::nfc};
use clonebio_store::conflictnames as CN;
use clonebio_store::diskstamp::Stamp;
use clonebio_store::seqcompare as SC;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const COMPARE_MAX: u64 = 50 * 1024 * 1024;

pub type AllowsFn = Arc<dyn Fn(&Path) -> bool + Send + Sync>;
/// `savefile.saveFileSafely`; a test can wrap it.
pub type SaveFn = Arc<dyn for<'a> Fn(&Path, &[u8], SaveOpts<'a>) -> SaveResult + Send + Sync>;

pub struct ConflictsHost {
    pub allows: Option<AllowsFn>,
    pub trash: TrashFn,
    pub save: SaveFn,
    pub backup_dir: Option<PathBuf>,
    pub session: Arc<Session>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sibling { pub path: PathBuf, pub name: String, pub kind: String, pub strong: bool }

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Siblings { pub original: Option<Sibling>, pub copies: Vec<Sibling> }

#[derive(Debug, Clone, PartialEq)]
pub struct FileFacts { pub name: String, pub size: f64, pub mtime_ms: f64 }

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Description { pub a: Option<FileFacts>, pub b: Option<FileFacts>, pub lines: Vec<String>, pub comparable: bool, pub identical: bool }

#[derive(Debug, Clone, PartialEq)]
pub struct Replaced { pub replaced: PathBuf, pub backup: Option<PathBuf>, pub stamp: Stamp, pub trashed: PathBuf }

fn fold(s: &str) -> String { nfc(s).to_lowercase() }

impl ConflictsHost {
    /// A host that saves with [`save_file_safely`].
    pub fn new(allows: Option<AllowsFn>, trash: TrashFn, backup_dir: Option<PathBuf>, session: Arc<Session>) -> Self {
        ConflictsHost { allows, trash, save: Arc::new(save_file_safely), backup_dir, session }
    }
    fn ok(&self, p: &Path) -> bool { !p.as_os_str().is_empty() && self.allows.as_ref().is_none_or(|a| a(p)) }

    fn names_in(dir: &Path) -> Vec<String> {
        let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
        rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink())).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
    }

    pub fn siblings(&self, file: &Path) -> Siblings {
        if !self.ok(file) { return Siblings::default() }
        let dir = crate::fsutil::dirname(file);
        let name = basename(file);
        let found = CN::find_conflicts(&Self::names_in(&dir));
        let mine = found.iter().find(|(n, _)| fold(n) == fold(&name));
        let original = mine.and_then(|(_, c)| c.original.as_ref().map(|o| Sibling { path: dir.join(o), name: o.clone(), kind: c.kind.to_string(), strong: c.strong }));
        let mut copies: Vec<Sibling> = vec![];
        for (n, c) in &found {
            if let Some(o) = &c.original { if fold(o) == fold(&name) && fold(n) != fold(&name) { copies.push(Sibling { path: dir.join(n), name: n.clone(), kind: c.kind.to_string(), strong: c.strong }) } }
        }
        copies.sort_by(|a, b| natural_compare(&a.name, &b.name));
        Siblings { original, copies }
    }

    fn stat(p: &Path) -> Option<(u64, f64)> { let m = std::fs::metadata(p).ok()?; if m.is_file() { Some((m.len(), mtime_ms(&m))) } else { None } }

    pub fn describe(&self, original: &Path, copy: &Path) -> Description {
        let (a, b) = (Self::stat(original), Self::stat(copy));
        let mut out = Description {
            a: a.map(|(s, m)| FileFacts { name: basename(original), size: s as f64, mtime_ms: m }),
            b: b.map(|(s, m)| FileFacts { name: basename(copy), size: s as f64, mtime_ms: m }),
            ..Default::default()
        };
        let (Some(a), Some(b)) = (a, b) else { out.lines.push("One of the two files is no longer there.".into()); return out };
        if a.0 > COMPARE_MAX || b.0 > COMPARE_MAX { out.lines.push("The files are too big to compare here.".into()); return out }
        let (Ok(ba), Ok(bb)) = (std::fs::read(original), std::fs::read(copy)) else { out.lines.push("One of the two files could not be read.".into()); return out };
        if sha256(&ba) == sha256(&bb) {
            out.identical = true;
            out.comparable = true;
            out.lines.push("The two files are exactly the same, byte for byte.".into());
            return out;
        }
        if let (Ok(pa), Ok(pb)) = (formats::parse(&basename(original), &ba, None), formats::parse(&basename(copy), &bb, None)) {
            if !pa.docs.is_empty() && !pb.docs.is_empty() {
                let (da, db) = (serde_json::to_value(&pa.docs[0]).unwrap(), serde_json::to_value(&pb.docs[0]).unwrap());
                let cmp = SC::compare_docs(&da, &db);
                out.comparable = true;
                out.identical = cmp.identical;
                out.lines.extend(SC::describe(&cmp, Some(("the original", "the copy"))));
                if pa.docs.len() != pb.docs.len() { out.lines.push(format!("They hold different numbers of records ({} and {}); only the first record is compared.", pa.docs.len(), pb.docs.len())) }
                else if pa.docs.len() > 1 { out.lines.push(format!("Only the first of the {} records is compared.", pa.docs.len())) }
                if cmp.identical { out.lines.push("The files differ only in how they are written (spacing, line ends or header text).".into()) }
                return out;
            }
        }
        out.lines.push("One of the files could not be read as a sequence, so they cannot be compared here. You can open both and look.".into());
        out
    }

    pub fn keep_original(&self, copy: &Path) -> Result<PathBuf> {
        if !self.ok(copy) || Self::stat(copy).is_none() { return Err(HostError::new("That file is not available.")) }
        (self.trash)(copy).map_err(HostError::new)?;
        Ok(copy.to_path_buf())
    }

    pub fn use_copy(&self, original: &Path, copy: &Path) -> Result<Replaced> {
        if !self.ok(original) || !self.ok(copy) || Self::stat(original).is_none() || Self::stat(copy).is_none() { return Err(HostError::new("Those files are not available.")) }
        let bytes = std::fs::read(copy)?;
        let cur = std::fs::read(original)?;
        let st = std::fs::metadata(original)?;
        let r = (self.save)(original, &bytes, SaveOpts {
            baseline: Some(Stamp { size: st.len() as f64, mtime_ms: mtime_ms(&st), sha256: Some(sha256(&cur)) }),
            backup_dir: self.backup_dir.clone(),
            session: Some(&self.session),
            ..Default::default()
        });
        if r.status != "ok" {
            let msg = if r.status == "conflict" { "The original changed while you were choosing, so nothing was replaced.".to_string() } else { r.message.clone().unwrap_or_else(|| format!("The original could not be replaced ({}).", r.status)) };
            return Err(HostError::with_status(msg, &r.status));
        }
        (self.trash)(copy).map_err(HostError::new)?;
        Ok(Replaced { replaced: original.to_path_buf(), backup: r.backup, stamp: r.stamp.unwrap(), trashed: copy.to_path_buf() })
    }
}
