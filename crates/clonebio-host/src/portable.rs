//! The portable Windows exe: an empty file called `CloneBio.portable` beside the exe opts in to keeping everything CloneBio remembers
//! on the same drive, in a folder next to it (`CloneBioData`, or the folder named on the first line of the marker). Without the marker
//! the portable exe behaves like the installed one. The exe never writes next to itself unless the marker is there. Port of
//! `main:electron/portable.js`.
//!
//!   [`plan`]           -> not portable, or `{ exe_dir, dir, session_dir }`
//!   [`prepare`]        -> the data folder is made and tried with a small write
//!   [`apply`]          -> the state; moves the data folder through a [`PathSetter`]
//!   [`PathMap::new`]   -> `map_out` / `map_in`: a path on the exe's drive is kept as `rel:<path from the exe's folder>`
//!   [`map_device_state`]

use crate::error::io_code;
use crate::fsutil;
use crate::winpath;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MARKER: &str = "CloneBio.portable";
pub const DEFAULT_DIR: &str = "CloneBioData";

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub portable: bool,
    pub reason: Option<String>,
    pub exe_dir: Option<PathBuf>,
    pub dir: Option<PathBuf>,
    pub session_dir: Option<PathBuf>,
}

fn read_marker_line(file: &Path) -> String {
    let Ok(bytes) = std::fs::read(file) else { return String::new() };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let line = text.split('\n').map(|l| clonebio_store::js::trim(l.strip_suffix('\r').unwrap_or(l))).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("");
    if line.chars().any(|c| c <= '\u{1f}') { String::new() } else { line.to_string() }
}

pub fn plan(env: &BTreeMap<String, String>) -> Plan {
    let none = |reason: &str, exe: Option<PathBuf>| Plan { portable: false, reason: Some(reason.into()), exe_dir: exe, dir: None, session_dir: None };
    let Some(exe_dir) = env.get("PORTABLE_EXECUTABLE_DIR").filter(|s| !s.is_empty()) else { return none("not a portable build", None) };
    let exe_dir = PathBuf::from(exe_dir);
    if !exe_dir.join(MARKER).exists() { return none("no marker file", Some(exe_dir)) }
    let line = read_marker_line(&exe_dir.join(MARKER));
    let dir = fsutil::resolve(&exe_dir.join(if line.is_empty() { DEFAULT_DIR } else { &line }));
    Plan { portable: true, reason: None, session_dir: Some(dir.join("Chromium")), dir: Some(dir), exe_dir: Some(exe_dir) }
}

/// The data folder is made and tried with a small write: `Ok(())` or the sentence for the person.
pub fn prepare(p: &Plan) -> std::result::Result<(), String> {
    let (dir, session) = (p.dir.as_ref().unwrap(), p.session_dir.as_ref().unwrap());
    let r = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(session)?;
        let probe = dir.join(format!(".write-test-{}", std::process::id()));
        std::fs::write(&probe, "x")?;
        std::fs::remove_file(&probe)
    })();
    r.map_err(|e| format!("The folder \"{}\" for the portable data cannot be written ({}). CloneBio is using its usual place for this run only.", dir.display(), io_code(&e).unwrap_or("error")))
}

/// What `app.setPath` was for: the data folder (`userData`) and the browser profile (`sessionData`).
pub trait PathSetter { fn set_path(&mut self, name: &str, p: &Path); }
impl PathSetter for crate::platform::Dirs {
    fn set_path(&mut self, name: &str, p: &Path) { if name == "userData" { self.user_data = p.to_path_buf() } }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State { pub portable: bool, pub exe_dir: Option<PathBuf>, pub dir: Option<PathBuf>, pub problem: Option<String> }

/// Sets userData and sessionData; call it before anything reads the data folder.
pub fn apply(app: &mut dyn PathSetter, env: &BTreeMap<String, String>) -> State {
    let p = plan(env);
    if !p.portable { return State::default() }
    if let Err(problem) = prepare(&p) { return State { portable: false, exe_dir: p.exe_dir, dir: None, problem: Some(problem) } }
    app.set_path("userData", p.dir.as_ref().unwrap());
    app.set_path("sessionData", p.session_dir.as_ref().unwrap());
    State { portable: true, exe_dir: p.exe_dir, dir: p.dir, problem: None }
}

/// Is `a` on the same drive or volume as `b`? Windows compares drive letters (and shares); elsewhere the device number.
pub fn same_volume_default(a: &str, b: &str, os: &str) -> bool {
    if os == "win32" { return winpath::root(a).0.to_lowercase() == winpath::root(b).0.to_lowercase() }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(x), Ok(y)) = (std::fs::metadata(a), std::fs::metadata(b)) { return x.dev() == y.dev() }
    }
    fsutil::relative(Path::new(b), Path::new(a), false).components().next().is_none_or(|c| c.as_os_str() != "..")
}

type Same = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// `{ mapOut, mapIn }`: identity when the exe is not portable.
#[derive(Clone)]
pub struct PathMap { exe_dir: Option<String>, os: String, same: Option<Same> }

impl PathMap {
    pub fn identity() -> Self { PathMap { exe_dir: None, os: crate::platform::system_os().into(), same: None } }
    /// `same(a, b)`: are these on one volume (default: [`same_volume_default`]).
    pub fn new(state: &State, os: &str, same: Option<Same>) -> Self {
        if !state.portable { return PathMap { exe_dir: None, os: os.into(), same: None } }
        PathMap { exe_dir: state.exe_dir.as_ref().map(|p| p.to_string_lossy().into_owned()), os: os.into(), same }
    }
    pub fn is_portable(&self) -> bool { self.exe_dir.is_some() }
    fn win(&self) -> bool { self.os == "win32" }
    fn abs(&self, p: &str) -> bool { if self.win() { winpath::is_absolute(p) } else { Path::new(p).is_absolute() } }

    pub fn map_out(&self, p: &str) -> String {
        let Some(exe) = &self.exe_dir else { return p.to_string() };
        let same = match &self.same { Some(f) => f(p, exe), None => same_volume_default(p, exe, &self.os) };
        // another drive: kept as it is, "not found" when the drive is away
        if !self.abs(p) || !same { return p.to_string() }
        let rel = if self.win() { winpath::relative(exe, p).replace('\\', "/") } else { fsutil::to_slash(&fsutil::relative(Path::new(exe), Path::new(p), false)) };
        format!("rel:{rel}")
    }
    pub fn map_in(&self, s: &str) -> String {
        let (Some(exe), Some(rest)) = (&self.exe_dir, s.strip_prefix("rel:")) else { return s.to_string() };
        let segs: Vec<&str> = rest.split('/').collect();
        if self.win() { winpath::resolve(exe, &segs) } else {
            let mut p = PathBuf::from(exe);
            for s in segs { p.push(s) }
            fsutil::resolve(&p).to_string_lossy().into_owned()
        }
    }
    pub fn map_out_path(&self, p: &Path) -> String { self.map_out(&p.to_string_lossy()) }
    pub fn map_in_path(&self, s: &str) -> PathBuf { PathBuf::from(self.map_in(s)) }
}

/// Every path in the saved arrangement (device-state.json), mapped one way or the other. The input is not changed.
pub fn map_device_state(obj: &Value, f: &dyn Fn(&str) -> String) -> Value {
    if !obj.is_object() { return obj.clone() }
    let mut out = obj.clone();
    let set = |v: &mut Value, key: &str| { if let Some(Value::String(s)) = v.get(key) { let n = f(s); v[key] = Value::String(n) } };
    if let Some(Value::Array(spaces)) = out.get_mut("spaces") {
        for z in spaces { if let Some(Value::Array(fs)) = z.get_mut("folders") { for fo in fs { set(fo, "path") } } }
    }
    if let Some(Value::Array(tabs)) = out.get_mut("tabs") { for t in tabs { set(t, "path"); set(t, "draft") } }
    if let Some(Value::Array(pins)) = out.get_mut("pins") { for p in pins { set(p, "path") } }
    out
}
