//! `roots.json`: the folders and single files the person chose in a native dialog (or opened by double-click). Only the host writes
//! it, never the page. It is what lets a restored tab be saved straight away and a folder bench be listed again after a restart,
//! while a page still cannot name any path of its own. Port of `main:electron/roots.js`.
//!
//! ```text
//! { "kind": "roots", "schema": 1, "folders": [{ "rootId": "r-…", "path": "/abs/dir" }], "files": ["/abs/file.gb", …] }
//! ```
//! Paths are judged on their real location (a link that leaves a granted folder does not count).

use crate::atomic::write_file_atomic;
use crate::fsutil::{self, basename, real};
use crate::portable::PathMap;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const MAX_FILES: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub root_id: String,
    pub path: PathBuf,
    /// Any other fields the file carried, kept as they were.
    pub extra: Map<String, Value>,
}

/// What the page is told about a folder.
#[derive(Debug, Clone, PartialEq)]
pub struct FolderInfo { pub root_id: String, pub path: PathBuf, pub name: String, pub exists: bool }

fn info_of(f: &Folder, exists: bool) -> FolderInfo {
    let name = basename(&f.path);
    FolderInfo { root_id: f.root_id.clone(), path: f.path.clone(), name: if name.is_empty() { f.path.to_string_lossy().into_owned() } else { name }, exists }
}

#[derive(Default)]
struct State { folders: Vec<Folder>, files: Vec<PathBuf> }

struct Inner {
    file: PathBuf,
    map: PathMap,
    mint: Box<dyn Fn() -> String + Send + Sync>,
    state: Mutex<State>,
}

/// Cheap to clone: the folder service, the sidecar and the identity check all share one set of grants.
#[derive(Clone)]
pub struct Roots(Arc<Inner>);

impl Roots {
    /// `file`: where roots.json lives. `mint`: new identifiers. `map`: the portable exe's path mapping ([`PathMap::identity`] otherwise).
    pub fn new(file: &Path, mint: impl Fn() -> String + Send + Sync + 'static, map: PathMap) -> Roots {
        Roots(Arc::new(Inner { file: file.to_path_buf(), map, mint: Box::new(mint), state: Mutex::new(State::default()) }))
    }
    /// The usual place: `<user data>/roots.json`, identifiers from the platform.
    pub fn for_platform(p: &crate::platform::Platform, map: PathMap) -> Roots {
        let pl = p.clone();
        Roots::new(&p.user_data().join("roots.json"), move || pl.mint_id(), map)
    }

    /// Reads roots.json (a damaged or missing one grants nothing).
    pub fn load(&self) -> &Self {
        let mut s = State::default();
        if let Ok(text) = std::fs::read(&self.0.file) {
            if let Ok(j) = serde_json::from_slice::<Value>(&text) {
                if j.get("kind").and_then(Value::as_str) == Some("roots") && j.get("schema").and_then(Value::as_i64) == Some(1) {
                    if let Some(a) = j.get("folders").and_then(Value::as_array) {
                        for f in a {
                            let (Some(p), Some(id)) = (f.get("path").and_then(Value::as_str), f.get("rootId").and_then(Value::as_str)) else { continue };
                            let mut extra = Map::new();
                            if let Some(o) = f.as_object() { for (k, v) in o { if k != "path" && k != "rootId" { extra.insert(k.clone(), v.clone()); } } }
                            s.folders.push(Folder { root_id: id.into(), path: self.0.map.map_in_path(p), extra });
                        }
                    }
                    if let Some(a) = j.get("files").and_then(Value::as_array) {
                        let all: Vec<PathBuf> = a.iter().filter_map(Value::as_str).map(|p| self.0.map.map_in_path(p)).collect();
                        s.files = all[all.len().saturating_sub(MAX_FILES)..].to_vec();
                    }
                }
            }
        }
        *self.0.state.lock().unwrap() = s;
        self
    }

    fn persist(&self, s: &State) {
        let folders: Vec<Value> = s.folders.iter().map(|f| {
            let mut m = Map::new();
            m.insert("rootId".into(), json!(f.root_id));
            m.insert("path".into(), json!(self.0.map.map_out_path(&f.path)));
            for (k, v) in &f.extra { m.insert(k.clone(), v.clone()); }
            Value::Object(m)
        }).collect();
        let files: Vec<Value> = s.files.iter().map(|p| json!(self.0.map.map_out_path(p))).collect();
        let text = serde_json::to_string_pretty(&json!({ "kind": "roots", "schema": 1, "folders": folders, "files": files })).unwrap() + "\n";
        // grants then last for this run only if this fails
        let _ = (|| -> std::io::Result<()> {
            if let Some(d) = self.0.file.parent() { std::fs::create_dir_all(d)? }
            write_file_atomic(&self.0.file, text.as_bytes())
        })();
    }

    pub fn folders(&self) -> Vec<FolderInfo> {
        self.0.state.lock().unwrap().folders.iter().map(|f| info_of(f, f.path.exists())).collect()
    }
    pub fn add_folder(&self, p: &Path) -> Folder {
        let mut s = self.0.state.lock().unwrap();
        let r = real(&fsutil::resolve(p));
        if let Some(have) = s.folders.iter().find(|f| real(&f.path) == r) { return have.clone() }
        let f = Folder { root_id: format!("r-{}", (self.0.mint)()), path: fsutil::resolve(p), extra: Map::new() };
        s.folders.push(f.clone());
        self.persist(&s);
        f
    }
    pub fn remove_folder(&self, root_id: &str) {
        let mut s = self.0.state.lock().unwrap();
        s.folders.retain(|f| f.root_id != root_id);
        self.persist(&s);
    }
    pub fn relocate(&self, root_id: &str, p: &Path) -> Option<FolderInfo> {
        let mut s = self.0.state.lock().unwrap();
        let f = s.folders.iter_mut().find(|x| x.root_id == root_id)?;
        f.path = fsutil::resolve(p);
        let out = info_of(f, true);
        self.persist(&s);
        Some(out)
    }
    pub fn folder(&self, root_id: &str) -> Option<Folder> { self.0.state.lock().unwrap().folders.iter().find(|f| f.root_id == root_id).cloned() }
    pub fn folder_by_path(&self, p: &Path) -> Option<Folder> {
        let r = real(&fsutil::resolve(p));
        self.0.state.lock().unwrap().folders.iter().find(|f| real(&f.path) == r).cloned()
    }
    pub fn add_file(&self, p: &Path) {
        let mut s = self.0.state.lock().unwrap();
        let full = fsutil::resolve(p);
        if s.files.contains(&full) { return }
        s.files.push(full);
        if s.files.len() > MAX_FILES { let n = s.files.len() - MAX_FILES; s.files.drain(..n); }
        self.persist(&s);
    }
    /// May the page read or write this file? (a granted file, or a file inside a granted folder, judged on real paths)
    pub fn allows(&self, p: &Path) -> bool {
        let full = fsutil::real_or_parent(&fsutil::resolve(p));
        let s = self.0.state.lock().unwrap();
        if s.files.iter().any(|f| fsutil::real_or_parent(f) == full) { return true }
        s.folders.iter().any(|f| fsutil::inside_of(&real(&f.path), &full))
    }
    /// The folder that holds this file, if any.
    pub fn root_of(&self, p: &Path) -> Option<Folder> {
        let full = fsutil::real_or_parent(&fsutil::resolve(p));
        self.0.state.lock().unwrap().folders.iter().find(|f| fsutil::inside_of(&real(&f.path), &full)).cloned()
    }
    /// The granted files, oldest first.
    pub fn files(&self) -> Vec<PathBuf> { self.0.state.lock().unwrap().files.clone() }
}
