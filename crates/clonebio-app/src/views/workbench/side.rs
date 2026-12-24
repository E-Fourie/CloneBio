//! The notes, attachments and named versions of a sequence, kept in the hidden `.clonebio` folder beside its file (`sidecarApi` and
//! `versionsApi` of app.js, over `clonebio_host::sidecar`). Shown under the History table. Everything here is synchronous and small:
//! a note or a listing is a few files.
use crate::native::Native;
use clonebio_core::formats::{self, Doc};
use clonebio_host::{dialogs::{OpenDialog, SaveDialog}, sidecar::{who, NamedVersion}};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc};

/// What the application tells the workbench about its file (set each frame by the workbench from the glue's tables).
#[derive(Clone)]
pub struct SideCtx { pub native: Arc<Native>, pub path: PathBuf, pub seq_id: Option<String> }

#[derive(Default)]
pub struct Side {
    pub note: String,
    pub version_name: String,
    pub items: Vec<Value>,
    pub ident: String,
    pub no_file: bool,
    pub message: Option<String>,
    key: Option<(PathBuf, u64)>,
    pub gen: u64,
    /// A version chosen to restore, read back as a document.
    pub restore: Option<(String, Doc)>,
}

fn s(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_string() }

impl Side {
    pub fn bump(&mut self) { self.gen += 1; }

    fn parts(c: &SideCtx) -> Option<(clonebio_host::sidecar::Loc, Value, Value)> {
        let loc = c.native.sidecar.locate(&c.path)?;
        let (sha, _) = c.native.sidecar.hash_file(&c.path).ok()?;
        let (owner, who, _) = c.native.sidecar.owner_for(&loc, &c.path, c.seq_id.as_deref(), &sha);
        Some((loc, owner, who))
    }

    /// Reads the listing again when the file or a change made it stale.
    pub fn refresh(&mut self, c: Option<&SideCtx>) {
        let Some(c) = c else { self.no_file = true; self.items.clear(); self.ident.clear(); return };
        if self.key.as_ref() == Some(&(c.path.clone(), self.gen)) { return }
        self.key = Some((c.path.clone(), self.gen));
        self.no_file = false;
        self.ident = match &c.seq_id { Some(id) => format!("Identifier {id}"), None => "No identifier yet. One is added the first time you save.".into() };
        self.items = match Self::parts(c) { Some((loc, _, w)) if loc.exists => c.native.sidecar.for_owner(&loc.dir, &w).0, _ => vec![] };
    }

    fn with_dir<R>(&mut self, c: &SideCtx, f: impl FnOnce(&Native, &std::path::Path, &Value) -> Result<R, String>) -> Option<R> {
        let Some((loc, owner, _)) = Self::parts(c) else { self.message = Some("Save this sequence inside a folder you have opened to keep notes and files with it.".into()); return None };
        let loc = match c.native.sidecar.ensure(loc, None) { Ok(l) => l, Err(e) => { self.message = Some(e.message); return None } };
        match f(&c.native, &loc.dir, &owner) { Ok(r) => { self.bump(); Some(r) } Err(e) => { self.message = Some(e); None } }
    }

    pub fn add_note(&mut self, c: &SideCtx, text: &str) -> bool {
        self.with_dir(c, |n, dir, owner| n.sidecar.add_note(dir, owner, "", text).map(|_| ()).map_err(|e| e.message)).is_some()
    }
    pub fn attach(&mut self, c: &SideCtx) {
        let Some(p) = c.native.dialogs.open_dialog(&OpenDialog { title: Some("Attach a file".into()), directory: false, multi: false, filters: vec![] }).and_then(|v| v.into_iter().next()) else { return };
        if self.with_dir(c, |n, dir, owner| n.sidecar.add_attachment(dir, owner, &p, "").map(|_| ()).map_err(|e| e.message)).is_some() { self.message = Some("Attached the file.".into()); }
    }
    pub fn open_attachment(&mut self, c: &SideCtx, id: &str) {
        let Some((loc, _, _)) = Self::parts(c) else { return };
        match c.native.sidecar.read_attachment(&loc.dir, id) {
            Ok((rec, bytes)) => {
                let tmp = std::env::temp_dir().join(format!("CloneBio-{}", s(&rec, "fileName").replace(['/', '\\'], "_")));
                if std::fs::write(&tmp, bytes).is_ok() { if let Some(e) = c.native.dialogs.open_path(&tmp) { self.message = Some(e) } } else { self.message = Some("The file could not be opened.".into()) }
            }
            Err(e) => self.message = Some(e.message),
        }
    }
    pub fn save_copy(&mut self, c: &SideCtx, id: &str) {
        let Some((loc, _, _)) = Self::parts(c) else { return };
        match c.native.sidecar.read_attachment(&loc.dir, id) {
            Ok((rec, bytes)) => {
                let name = s(&rec, "fileName");
                if let Some(p) = c.native.dialogs.save_dialog(&SaveDialog { default_path: name.clone(), filters: vec![] }) {
                    self.message = Some(match std::fs::write(&p, bytes) { Ok(()) => format!("Saved {name}."), Err(e) => format!("Could not save: {e}") });
                }
            }
            Err(e) => self.message = Some(e.message),
        }
    }
    pub fn remove(&mut self, c: &SideCtx, id: &str) {
        let Some((loc, _, _)) = Self::parts(c) else { return };
        let trash = |p: &std::path::Path| c.native.dialogs.trash_item(p).map_err(std::io::Error::other);
        match c.native.sidecar.remove_attachment(&loc.dir, id, Some(&trash)) { Ok(r) => { self.message = Some(format!("Removed {}. It is in the trash.", r.file_name)); self.bump(); } Err(e) => self.message = Some(e.message) }
    }
    pub fn save_version(&mut self, c: &SideCtx, name: &str, doc: &Doc) -> bool {
        let text = formats::write_genbank(doc, &mut Default::default());
        let v = NamedVersion { name: name.to_string(), text, note: None, length: doc.seq.chars().count() as f64, features: doc.features.len() as f64 };
        self.with_dir(c, |n, dir, owner| n.sidecar.add_version(dir, owner, &v).map(|_| ()).map_err(|e| e.message)).is_some()
    }
    /// Read a named version back as a document, for the workbench to put in as one step of its history.
    pub fn read_version(&mut self, c: &SideCtx, id: &str) -> Option<Doc> {
        let (loc, _, _) = Self::parts(c)?;
        match c.native.sidecar.read_version(&loc.dir, id) {
            Ok((_, text)) => formats::parse_genbank(&text).into_iter().next().or_else(|| { self.message = Some("That version could not be read.".into()); None }),
            Err(e) => { self.message = Some(e.message); None }
        }
    }
    #[allow(dead_code)]
    pub fn who_of(id: Option<&str>) -> Value { who(id, None) }
}
