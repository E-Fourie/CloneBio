//! CloneBio's pure store layer: the Rust port of `main:app/js/store/*.js` (and the state logic of `main:app/js/library-store.js`).
//! These modules decide; the host does the writing. Nothing here reads a file, a clock or a random source: those are given in,
//! exactly as the JavaScript takes them. Each module is checked against the JavaScript by `tests/parity_store.rs`.

pub mod batcher;
pub mod conflictnames;
pub mod crashreport;
pub mod devicestate;
pub mod diskstamp;
pub mod drafts;
pub mod folderdiff;
pub mod identity;
pub mod indexcache;
pub mod js;
pub mod legacykeys;
pub mod legacyplan;
pub mod librarystore;
pub mod seqcompare;
pub mod sidecar;
pub mod statestore;
pub mod time;
pub mod versions;
