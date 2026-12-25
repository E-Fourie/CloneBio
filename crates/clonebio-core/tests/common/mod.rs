//! Shared by the parity tests: fixtures are stored gzip-compressed (`name.json.gz`, written by `node d415f88:scripts/rust-parity-gen.js`).
#![allow(dead_code)]
use std::io::Read;

/// The text of the fixture at `path` (a `.json` path): reads `path.gz` and decompresses it, or the plain file when there is no `.gz`.
pub fn read_fixture(path: &str) -> String {
    let gz = format!("{path}.gz");
    match std::fs::read(&gz) {
        Ok(bytes) => {
            let mut text = String::new();
            flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text).unwrap_or_else(|e| panic!("{gz}: {e}"));
            text
        }
        Err(_) => std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}")),
    }
}
