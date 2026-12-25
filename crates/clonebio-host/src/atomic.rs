//! Writing a small file so that a crash or a full disk never leaves it half written. Port of `main:electron/atomic.js`.
//! The text goes to a hidden temporary file in the same folder, is flushed to disk, and only then replaces the real file in one
//! step. If anything fails, the old file is still there untouched and the temporary file is removed. On Windows another program
//! (a virus scanner, a sync tool) can hold the file for a moment, so the final step is tried again a few times before giving up.

use crate::fsutil::{base36, basename, dirname};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// The errors the JS retries on: `EPERM`, `EBUSY`, `EACCES`.
pub fn is_retryable(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy)
        || (cfg!(windows) && matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33)))
        || (cfg!(unix) && matches!(e.raw_os_error(), Some(1) | Some(13) | Some(16)))
}

/// Options (all optional, for tests): `retries` (default 8), `delay_ms` (default 200), `wait(ms)` and a replacement for the
/// rename (the test hook that stands for `fsImpl`).
pub struct AtomicOpts<'a> {
    pub retries: u32,
    pub delay_ms: u64,
    pub wait: Option<&'a mut dyn FnMut(u64)>,
    pub rename: Option<&'a mut dyn FnMut(&Path, &Path) -> io::Result<()>>,
}
impl Default for AtomicOpts<'_> {
    fn default() -> Self { AtomicOpts { retries: 8, delay_ms: 200, wait: None, rename: None } }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_name(file: &Path) -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    format!(".{}.{}.{}{}.tmp", basename(file), std::process::id(), base36(ms), base36(COUNTER.fetch_add(1, Ordering::Relaxed)))
}

pub fn write_file_atomic(file: &Path, data: &[u8]) -> io::Result<()> { write_file_atomic_with(file, data, AtomicOpts::default()) }

pub fn write_file_atomic_with(file: &Path, data: &[u8], mut o: AtomicOpts) -> io::Result<()> {
    let tmp = dirname(file).join(temp_name(file));
    let result = (|| -> io::Result<()> {
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        let mut attempt = 0u32;
        loop {
            let r = match o.rename.as_mut() { Some(r) => r(&tmp, file), None => std::fs::rename(&tmp, file) };
            match r {
                Ok(()) => break,
                Err(e) => {
                    if !is_retryable(&e) || attempt >= o.retries { return Err(e) }
                    let ms = o.delay_ms * (attempt as u64 + 1);
                    match o.wait.as_mut() { Some(w) => w(ms), None => std::thread::sleep(std::time::Duration::from_millis(ms)) }
                    attempt += 1;
                }
            }
        }
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&tmp); }
    result
}

/// Convenience for text.
pub fn write_text_atomic(file: &Path, text: &str) -> io::Result<()> { write_file_atomic(file, text.as_bytes()) }
