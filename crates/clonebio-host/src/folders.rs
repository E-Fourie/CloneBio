//! Folders as the library: lists a folder a page at a time, reads only the start of each sequence file, keeps a rebuildable index of
//! what it found, and tells the page what changed. Merely looking at a folder never writes anything inside it.
//! Port of `main:electron/folders.js`.
//!
//! The JS watched folders with `fs.watch` and a debounce, and polled network folders on a timer. The standard library has no watcher
//! and this crate has no event loop, so the same work is done by explicit calls the window crate makes from whatever watcher or timer
//! it has:
//!
//! * [`FolderService::index_ready`]: the first full walk (the JS started it in the background on `open`; here it runs when asked).
//! * [`FolderService::notify_changed`]: a batch of changed paths (what the batcher handed to `onBatch`): the changed folders are
//!   looked at again; a batch of more than `overflow` events, or an empty one, is a full rescan.
//! * [`FolderService::rescan`] / [`FolderService::rescan_all`]: a full look (polling, the window coming back, the computer waking).
//!
//! Changes are sent through the `emit` callback as `folder:changed { rootId, added, removed, changed, renamed, rescan, dups }`.

use crate::atomic::write_file_atomic;
use crate::error::Result;
use crate::fsutil::{self, basename, natural_compare, real, sha256};
use crate::platform::Platform;
use crate::roots::Roots;
use clonebio_core::fileheader::scan_head;
use clonebio_core::pathrules as rules;
use clonebio_store::conflictnames;
use clonebio_store::folderdiff;
use clonebio_store::identity;
use clonebio_store::indexcache;
use clonebio_store::js::{slice16, to_s, truthy_opt};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const PAGE: usize = 1000;
const HEAD: u64 = 256 * 1024;
const HEAD_MORE: u64 = 2 * 1024 * 1024;
const FP_BYTES: usize = 64 * 1024;
const SAVE_INDEX_EVERY: f64 = 30000.0;
const SOFT_LIMIT: usize = 100000;
const MAX_CHANGE_LIST: usize = 5000;
const MOVE_WINDOW: f64 = 10000.0;

/// An indexed file that carries an identifier.
#[derive(Debug, Clone, PartialEq)]
pub struct IdEntry { pub root_id: String, pub rel: String, pub abs: PathBuf, pub real: PathBuf, pub ft: f64 }

/// What the identity check (and the sidecar's owner lookup) needs from the folder service.
pub trait IdIndex { fn entries_with_id(&self, id: &str) -> Vec<IdEntry>; }

/// The answer of `list_dir`: either entries or an error.
#[derive(Debug, Clone, Default)]
pub struct ListResult {
    pub error: Option<String>,
    pub missing: bool,
    pub stale: bool,
    pub entries: Vec<Value>,
    pub next: Option<String>,
    pub total: usize,
    pub soft: bool,
}
impl ListResult { fn err(m: &str) -> Self { ListResult { error: Some(m.into()), ..Default::default() } } }

#[derive(Debug, Clone, Default)]
pub struct Stats { pub scans: u64, pub full_rescans: u64 }

struct Dirent { name: String, is_dir: bool }
struct Listing { dir: String, dirents: Vec<Dirent>, conflicts: Option<HashMap<String, (String, Option<String>)>> }

struct State {
    root_id: String,
    path: PathBuf,
    real: PathBuf,
    index: BTreeMap<String, Value>,
    dir_snap: HashMap<String, Vec<Value>>,
    listings: BTreeMap<u64, Listing>,
    next_listing: u64,
    dirty: bool,
    last_save: f64,
    last_rescan: f64,
    indexed: bool,
    started: bool,
    own: HashMap<PathBuf, (String, f64)>,
    last_dups: String,
}

struct Pending { at: f64, root: String, e: Value, id: u64 }

struct Inner {
    states: HashMap<String, State>,
    pending_removed: Vec<Pending>,
    pending_added: Vec<Pending>,
    next_tag: u64,
    stats: Stats,
    outbox: Vec<(String, Value)>,
}

type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct FolderService {
    roots: Roots,
    p: Platform,
    device_id: Box<dyn Fn() -> String + Send + Sync>,
    emit: Emit,
    pub save_every_ms: f64,
    pub overflow: usize,
    inner: Mutex<Inner>,
}

fn join_rel(dir: &str, name: &str) -> String { if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") } }
fn parent_of(rel: &str) -> String { match rel.rfind('/') { Some(i) => rel[..i].to_string(), None => String::new() } }
fn gs(v: &Value, k: &str) -> String { v.get(k).map(to_s).unwrap_or_default() }
fn merge(a: Option<&Value>, b: &Value) -> Value {
    let mut m: Map<String, Value> = match a { Some(Value::Object(m)) => m.clone(), _ => Map::new() };
    if let Value::Object(o) = b { for (k, v) in o { m.insert(k.clone(), v.clone()); } }
    Value::Object(m)
}
fn same_id(a: &str, b: &str) -> bool { !a.is_empty() && !b.is_empty() && a.to_lowercase() == b.to_lowercase() }
fn strip(e: &Value) -> Value { json!({ "rel": e["rel"], "kind": e["kind"] }) }
fn nothing(c: &Value) -> bool { ["added", "removed", "changed", "renamed"].iter().all(|k| c[*k].as_array().is_none_or(Vec::is_empty)) }
fn name_of_rel(rel: &str) -> String { basename(Path::new(rel)) }
fn strip_ext(n: &str) -> String {
    // .replace(/\.[A-Za-z0-9]+$/, '')
    if let Some(i) = n.rfind('.') { if i + 1 < n.len() && n[i + 1..].bytes().all(|b| b.is_ascii_alphanumeric()) { return n[..i].to_string() } }
    n.to_string()
}

#[cfg(unix)]
fn cloud_only(m: &std::fs::Metadata) -> bool { use std::os::unix::fs::MetadataExt; m.len() > 0 && m.blocks() == 0 }
#[cfg(windows)]
fn cloud_only(m: &std::fs::Metadata) -> bool {
    // a placeholder of a sync service: RECALL_ON_DATA_ACCESS, RECALL_ON_OPEN or OFFLINE
    use std::os::windows::fs::MetadataExt;
    m.len() > 0 && m.file_attributes() & (0x0040_0000 | 0x0004_0000 | 0x0000_1000) != 0
}
#[cfg(not(any(unix, windows)))]
fn cloud_only(_m: &std::fs::Metadata) -> bool { false }

impl FolderService {
    pub fn new(roots: &Roots, p: &Platform, device_id: impl Fn() -> String + Send + Sync + 'static, emit: impl Fn(&str, Value) + Send + Sync + 'static) -> Self {
        FolderService {
            roots: roots.clone(), p: p.clone(), device_id: Box::new(device_id), emit: Arc::new(emit), save_every_ms: SAVE_INDEX_EVERY, overflow: 2000,
            inner: Mutex::new(Inner { states: HashMap::new(), pending_removed: vec![], pending_added: vec![], next_tag: 1, stats: Stats::default(), outbox: vec![] }),
        }
    }

    pub fn stats(&self) -> Stats { self.inner.lock().unwrap().stats.clone() }

    fn device8(&self) -> String {
        let d = (self.device_id)();
        let d = if d.is_empty() { "device".to_string() } else { d };
        let mut h: String = d.chars().filter(|c| c.is_ascii_hexdigit()).take(8).collect();
        while h.len() < 8 { h.push('0') }
        h
    }

    /// Runs `f` with the state locked, then sends what it queued (never while the lock is held).
    fn run<T>(&self, f: impl FnOnce(&Self, &mut Inner) -> T) -> T {
        let (out, events) = {
            let mut g = self.inner.lock().unwrap();
            let out = f(self, &mut g);
            (out, std::mem::take(&mut g.outbox))
        };
        for (c, v) in events { (self.emit)(&c, v) }
        out
    }

    // ── what a directory entry is ──

    fn stat_one(&self, st: &State, rel_dir: &str, d: &Dirent, is_link: bool, is_file: bool) -> Option<Value> {
        let abs = st.path.join(rel_dir).join(&d.name);
        let rel = join_rel(rel_dir, &d.name);
        let m;
        if is_link {
            m = std::fs::metadata(&abs).ok()?;
            if m.is_dir() || !m.is_file() { return None }
            let rl = fsutil::real_strict(&abs).ok()?;
            let inside = rl != st.real && fsutil::inside_of(&st.real, &rl);
            if !inside { return Some(json!({ "name": d.name, "rel": rel, "kind": "file", "size": m.len(), "mtimeMs": fsutil::mtime_ms(&m), "linkOutside": true })) }
        } else if d.is_dir {
            return Some(json!({ "name": d.name, "rel": rel, "kind": "dir", "size": 0, "mtimeMs": 0 }));
        } else if is_file {
            m = std::fs::metadata(&abs).ok()?;
        } else { return None }
        Some(json!({ "name": d.name, "rel": rel, "kind": "file", "size": m.len(), "mtimeMs": fsutil::mtime_ms(&m), "cloudOnly": cloud_only(&m) }))
    }

    /// The names in one folder that should be listed, sorted (folders first), not yet statted: `(dirent, is_symlink, is_file)`.
    fn read_names(&self, st: &State, rel_dir: &str) -> Option<Vec<(Dirent, bool, bool)>> {
        let rd = std::fs::read_dir(st.path.join(rel_dir)).ok()?;
        let wanted: HashSet<&str> = crate::extensions::all().into_iter().collect();
        let mut out: Vec<(Dirent, bool, bool)> = vec![];
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            let dir = ft.is_dir();
            if !rules::listable(&name, dir) { continue }
            let keep = if ft.is_symlink() || ft.is_file() { wanted.contains(fsutil::ext_of(&name).as_str()) } else { dir };
            if keep { out.push((Dirent { name, is_dir: dir }, ft.is_symlink(), ft.is_file())) }
        }
        out.sort_by(|a, b| if a.0.is_dir == b.0.is_dir { natural_compare(&a.0.name, &b.0.name) } else if a.0.is_dir { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
        Some(out)
    }
    fn stat_all(&self, st: &State, rel_dir: &str, dirents: &[(Dirent, bool, bool)]) -> Vec<Value> {
        dirents.iter().filter_map(|(d, l, f)| self.stat_one(st, rel_dir, d, *l, *f)).collect()
    }

    // ── one root's state ──

    fn cache_paths(&self, st: &State) -> (PathBuf, PathBuf) {
        let sidecar = st.path.join(rules::SIDECAR).join("cache").join(format!("index-{}.jsonl", self.device8()));
        let key = &sha256(st.real.to_string_lossy().as_bytes())[..16];
        (sidecar, self.p.user_data().join("cache").join(format!("index-{key}.jsonl")))
    }
    fn load_index(&self, path: &Path, real_: &Path) -> BTreeMap<String, Value> {
        let tmp = State { root_id: String::new(), path: path.to_path_buf(), real: real_.to_path_buf(), index: BTreeMap::new(), dir_snap: HashMap::new(), listings: BTreeMap::new(), next_listing: 1, dirty: false, last_save: 0.0, last_rescan: 0.0, indexed: false, started: false, own: HashMap::new(), last_dups: String::new() };
        let (sidecar, app) = self.cache_paths(&tmp);
        for file in [sidecar, app] {
            if let Ok(text) = std::fs::read(&file) {
                if let Some(m) = indexcache::parse(&String::from_utf8_lossy(&text), &self.device8()) { return m.into_iter().collect() }
            }
        }
        BTreeMap::new()
    }
    fn save_index(&self, g: &mut Inner, id: &str, force: bool) {
        let now = self.p.now_ms();
        let Some(st) = g.states.get_mut(id) else { return };
        if !st.dirty { return }
        if !force && now - st.last_save < self.save_every_ms { return }
        st.dirty = false;
        st.last_save = now;
        let entries: Vec<Value> = st.index.values().cloned().collect();
        let text = indexcache::serialise(&entries, Some(&self.device8()), Some(&self.p.now_iso()));
        let (sidecar, app) = self.cache_paths(st);
        // inside the folder only when the app's own hidden folder is already there and can be written; otherwise in the app-data folder
        let side = sidecar.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
        if side.is_dir() && std::fs::create_dir_all(sidecar.parent().unwrap()).is_ok() && write_file_atomic(&sidecar, text.as_bytes()).is_ok() { return }
        if std::fs::create_dir_all(app.parent().unwrap()).is_ok() { let _ = write_file_atomic(&app, text.as_bytes()); }   // the index is only a convenience
    }

    /// Reads the start of a file and keeps what it says.
    fn scan_file(&self, g: &mut Inner, id: &str, ent: &Value) -> Value {
        let rel = gs(ent, "rel");
        { let st = &g.states[id]; if indexcache::is_current(st.index.get(&rel), &ent["size"], &ent["mtimeMs"]) { return st.index[&rel].clone() } }
        g.stats.scans += 1;
        let st = g.states.get_mut(id).unwrap();
        let abs = st.path.join(&rel);
        let size = ent["size"].as_f64().unwrap_or(0.0);
        let base_name = strip_ext(&name_of_rel(&rel));
        if truthy_opt(ent.get("cloudOnly")) || truthy_opt(ent.get("linkOutside")) {
            let e = json!({ "rel": rel, "size": ent["size"], "mtimeMs": ent["mtimeMs"], "format": "unknown", "name": base_name, "cloudOnly": truthy_opt(ent.get("cloudOnly")) });
            st.index.insert(rel, e.clone());
            st.dirty = true;
            return e;
        }
        let unknown = json!({ "rel": rel, "size": ent["size"], "mtimeMs": ent["mtimeMs"], "format": "unknown", "name": base_name });
        let read = |n: u64| -> Option<Vec<u8>> {
            let mut f = std::fs::File::open(&abs).ok()?;
            f.seek(SeekFrom::Start(0)).ok()?;
            let mut buf = vec![0u8; n.min(size.max(0.0) as u64) as usize];
            let mut got = 0;
            while got < buf.len() { let k = f.read(&mut buf[got..]).ok()?; if k == 0 { break } got += k }
            buf.truncate(got);
            Some(buf)
        };
        let name = ent.get("name").map(to_s).unwrap_or_else(|| name_of_rel(&rel));
        let Some(mut head) = read(HEAD) else { return unknown };
        let mut h = scan_head(&head, Some(&name), Some(size));
        if (h.format == "genbank" || h.format == "embl") && size > HEAD as f64 && !contains(&head, b"FEATURES") && !contains(&head, b"FT   ") {
            let Some(more) = read(HEAD_MORE) else { return unknown };
            head = more;
            h = scan_head(&head, Some(&name), Some(size));
        }
        let mut fp_in = head[..head.len().min(FP_BYTES)].to_vec();
        fp_in.extend_from_slice(format!(":{}", fsutil_num(size)).as_bytes());
        let fp = sha256(&fp_in)[..32].to_string();
        let mut e = Map::new();
        e.insert("rel".into(), json!(rel));
        e.insert("size".into(), ent["size"].clone());
        e.insert("mtimeMs".into(), ent["mtimeMs"].clone());
        e.insert("fp".into(), json!(fp));
        e.insert("format".into(), json!(h.format));
        e.insert("name".into(), json!(if h.name.is_empty() { base_name } else { h.name.clone() }));
        if let Some(l) = h.length { e.insert("len".into(), clonebio_store::js::num_value(l)); }
        if let Some(m) = &h.molecule { e.insert("mol".into(), json!(m)); }
        e.insert("circ".into(), json!(h.topology.as_deref() == Some("circular")));
        if let Some(i) = h.id.as_ref().filter(|s| !s.is_empty()) { e.insert("id".into(), json!(i)); }
        if let Some(p) = h.parent.as_ref().filter(|s| !s.is_empty()) { e.insert("parent".into(), json!(p)); }
        if !h.definition.is_empty() { e.insert("def".into(), json!(slice16(&h.definition, 0, 300))); }
        if let Some(i) = e.get("id").cloned() {
            let have = st.index.get(&rel);
            // when this folder's index first saw the file with this identifier (0: at the first look); it is how the original of two copies is told
            let ft = match have { Some(hv) if hv.get("id") == Some(&i) && hv.get("ft").is_some() => hv["ft"].clone(), _ => if st.indexed { json!(self.p.now_ms()) } else { json!(0) } };
            e.insert("ft".into(), ft);
        }
        let v = Value::Object(e);
        st.index.insert(rel, v.clone());
        st.dirty = true;
        v
    }

    fn ensure_state(&self, g: &mut Inner, root_id: &str) -> bool {
        if g.states.contains_key(root_id) { return true }
        let Some(r) = self.roots.folder(root_id) else { return false };
        let real_ = fsutil::real_strict(&r.path).unwrap_or_else(|_| r.path.clone());
        let index = self.load_index(&r.path, &real_);
        g.states.insert(root_id.to_string(), State { root_id: root_id.to_string(), path: r.path.clone(), real: real_, index, dir_snap: HashMap::new(), listings: BTreeMap::new(), next_listing: 1, dirty: false, last_save: 0.0, last_rescan: 0.0, indexed: false, started: false, own: HashMap::new(), last_dups: String::new() });
        true
    }

    // ── identifiers: files that carry the same one ──

    fn entries_with_id_in(&self, g: &mut Inner, id: &str) -> Vec<IdEntry> {
        let mut out = vec![];
        if id.is_empty() { return out }
        for r in self.roots.folders() {
            if !self.ensure_state(g, &r.root_id) { continue }
            let st = &g.states[&r.root_id];
            for e in st.index.values() {
                if let Some(eid) = e.get("id").map(to_s).filter(|s| !s.is_empty()) {
                    if same_id(&eid, id) { let abs = st.path.join(gs(e, "rel")); out.push(IdEntry { root_id: st.root_id.clone(), rel: gs(e, "rel"), real: real(&abs), abs, ft: e.get("ft").and_then(Value::as_f64).unwrap_or(0.0) }); }
                }
            }
        }
        // one file reached by two folders (a folder inside another one, a link) is one file
        let mut seen = HashSet::new();
        out.into_iter().filter(|x| seen.insert(x.real.clone())).collect()
    }

    fn duplicates_in(&self, g: &mut Inner, root_id: &str) -> Vec<String> {
        if !self.ensure_state(g, root_id) { return vec![] }
        let mut by_id: HashMap<String, usize> = HashMap::new();
        let ids: Vec<(String, String)> = g.states[root_id].index.values().filter_map(|e| e.get("id").map(to_s).filter(|s| !s.is_empty()).map(|i| (gs(e, "rel"), i.to_lowercase()))).collect();
        for (_, k) in &ids { *by_id.entry(k.clone()).or_insert(0) += 1; }
        let mut cache: HashMap<String, bool> = HashMap::new();
        let mut out = vec![];
        for (rel, k) in ids {
            let mut many = by_id[&k] > 1;
            if !many {
                if !cache.contains_key(&k) { let n = self.entries_with_id_in(g, &k).len() > 1; cache.insert(k.clone(), n); }
                many = cache[&k];
            }
            if many { out.push(rel) }
        }
        out
    }

    pub fn entries_with_id(&self, id: &str) -> Vec<IdEntry> { self.run(|s, g| s.entries_with_id_in(g, id)) }
    /// The files of this folder that share an identifier with another file (nothing is changed).
    pub fn duplicates(&self, root_id: &str) -> Vec<String> { self.run(|s, g| s.duplicates_in(g, root_id)) }

    /// Where a sequence is now, for a tab or a pin that remembers `{ seqId, path }`: the identifier first (so a move is followed), then
    /// the path. `Some((path, "id" | "path"))`.
    pub fn resolve_id(&self, seq_id: Option<&str>, path: Option<&Path>) -> Option<(PathBuf, &'static str)> {
        let exists = |f: &Path| std::fs::metadata(f).map(|m| m.is_file()).unwrap_or(false);
        let pick = |list: Vec<IdEntry>| -> Option<IdEntry> {
            if list.len() == 1 { return list.into_iter().next() }
            if list.is_empty() { return None }
            if let Some(p) = path { let rp = real(p); if let Some(h) = list.iter().find(|x| x.real == rp) { return Some(h.clone()) } }
            let entries: Vec<Value> = list.iter().enumerate().map(|(i, x)| json!({ "key": format!("{}:{}", x.root_id, x.rel), "ft": x.ft, "i": i })).collect();
            let r = identity::resolve_duplicates(&entries, None);
            if r.status == "resolved" { r.original.and_then(|o| o["i"].as_u64()).map(|i| list[i as usize].clone()) } else { None }
        };
        if let Some(sid) = seq_id.filter(|s| !s.is_empty()) {
            let live = |s: &Self| -> Vec<IdEntry> { s.entries_with_id(sid).into_iter().filter(|x| exists(&x.abs)).collect() };   // an index from the last run may name files that are gone
            let mut hit = pick(live(self));
            if hit.is_none() && !path.is_some_and(&exists) {
                // not in what is indexed yet and the file is not where it was: look through the folders
                for r in self.roots.folders() { self.open(&r.root_id); self.index_ready(&r.root_id); }
                hit = pick(live(self));
            }
            if let Some(h) = hit { return Some((h.abs, "id")) }
        }
        if let Some(p) = path { if exists(p) { return Some((p.to_path_buf(), "path")) } }
        None
    }

    // ── listing ──

    pub fn list_dir(&self, root_id: &str, rel_dir: &str, cursor: Option<&str>) -> ListResult {
        let started = self.run(|s, g| { if !s.ensure_state(g, root_id) { return None } Some(g.states[root_id].started) });
        let Some(started) = started else { return ListResult::err("That folder is not open.") };
        if !rules::check_rel(rel_dir) { return ListResult::err("That folder is not open.") }
        let (path, real_) = self.run(|_, g| { let st = &g.states[root_id]; (st.path.clone(), st.real.clone()) });
        let abs = path.join(rel_dir);
        match fsutil::real_strict(&abs) {
            Ok(rl) => if !(rl == real_ || fsutil::inside_of(&real_, &rl)) { return ListResult::err("That folder is outside the open folder.") },
            Err(_) => return ListResult { error: Some("This folder could not be read.".into()), missing: rel_dir.is_empty(), ..Default::default() },
        }
        if rel_dir.is_empty() && !started { self.open(root_id); }
        self.run(|s, g| {
            let (lid, offset) = if let Some(c) = cursor {
                let parsed = c.split_once(':').and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<usize>().ok()?)));
                match parsed { Some((l, o)) if g.states[root_id].listings.contains_key(&l) => (l, o), _ => return ListResult { error: Some("The list changed; open the folder again.".into()), stale: true, ..Default::default() } }
            } else {
                let Some(names) = s.read_names(&g.states[root_id], rel_dir) else { return ListResult::err("This folder could not be read.") };
                let st = g.states.get_mut(root_id).unwrap();
                let lid = st.next_listing;
                st.next_listing += 1;
                st.listings.insert(lid, Listing { dir: rel_dir.to_string(), dirents: names.iter().map(|(d, _, _)| Dirent { name: d.name.clone(), is_dir: d.is_dir }).collect(), conflicts: None });
                // the ones to stat are re-read below by name; keep the kind flags in the listing by re-deriving them
                while st.listings.len() > 6 { let k = *st.listings.keys().next().unwrap(); st.listings.remove(&k); }
                (lid, 0)
            };
            let st = &g.states[root_id];
            let listing = &st.listings[&lid];
            let total = listing.dirents.len();
            let slice: Vec<(Dirent, bool, bool)> = listing.dirents.iter().skip(offset).take(PAGE).map(|d| {
                let abs = st.path.join(&listing.dir).join(&d.name);
                let (l, f) = std::fs::symlink_metadata(&abs).map(|m| (m.file_type().is_symlink(), m.is_file())).unwrap_or((false, false));
                (Dirent { name: d.name.clone(), is_dir: d.is_dir }, l, f)
            }).collect();
            let mut entries = s.stat_all(st, &listing.dir, &slice);
            let dir = listing.dir.clone();
            // files that look like the extra copy a sync tool leaves when two machines changed a file at once are marked (by name, from the whole folder)
            let names: Vec<String> = listing.dirents.iter().filter(|d| !d.is_dir).map(|d| d.name.clone()).collect();
            let conflicts = g.states.get_mut(root_id).unwrap().listings.get_mut(&lid).unwrap().conflicts.get_or_insert_with(|| conflictnames::find_conflicts(&names).into_iter().map(|(n, c)| (n, (c.kind.to_string(), c.original))).collect()).clone();
            if !conflicts.is_empty() {
                for e in entries.iter_mut() {
                    if e["kind"] == "file" {
                        if let Some((k, o)) = conflicts.get(&gs(e, "name")) { e["conflict"] = json!({ "kind": k, "original": o }); }
                    }
                }
            }
            let next_offset = offset + PAGE;
            if cursor.is_none() { s.snapshot(g, root_id, &dir); }
            ListResult { entries, next: if next_offset < total { Some(format!("{lid}:{next_offset}")) } else { None }, total, soft: total > SOFT_LIMIT, ..Default::default() }
        })
    }

    /// What the folder looked like when it was first listed, so a later look can tell what changed.
    fn snapshot(&self, g: &mut Inner, root_id: &str, dir: &str) {
        if g.states[root_id].dir_snap.contains_key(dir) { return }
        let all = {
            let st = &g.states[root_id];
            let Some(names) = self.read_names(st, dir) else { return };
            self.stat_all(st, dir, &names)
        };
        g.states.get_mut(root_id).unwrap().dir_snap.insert(dir.to_string(), all);
    }

    /// Every file of the folder that looks like a sync-conflict copy, from what is indexed (so a large folder is not walked again).
    pub fn conflicts(&self, root_id: &str) -> Vec<Value> {
        self.run(|s, g| {
            if !s.ensure_state(g, root_id) { return vec![] }
            let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for rel in g.states[root_id].index.keys() { let d = parent_of(rel); by_dir.entry(d.clone()).or_default().push(rel[if d.is_empty() { 0 } else { d.len() + 1 }..].to_string()); }
            let mut out = vec![];
            for (dir, names) in by_dir {
                for (name, c) in conflictnames::find_conflicts(&names) {
                    out.push(json!({ "rel": join_rel(&dir, &name), "original": c.original.map(|o| join_rel(&dir, &o)), "kind": c.kind, "strong": c.strong }));
                }
            }
            out.sort_by(|a, b| natural_compare(&gs(a, "rel"), &gs(b, "rel")));
            out
        })
    }

    pub fn details(&self, root_id: &str, rels: &[String]) -> Vec<Value> {
        self.run(|s, g| {
            if !s.ensure_state(g, root_id) { return vec![] }
            let mut out = vec![];
            for rel in rels.iter().filter(|r| rules::check_rel(r)) {
                let Ok(m) = std::fs::metadata(g.states[root_id].path.join(rel)) else { continue };
                if !m.is_file() { continue }
                let ent = json!({ "rel": rel, "name": name_of_rel(rel), "size": m.len(), "mtimeMs": fsutil::mtime_ms(&m), "cloudOnly": cloud_only(&m) });
                let e = s.scan_file(g, root_id, &ent);
                let dup = e.get("id").map(to_s).filter(|i| !i.is_empty()).is_some_and(|i| s.entries_with_id_in(g, &i).len() > 1);
                let mut d = Map::new();
                d.insert("rel".into(), json!(rel));
                d.insert("format".into(), e["format"].clone());
                for k in ["name", "len", "mol", "circ", "id", "parent", "def"] { if let Some(v) = e.get(k) { d.insert(k.into(), v.clone()); } }
                d.insert("cloudOnly".into(), json!(truthy_opt(e.get("cloudOnly"))));
                d.insert("dup".into(), json!(dup));
                out.push(Value::Object(d));
            }
            s.save_index(g, root_id, false);
            out
        })
    }

    /// Searched in the index, never by walking again.
    pub fn find(&self, root_id: &str, query: &str, limit: Option<usize>) -> (Vec<Value>, bool) {
        self.run(|s, g| {
            if !s.ensure_state(g, root_id) { return (vec![], false) }
            let st = &g.states[root_id];
            let q = clonebio_store::js::trim(query).to_lowercase();
            let mut matches = vec![];
            if !q.is_empty() {
                for e in st.index.values() {
                    let hit = gs(e, "rel").to_lowercase().contains(&q) || e.get("name").is_some_and(|n| to_s(n).to_lowercase().contains(&q)) || e.get("def").is_some_and(|n| to_s(n).to_lowercase().contains(&q));
                    if hit {
                        let rel = gs(e, "rel");
                        let mut m = json!({ "rel": rel, "name": name_of_rel(&rel), "seqName": e.get("name"), "format": e["format"], "cloudOnly": truthy_opt(e.get("cloudOnly")) });
                        if let Some(l) = e.get("len") { m["len"] = l.clone(); }
                        matches.push(m);
                        if matches.len() >= limit.unwrap_or(500) { break }
                    }
                }
            }
            matches.sort_by(|a, b| natural_compare(&gs(a, "rel"), &gs(b, "rel")));
            (matches, !st.indexed)
        })
    }

    /// The absolute path of a file inside the folder, or `None`.
    pub fn resolve(&self, root_id: &str, rel: &str) -> Option<PathBuf> {
        self.run(|s, g| {
            if !s.ensure_state(g, root_id) || rel.is_empty() || !rules::check_rel(rel) { return None }
            let st = &g.states[root_id];
            let abs = st.path.join(rel);
            let rl = fsutil::real_strict(&abs).ok()?;
            if rl == st.real || !fsutil::inside_of(&st.real, &rl) { return None }
            Some(abs)
        })
    }

    // ── a full walk: builds the index, and on later runs finds what changed ──

    fn walk(&self, g: &mut Inner, root_id: &str) -> (Value, HashMap<String, Value>) {
        let mut now: Vec<(String, Vec<Value>)> = vec![];
        let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::from([String::new()]);
        while let Some(dir) = queue.pop_front() {
            let st = &g.states[root_id];
            let Some(names) = self.read_names(st, &dir) else { continue };
            let all = self.stat_all(st, &dir, &names);
            for e in &all { if e["kind"] == "dir" { queue.push_back(gs(e, "rel")) } }
            now.push((dir, all));
        }
        let (mut added, mut removed, mut changed): (Vec<Value>, Vec<Value>, Vec<Value>) = (vec![], vec![], vec![]);
        let indexed = g.states[root_id].indexed;
        // what was known before: the snapshots, or for folders never looked at, what the index holds
        let known = |st: &State, dir: &str| -> Vec<Value> {
            if let Some(s) = st.dir_snap.get(dir) { return s.clone() }
            st.index.values().filter(|e| parent_of(&gs(e, "rel")) == dir).map(|e| json!({ "name": name_of_rel(&gs(e, "rel")), "rel": e["rel"], "kind": "file", "size": e["size"], "mtimeMs": e["mtimeMs"] })).collect()
        };
        let dirs_before: Vec<String> = g.states[root_id].dir_snap.keys().cloned().collect();
        for (dir, list) in &now {
            let st = &g.states[root_id];
            if indexed || st.dir_snap.contains_key(dir) {
                let d = folderdiff::diff_dir(&known(st, dir), list);
                added.extend(d.added); removed.extend(d.removed); changed.extend(d.changed);
            }
            g.states.get_mut(root_id).unwrap().dir_snap.insert(dir.clone(), list.clone());
        }
        let now_dirs: HashSet<&String> = now.iter().map(|(d, _)| d).collect();
        for dir in dirs_before {
            if !now_dirs.contains(&dir) {      // a folder that has gone
                if let Some(s) = g.states.get_mut(root_id).unwrap().dir_snap.remove(&dir) { for e in s { if e["kind"] == "file" { removed.push(e) } } }
            }
        }
        // files in the index that are no longer anywhere
        let present: HashSet<String> = now.iter().flat_map(|(_, l)| l.iter().filter(|e| e["kind"] == "file").map(|e| gs(e, "rel"))).collect();
        let already: HashSet<String> = removed.iter().map(|r| gs(r, "rel")).collect();
        if indexed {
            let gone: Vec<String> = g.states[root_id].index.keys().filter(|r| !present.contains(*r) && !already.contains(*r)).cloned().collect();
            for rel in gone { removed.push(json!({ "name": name_of_rel(&rel), "rel": rel, "kind": "file" })); }
        }
        // read the heads of whatever is new or changed (others come from the index)
        let mut to_scan = vec![];
        for (_, l) in &now { for e in l { if e["kind"] == "file" && !indexcache::is_current(g.states[root_id].index.get(&gs(e, "rel")), &e["size"], &e["mtimeMs"]) { to_scan.push(e.clone()) } } }
        let old: HashMap<String, Value> = removed.iter().map(|r| { let rel = gs(r, "rel"); (rel.clone(), g.states[root_id].index.get(&rel).cloned().unwrap_or_else(|| r.clone())) }).collect();
        for e in to_scan { self.scan_file(g, root_id, &e); }
        (json!({ "added": added, "removed": removed, "changed": changed }), old)
    }

    /// Turns the raw differences into what the page is told: renamed entries matched by identifier or fingerprint, and own writes left out.
    fn finish(&self, g: &mut Inner, root_id: &str, raw: &Value, old: &HashMap<String, Value>) -> Value {
        let arr = |k: &str| raw[k].as_array().cloned().unwrap_or_default();
        let (added, removed, changed) = (arr("added"), arr("removed"), arr("changed"));
        let st = &g.states[root_id];
        let added_files: Vec<Value> = added.iter().filter(|e| e["kind"] == "file").map(|e| merge(st.index.get(&gs(e, "rel")), e)).collect();
        let removed_files: Vec<Value> = removed.iter().filter(|e| e["kind"] == "file").map(|e| merge(old.get(&gs(e, "rel")), e)).collect();
        let m = folderdiff::match_renames(&removed_files, &added_files);
        // a renamed file keeps its place in the order the folder first saw copies in
        {
            let st = g.states.get_mut(root_id).unwrap();
            for (from, to) in &m.renamed {
                if let Some(t) = st.index.get_mut(&gs(to, "rel")) {
                    if t.get("id").is_some_and(|i| truthy_opt(Some(i))) && from.get("ft").is_some() { t["ft"] = from["ft"].clone(); st.dirty = true; }
                }
            }
        }
        self.cross_moves(g, root_id, &m);
        {
            let st = g.states.get_mut(root_id).unwrap();
            for e in &removed_files { st.index.remove(&gs(e, "rel")); }
            for e in removed.iter().filter(|e| e["kind"] == "dir") { let pre = format!("{}/", gs(e, "rel")); st.index.retain(|k, _| !k.starts_with(&pre)); }
            if !removed.is_empty() { st.dirty = true; }
        }
        // a change the app itself just made is not news to the page
        let now = self.p.now_ms();
        let mut real_changed = vec![];
        for e in &changed {
            let st = &g.states[root_id];
            let w = st.own.get(&st.path.join(gs(e, "rel"))).cloned();
            if let Some((hash, until)) = w {
                if until > now && e["kind"] == "file" {
                    let same = std::fs::read(st.path.join(gs(e, "rel"))).map(|b| sha256(&b) == hash).unwrap_or(false);
                    if same { continue }
                }
            }
            real_changed.push(e.clone());
        }
        let mut a: Vec<Value> = m.added.iter().map(strip).collect();
        a.extend(added.iter().filter(|e| e["kind"] == "dir").map(strip));
        let mut r: Vec<Value> = m.removed.iter().map(strip).collect();
        r.extend(removed.iter().filter(|e| e["kind"] == "dir").map(strip));
        json!({ "added": a, "removed": r, "changed": real_changed.iter().map(strip).collect::<Vec<_>>(), "renamed": m.renamed.iter().map(|(f, t)| json!({ "from": f["rel"], "to": t["rel"] })).collect::<Vec<_>>() })
    }

    /// A file that left one folder and appeared in another (within a few seconds) is one file that was moved: matched by identifier,
    /// else by fingerprint.
    fn cross_moves(&self, g: &mut Inner, root_id: &str, m: &folderdiff::Renames) {
        let t = self.p.now_ms();
        g.pending_removed.retain(|x| t - x.at < MOVE_WINDOW);
        g.pending_added.retain(|x| t - x.at < MOVE_WINDOW);
        let has = |e: &Value| truthy_opt(e.get("id")) || truthy_opt(e.get("fp"));
        for e in &m.removed { if has(e) { let id = g.next_tag; g.next_tag += 1; g.pending_removed.push(Pending { at: t, root: root_id.to_string(), e: e.clone(), id }) } }
        for e in &m.added { if has(e) { let id = g.next_tag; g.next_tag += 1; g.pending_added.push(Pending { at: t, root: root_id.to_string(), e: e.clone(), id }) } }
        if g.pending_removed.is_empty() || g.pending_added.is_empty() { return }
        let tag = |x: &Pending| { let mut v = x.e.clone(); v["_x"] = json!(x.id); v };
        let rem: Vec<Value> = g.pending_removed.iter().map(tag).collect();
        let add: Vec<Value> = g.pending_added.iter().map(tag).collect();
        let r = folderdiff::match_renames(&rem, &add);
        for (f, to) in r.renamed {
            let (fid, tid) = (f["_x"].as_u64().unwrap(), to["_x"].as_u64().unwrap());
            let (Some(from), Some(dest)) = (g.pending_removed.iter().find(|x| x.id == fid), g.pending_added.iter().find(|x| x.id == tid)) else { continue };
            if from.root == dest.root { continue }
            let (from_root, from_e, to_root, to_e) = (from.root.clone(), from.e.clone(), dest.root.clone(), dest.e.clone());
            g.pending_removed.retain(|x| x.id != fid);
            g.pending_added.retain(|x| x.id != tid);
            if let Some(ds) = g.states.get_mut(&to_root) {
                if let Some(idx) = ds.index.get_mut(&gs(&to_e, "rel")) {
                    if truthy_opt(idx.get("id")) && from_e.get("ft").is_some() { idx["ft"] = from_e["ft"].clone(); ds.dirty = true; }
                }
            }
            let dups = self.duplicates_in(g, &to_root);
            g.outbox.push(("folder:changed".into(), json!({ "rootId": to_root, "added": [], "removed": [], "changed": [], "renamed": [{ "from": from_e["rel"], "to": to_e["rel"], "fromRootId": from_root }], "rescan": false, "dups": dups })));
        }
    }

    fn emit_change(&self, g: &mut Inner, root_id: &str, c: Value, rescan: bool) {
        // the marks for files that share an identifier are news even when the changes themselves were the app's own writes
        let dups = self.duplicates_in(g, root_id);
        let mut sorted = dups.clone();
        sorted.sort();
        let key = sorted.join("\n");
        let st = g.states.get_mut(root_id).unwrap();
        let dups_changed = key != st.last_dups;
        st.last_dups = key;
        if nothing(&c) && !rescan && !dups_changed { return }
        let n: usize = ["added", "removed", "changed", "renamed"].iter().map(|k| c[*k].as_array().map_or(0, Vec::len)).sum();
        let payload = if n > MAX_CHANGE_LIST { json!({ "rootId": root_id, "added": [], "removed": [], "changed": [], "renamed": [], "rescan": true, "dups": dups }) }
            else { let mut p = c; p["rootId"] = json!(root_id); p["rescan"] = json!(rescan); p["dups"] = json!(dups); p };
        g.outbox.push(("folder:changed".into(), payload));
    }

    fn full_rescan(&self, g: &mut Inner, root_id: &str, report: bool) {
        if !g.states.contains_key(root_id) { return }
        g.stats.full_rescans += 1;
        let (raw, old) = self.walk(g, root_id);
        g.states.get_mut(root_id).unwrap().last_rescan = self.p.now_ms();
        if !g.states[root_id].indexed {
            g.states.get_mut(root_id).unwrap().indexed = true;
            g.outbox.push(("folder:indexed".into(), json!({ "rootId": root_id })));
        } else if report {
            let c = self.finish(g, root_id, &raw, &old);
            self.emit_change(g, root_id, c, true);
        }
        self.save_index(g, root_id, false);
    }

    fn rescan_dirs(&self, g: &mut Inner, root_id: &str, dirs: &[String]) {
        let mut raw = (vec![], vec![], vec![]);
        let mut old: HashMap<String, Value> = HashMap::new();
        for dir in dirs {
            let st = &g.states[root_id];
            let names = self.read_names(st, dir);
            let before: Vec<Value> = match st.dir_snap.get(dir) {
                Some(s) => s.clone(),
                None => st.index.values().filter(|e| parent_of(&gs(e, "rel")) == *dir).map(|e| json!({ "name": name_of_rel(&gs(e, "rel")), "rel": e["rel"], "kind": "file", "size": e["size"], "mtimeMs": e["mtimeMs"] })).collect(),
            };
            let Some(names) = names else {      // the folder itself has gone
                for e in before { old.insert(gs(&e, "rel"), st.index.get(&gs(&e, "rel")).cloned().unwrap_or_else(|| e.clone())); raw.1.push(e); }
                g.states.get_mut(root_id).unwrap().dir_snap.remove(dir);
                continue;
            };
            let after = self.stat_all(st, dir, &names);
            let d = folderdiff::diff_dir(&before, &after);
            for e in &d.removed { old.insert(gs(e, "rel"), st.index.get(&gs(e, "rel")).cloned().unwrap_or_else(|| e.clone())); }
            raw.0.extend(d.added); raw.1.extend(d.removed); raw.2.extend(d.changed);
            g.states.get_mut(root_id).unwrap().dir_snap.insert(dir.clone(), after.clone());
            for e in after.iter().filter(|e| e["kind"] == "file") {
                if !indexcache::is_current(g.states[root_id].index.get(&gs(e, "rel")), &e["size"], &e["mtimeMs"]) { self.scan_file(g, root_id, e); }
            }
        }
        let c = self.finish(g, root_id, &json!({ "added": raw.0, "removed": raw.1, "changed": raw.2 }), &old);
        self.emit_change(g, root_id, c, false);
        self.save_index(g, root_id, false);
    }

    // ── what the window crate drives ──

    /// Marks the folder as started: it is indexed by the next [`index_ready`](Self::index_ready).
    pub fn open(&self, root_id: &str) -> bool {
        self.run(|s, g| { if !s.ensure_state(g, root_id) { return false } g.states.get_mut(root_id).unwrap().started = true; true })
    }
    /// The first full walk of the folder, if it has not been done (the JS did it in the background after `open`).
    pub fn index_ready(&self, root_id: &str) {
        self.run(|s, g| {
            if !s.ensure_state(g, root_id) { return }
            if g.states[root_id].started && !g.states[root_id].indexed { s.full_rescan(g, root_id, false); }
        })
    }
    /// A batch of changed paths (relative to the folder, `/`-separated), as the watcher saw them. Names of the app's own folder and
    /// temporary files, and hidden names, are ignored; more than `overflow` events, or an empty batch (the system gave no names),
    /// is a full rescan.
    pub fn notify_changed(&self, root_id: &str, rels: &[String]) {
        self.run(|s, g| {
            if !g.states.contains_key(root_id) || !g.states[root_id].indexed { return }
            if rels.is_empty() || rels.len() > s.overflow { s.full_rescan(g, root_id, true); return }
            let mut dirs: Vec<String> = vec![];
            for rel in rels {
                if rel == "*" { s.full_rescan(g, root_id, true); return }
                if rel.split('/').any(|seg| rules::is_app_name(seg) || (seg.starts_with('.') && seg != ".")) { continue }
                let d = parent_of(rel);
                if !dirs.contains(&d) { dirs.push(d) }
            }
            if !dirs.is_empty() { s.rescan_dirs(g, root_id, &dirs); }
        })
    }
    /// A full look at one open folder, reporting what changed (polling).
    pub fn rescan(&self, root_id: &str) { self.run(|s, g| { if g.states.contains_key(root_id) { s.full_rescan(g, root_id, true) } }) }
    /// A full look at every open folder not looked at for `min_age_ms` (the window came back, the computer woke up).
    pub fn rescan_all(&self, min_age_ms: Option<f64>) {
        self.run(|s, g| {
            let now = s.p.now_ms();
            let ids: Vec<String> = g.states.values().filter(|st| st.started && now - st.last_rescan > min_age_ms.unwrap_or(5000.0)).map(|st| st.root_id.clone()).collect();
            for id in ids { s.full_rescan(g, &id, true) }
        })
    }
    pub fn flush(&self) { self.run(|s, g| { let ids: Vec<String> = g.states.keys().cloned().collect(); for id in ids { s.save_index(g, &id, true) } }) }
    pub fn close(&self, root_id: &str) { self.run(|s, g| { s.save_index(g, root_id, true); g.states.remove(root_id); }) }
    pub fn close_all(&self) { self.run(|s, g| { let ids: Vec<String> = g.states.keys().cloned().collect(); for id in ids { s.save_index(g, &id, true); g.states.remove(&id); } }) }
    /// The app just wrote this file: its own change is not reported back (for three seconds, and only if the bytes are the same).
    pub fn note_own_write(&self, file: &Path, hash: &str) {
        self.run(|s, g| {
            let rf = real(file);
            let until = s.p.now_ms() + 3000.0;
            for st in g.states.values_mut() {
                if rf != st.real && fsutil::inside_of(&st.real, &rf) {
                    let r = fsutil::relative(&st.real, &rf, cfg!(windows));
                    st.own.insert(st.path.join(r), (hash.to_string(), until));
                }
            }
        })
    }
}

impl IdIndex for FolderService { fn entries_with_id(&self, id: &str) -> Vec<IdEntry> { FolderService::entries_with_id(self, id) } }

fn contains(hay: &[u8], needle: &[u8]) -> bool { hay.windows(needle.len()).any(|w| w == needle) }
fn fsutil_num(f: f64) -> String { clonebio_store::js::num_str(f) }

#[allow(dead_code)]
fn _unused(_: Result<()>) {}
