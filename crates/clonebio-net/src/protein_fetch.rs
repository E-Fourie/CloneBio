//! Fetches one protein record from NCBI's public protein database (Entrez efetch). Port of `main:electron/protein-fetch.js`.
//! It runs only after the person has pressed a button and agreed in a confirmation box, and sends one accession and the tool name.

use crate::transport::{NetError, Request, Transport};
use clonebio_core::protein_import as imp;
use std::time::Duration;

pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const TIMEOUT_MS: u64 = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched { pub text: String, pub url: String, pub accession: String }

pub fn fetch_record(accession: &str, transport: &dyn Transport) -> Result<Fetched, String> {
    let req = imp::build_request(accession)?;
    // the transport ceiling is generous (bytes); the 2 MB rule below counts UTF-16 units like the JS did
    let r = Request::get(req.url.clone()).timeout(Duration::from_millis(TIMEOUT_MS)).max_bytes(MAX_BYTES * 4);
    let res = transport.send(&r).map_err(|e| match e {
        NetError::Timeout => "NCBI did not answer within 20 seconds.".to_string(),
        NetError::TooLarge => "The record is larger than 2 MB and was not read.".to_string(),
        other => other.to_string(),
    })?;
    if !res.ok() { return Err(format!("NCBI answered with an error ({}). Check the accession or try again in a few minutes.", res.status)) }
    let text = res.text();
    if text.encode_utf16().count() > MAX_BYTES { return Err("The record is larger than 2 MB and was not read.".into()) }
    Ok(Fetched { text, url: req.url, accession: imp::check_accession(accession).accession.unwrap_or_default() })
}
