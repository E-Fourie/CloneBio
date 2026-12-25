//! SHA-256 of a byte array, used to identify an original picture. Port of `main:app/js/core/hash.js`.
//!
//! The JS has its own copy of the algorithm (constants derived from the primes); the digest is the same one
//! as `sha256.rs`, so this module simply uses that implementation. The parity fixtures check both against the JS.

/// SHA-256 of bytes: 64 lower-case hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    crate::sha256::sha256_hex(bytes)
}
