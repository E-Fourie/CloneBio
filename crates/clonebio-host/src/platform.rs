//! Everything the JS main process takes from Electron's `app` and from `process`: the data folders, the home folder, the platform name,
//! the environment, the clock and the identifier source. All of it is given in, so a test runs the host on temporary folders.

use clonebio_core::ids;
use clonebio_store::time;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// `app.getPath(...)`.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub user_data: PathBuf,
    pub documents: PathBuf,
    pub home: PathBuf,
}

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> f64;
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_ms(&self) -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
    }
}

/// A clock a test moves by hand.
#[derive(Clone)]
pub struct ManualClock(Arc<Mutex<f64>>);
impl ManualClock {
    pub fn new(ms: f64) -> Self { ManualClock(Arc::new(Mutex::new(ms))) }
    pub fn set(&self, ms: f64) { *self.0.lock().unwrap() = ms }
    pub fn advance(&self, ms: f64) { *self.0.lock().unwrap() += ms }
}
impl Clock for ManualClock {
    fn now_ms(&self) -> f64 { *self.0.lock().unwrap() }
}

/// `"darwin"`, `"win32"` or `"linux"`: the names `process.platform` and `core::pathrules` use.
pub fn system_os() -> &'static str {
    if cfg!(target_os = "macos") { "darwin" } else if cfg!(windows) { "win32" } else { "linux" }
}

/// Random bytes: the system's source where there is one, otherwise the standard library's randomly seeded hasher.
pub fn random_bytes(n: usize) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            let mut b = vec![0u8; n];
            if f.read_exact(&mut b).is_ok() { return b }
        }
    }
    use std::hash::{BuildHasher, Hasher};
    let mut out = Vec::with_capacity(n + 8);
    let mut k = 0u64;
    while out.len() < n {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(k);
        k += 1;
        out.extend_from_slice(&h.finish().to_le_bytes());
    }
    out.truncate(n);
    out
}

type IdFn = Box<dyn FnMut() -> String + Send>;

#[derive(Clone)]
pub struct Platform {
    /// `darwin`, `win32` or `linux`.
    pub os: String,
    pub dirs: Dirs,
    /// `process.env`: the host reads `PORTABLE_EXECUTABLE_DIR` from here.
    pub env: BTreeMap<String, String>,
    /// Minutes east of UTC of the local time zone (the JS `Date` local getters, used for the name of a draft). The UI crate sets it.
    pub local_offset_min: i32,
    clock: Arc<dyn Clock>,
    ids: Arc<Mutex<IdFn>>,
}

impl Platform {
    /// The real thing: system clock, system random source, this machine's platform name and environment.
    pub fn system(dirs: Dirs) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let c2 = clock.clone();
        let mut gen = ids::create(move || c2.now_ms(), random_bytes);
        Platform { os: system_os().into(), dirs, env: std::env::vars().collect(), local_offset_min: 0, clock, ids: Arc::new(Mutex::new(Box::new(move || gen.next()))) }
    }
    /// For tests: the platform name, the clock and the environment are chosen by the caller; identifiers come from the same clock.
    pub fn with(dirs: Dirs, os: &str, clock: Arc<dyn Clock>, env: BTreeMap<String, String>) -> Self {
        let c2 = clock.clone();
        let mut gen = ids::create(move || c2.now_ms(), random_bytes);
        Platform { os: os.into(), dirs, env, local_offset_min: 0, clock, ids: Arc::new(Mutex::new(Box::new(move || gen.next()))) }
    }
    /// Identifiers from a given function (tests that need fixed ones).
    pub fn with_ids(mut self, f: impl FnMut() -> String + Send + 'static) -> Self {
        self.ids = Arc::new(Mutex::new(Box::new(f)));
        self
    }
    pub fn is_win(&self) -> bool { self.os == "win32" }
    pub fn now_ms(&self) -> f64 { self.clock.now_ms() }
    pub fn now_iso(&self) -> String { iso_of(self.now_ms()) }
    pub fn mint_id(&self) -> String { (self.ids.lock().unwrap())() }
    pub fn user_data(&self) -> &std::path::Path { &self.dirs.user_data }
    pub fn clock(&self) -> Arc<dyn Clock> { self.clock.clone() }
}

/// `new Date(ms).toISOString()`.
pub fn iso_of(ms: f64) -> String {
    let f = time::fields(ms.trunc());
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", f.year, f.month, f.day, f.hour, f.min, f.sec, f.ms)
}
