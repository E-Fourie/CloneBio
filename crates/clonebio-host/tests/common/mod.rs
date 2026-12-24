#![allow(dead_code)]
//! Shared helpers for the host tests: unique temporary folders (removed when dropped), a platform on a temp data folder, tree dumps.

use clonebio_host::platform::{Dirs, ManualClock, Platform};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static N: AtomicU64 = AtomicU64::new(0);

pub struct Tmp(pub PathBuf);
impl Tmp {
    pub fn new(tag: &str) -> Tmp {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("cb-host-{tag}-{}-{}-{nanos}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        // the real path: on macOS the temp folder is behind a link
        Tmp(clonebio_host::fsutil::real(&p))
    }
    pub fn p(&self) -> &Path { &self.0 }
    pub fn join(&self, s: &str) -> PathBuf { self.0.join(s) }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        // make anything read-only writable again so the folder can go
        #[cfg(unix)]
        fn unlock(p: &Path) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755));
            if let Ok(rd) = std::fs::read_dir(p) {
                for e in rd.flatten() {
                    let q = e.path();
                    if let Ok(m) = std::fs::symlink_metadata(&q) { if m.is_dir() { unlock(&q) } }
                }
            }
        }
        #[cfg(unix)]
        unlock(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A platform whose data, documents and home folders are under `root`, on the given platform name and a clock at `t0`.
pub fn platform(root: &Path, os: &str, t0: f64) -> (Platform, ManualClock) {
    let clock = ManualClock::new(t0);
    let dirs = Dirs { user_data: root.join("userData"), documents: root.join("Documents"), home: root.join("home") };
    std::fs::create_dir_all(&dirs.user_data).unwrap();
    let c: Arc<dyn clonebio_host::platform::Clock> = Arc::new(clock.clone());
    (Platform::with(dirs, os, c, BTreeMap::new()), clock)
}

/// Every file and folder under `root` as `relative/path -> contents ("<dir>" for a folder)`, sorted.
pub fn tree(root: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() { out.insert(rel.clone(), "<dir>".into()); walk(root, &p, out) } else { out.insert(rel, String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned()); }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Runs the JS (`node -e`) in `cwd`; `None` when node is not there. The script gets the repo root as `ROOT`.
pub fn node(script: &str, cwd: &Path) -> Option<String> {
    if !have_node() { return None }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = std::fs::canonicalize(root).ok()?;
    let full = format!("const ROOT={:?};\n{script}", root.to_string_lossy());
    let out = std::process::Command::new("node").arg("-e").arg(full).current_dir(cwd).output().ok()?;
    if !out.status.success() { panic!("node failed: {}", String::from_utf8_lossy(&out.stderr)) }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}
pub fn have_node() -> bool { std::process::Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) }

/// A GenBank text for a small document, as the JS tests make with the format writer.
pub fn gb(name: &str, seq: &str, circular: bool, features: Vec<serde_json::Value>) -> String {
    use clonebio_core::formats::{make_doc, write_genbank, DocParts, Feature, WriteOpts};
    let features: Vec<Feature> = features.into_iter().map(|f| serde_json::from_value(f).unwrap()).collect();
    let doc = make_doc(DocParts { name: Some(name.into()), seq: Some(seq.into()), circular, features, ..Default::default() });
    write_genbank(&doc, &mut WriteOpts { date: Some((2026, 11, 12)), ..Default::default() })
}

/// A GenBank text, linear, with `clonebio_id` in the source qualifiers when `id` is given (`F.writeGenBank(F.makeDoc(...))` of the JS tests).
pub fn gb_id(name: &str, seq: &str, id: Option<&str>) -> String {
    use clonebio_core::formats::{make_doc, write_genbank, DocParts, Meta, WriteOpts};
    let meta: Meta = match id { Some(i) => serde_json::from_value(serde_json::json!({ "source": { "qualifiers": { "clonebio_id": [i] } } })).unwrap(), None => Meta::default() };
    let doc = make_doc(DocParts { name: Some(name.into()), seq: Some(seq.into()), circular: false, meta, ..Default::default() });
    write_genbank(&doc, &mut WriteOpts { date: Some((2026, 11, 12)), ..Default::default() })
}

pub fn feat(t: &str, from: i64, to: i64, name: &str) -> serde_json::Value {
    serde_json::json!({ "type": t, "name": name, "strand": 1, "locations": [{ "from": from, "to": to, "strand": 1 }], "qualifiers": {} })
}

pub fn real_now_ms() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as f64 }

pub fn set_mtime(p: &Path, ms: f64) {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms as u64);
    std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
}

pub fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".tmp")).collect()
}
