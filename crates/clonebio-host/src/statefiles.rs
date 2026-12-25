//! The state store's file side: reads and writes the app's own small files in its data folder, only under fixed names, each write
//! atomic. The page never names a path; it can only ask for one of these names. Port of `main:electron/statefiles.js`.

use crate::atomic::write_file_atomic;
use crate::error::{HostError, Result};
use crate::portable::{map_device_state, PathMap};
use clonebio_store::statestore;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;

pub struct StateFiles {
    dir: PathBuf,
    map: PathMap,
    names: HashSet<String>,
}

impl StateFiles {
    /// `dir`: the data folder. `map`: for the portable exe, the paths in the saved arrangement are kept relative to the exe's folder.
    pub fn new(dir: &Path, map: PathMap) -> Self { StateFiles { dir: dir.to_path_buf(), map, names: statestore::names().into_iter().collect() } }
    /// Another list of allowed names (tests).
    pub fn with_names(mut self, names: &[&str]) -> Self { self.names = names.iter().map(|s| s.to_string()).collect(); self }

    fn check(&self, name: &str) -> Result<PathBuf> {
        if !self.names.contains(name) { return Err(HostError::new("That file is not one the app keeps.")) }
        Ok(self.dir.join(name))
    }
    fn remap(&self, name: &str, text: String, out: bool) -> String {
        if !self.map.is_portable() || name != "device-state.json" { return text }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return text };
        let f = |s: &str| if out { self.map.map_out(s) } else { self.map.map_in(s) };
        serde_json::to_string_pretty(&map_device_state(&v, &f)).map(|t| t + "\n").unwrap_or(text)
    }

    /// The text of the file, or `None` when it is not there.
    pub fn read(&self, name: &str) -> Result<Option<String>> {
        let file = self.check(name)?;
        match std::fs::read(&file) {
            Ok(b) => Ok(Some(self.remap(name, String::from_utf8_lossy(&b).into_owned(), false))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    pub fn write(&self, name: &str, text: &str) -> Result<()> {
        let file = self.check(name)?;
        if text.len() > MAX_BYTES { return Err(HostError::new("That is too big to keep.")) }
        std::fs::create_dir_all(&self.dir)?;
        write_file_atomic(&file, self.remap(name, text.to_string(), true).as_bytes())?;
        Ok(())
    }
}

/// The store reads and writes through this.
impl statestore::Files for StateFiles {
    fn read(&mut self, name: &str) -> std::result::Result<Option<String>, String> { StateFiles::read(self, name).map_err(|e| e.message) }
    fn write(&mut self, name: &str, text: &str) -> std::result::Result<(), String> { StateFiles::write(self, name, text).map_err(|e| e.message) }
}
