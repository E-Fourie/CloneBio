//! Has a file changed on disk since it was last read or written? Port of `main:app/js/store/diskstamp.js`.

use serde::{Deserialize, Serialize};

/// What was seen of a file: `sha256` is only there when the bytes were read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: f64,
    #[serde(rename = "mtimeMs")]
    pub mtime_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

fn same_stat(b: &Stamp, n: &Stamp) -> bool { b.size == n.size && b.mtime_ms == n.mtime_ms }
fn has_hash(n: &Stamp) -> bool { n.sha256.as_deref().is_some_and(|s| !s.is_empty()) }

/// Are the bytes needed to settle the verdict?
pub fn needs_hash(baseline: Option<&Stamp>, now: Option<&Stamp>) -> bool {
    match (baseline, now) { (Some(b), Some(n)) => !same_stat(b, n) && !has_hash(n), _ => false }
}

/// `same`, `touched`, `changed`, `missing` or `unknown`.
pub fn verdict(baseline: Option<&Stamp>, now: Option<&Stamp>) -> &'static str {
    let Some(n) = now else { return if baseline.is_some() { "missing" } else { "unknown" } };
    let Some(b) = baseline else { return "unknown" };
    if same_stat(b, n) { return "same" }
    if !has_hash(n) { return "unknown" }
    if n.sha256 == b.sha256 { "touched" } else { "changed" }
}
