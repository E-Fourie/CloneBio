//! Fetches a 3D structure for the structure viewer, only after the person pressed a button and agreed in a dialog:
//! * `fetch_pdb`: an entry from the RCSB PDB by its 4-character id (https://files.rcsb.org/download/ID.pdb.gz, falling back to .cif.gz for
//!   entries too large for the PDB format). The PDB archive is CC0.
//! * `fetch_alphafold`: an AlphaFold DB model by UniProt accession (https://alphafold.ebi.ac.uk/api/prediction/ACC names the model file).
//!   AlphaFold DB data is CC-BY 4.0: [`ALPHAFOLD_ATTRIBUTION`] must be shown with it.
//!
//! Only these two hosts are added to the strict allow-list; redirects off them are refused by the transport. Downloads are capped at
//! [`MAX_DOWNLOAD`] compressed and [`MAX_TEXT`] inflated, with a time limit. Only the id/accession is sent (and the tool name).
use crate::transport::{NetError, Request, Transport};
use std::io::Read;
use std::time::Duration;

pub const MAX_DOWNLOAD: usize = 40 * 1024 * 1024;
pub const MAX_TEXT: usize = 250 * 1024 * 1024;
pub const TIMEOUT_MS: u64 = 40_000;
pub const ALPHAFOLD_ATTRIBUTION: &str = "AlphaFold Protein Structure Database: Jumper et al. 2021, Nature 596, 583; Varadi et al. 2024, Nucleic Acids Res. 52, D368. Model data is licensed CC-BY 4.0.";
pub const PDB_ATTRIBUTION: &str = "Protein Data Bank (RCSB PDB), data released under CC0.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched { pub text: String, pub url: String, pub id: String, pub name: String, pub source: String, pub attribution: String, pub mmcif: bool }

/// A PDB id: 4 characters, a digit 1-9 first, then letters or digits.
pub fn check_pdb_id(s: &str) -> Result<String, String> {
    let t = s.trim().to_ascii_uppercase();
    let b = t.as_bytes();
    if b.len() == 4 && (b'1'..=b'9').contains(&b[0]) && b.iter().all(|c| c.is_ascii_alphanumeric()) { Ok(t) } else { Err("A PDB id is 4 characters, like 1UBQ or 4HHB.".into()) }
}

/// A UniProt accession (the 6 or 10 character forms of the UniProt documentation).
pub fn check_uniprot(s: &str) -> Result<String, String> {
    let t = s.trim().to_ascii_uppercase();
    let b: Vec<char> = t.chars().collect();
    let al = |c: char| c.is_ascii_uppercase();
    let an = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit();
    let d = |c: char| c.is_ascii_digit();
    let ok6 = b.len() == 6 && ((matches!(b[0], 'O' | 'P' | 'Q') && d(b[1]) && an(b[2]) && an(b[3]) && an(b[4]) && d(b[5]))
        || (al(b[0]) && !matches!(b[0], 'O' | 'P' | 'Q') && d(b[1]) && al(b[2]) && an(b[3]) && an(b[4]) && d(b[5])));
    let ok10 = b.len() == 10 && al(b[0]) && d(b[1]) && al(b[2]) && an(b[3]) && an(b[4]) && d(b[5]) && al(b[6]) && an(b[7]) && an(b[8]) && d(b[9]);
    if ok6 || ok10 { Ok(t) } else { Err("A UniProt accession looks like P69905 or Q8N158.".into()) }
}

/// Inflates a gzip stream, refusing to go past `max` bytes.
pub fn gunzip(bytes: &[u8], max: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut r = flate2::read::GzDecoder::new(bytes).take(max as u64 + 1);
    r.read_to_end(&mut out).map_err(|e| format!("The file is not valid gzip: {e}"))?;
    if out.len() > max { return Err("The file is larger than allowed once unpacked and was not read.".into()) }
    Ok(out)
}

fn get(url: &str, tr: &dyn Transport) -> Result<crate::transport::Response, String> {
    let r = Request::get(url.to_string()).timeout(Duration::from_millis(TIMEOUT_MS)).max_bytes(MAX_DOWNLOAD);
    tr.send(&r).map_err(|e| match e {
        NetError::Timeout => "The server did not answer within 40 seconds.".to_string(),
        NetError::TooLarge => "The file is larger than 40 MB and was not read.".to_string(),
        other => other.to_string(),
    })
}

fn text_of(body: &[u8], url: &str) -> Result<String, String> {
    let raw = if body.len() > 2 && body[0] == 0x1f && body[1] == 0x8b { gunzip(body, MAX_TEXT)? } else { body.to_vec() };
    if raw.len() > MAX_TEXT { return Err("The file is too large.".into()) }
    let _ = url;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

pub fn fetch_pdb(id: &str, tr: &dyn Transport) -> Result<Fetched, String> {
    let id = check_pdb_id(id)?;
    for (ext, cif) in [("pdb.gz", false), ("cif.gz", true)] {
        let url = format!("https://files.rcsb.org/download/{id}.{ext}");
        let r = get(&url, tr)?;
        if r.status == 404 { continue }
        if !r.ok() { return Err(format!("The PDB answered with an error ({}). Check the id or try again in a few minutes.", r.status)) }
        let text = text_of(&r.body, &url)?;
        return Ok(Fetched { text, url, name: id.clone(), id, source: "RCSB PDB".into(), attribution: PDB_ATTRIBUTION.into(), mmcif: cif });
    }
    Err(format!("The PDB has no entry {id}."))
}

pub fn fetch_alphafold(acc: &str, tr: &dyn Transport) -> Result<Fetched, String> {
    let acc = check_uniprot(acc)?;
    let api = format!("https://alphafold.ebi.ac.uk/api/prediction/{acc}");
    let r = get(&api, tr)?;
    if r.status == 404 { return Err(format!("AlphaFold DB has no model for {acc}.")) }
    if !r.ok() { return Err(format!("AlphaFold DB answered with an error ({}). Try again in a few minutes.", r.status)) }
    let v: serde_json::Value = serde_json::from_slice(&r.body).map_err(|_| "AlphaFold DB sent an answer that could not be read.".to_string())?;
    let m = v.as_array().and_then(|a| a.first()).ok_or_else(|| format!("AlphaFold DB has no model for {acc}."))?;
    let (url, cif) = match m.get("pdbUrl").and_then(|x| x.as_str()) { Some(u) => (u.to_string(), false), None => (m.get("cifUrl").and_then(|x| x.as_str()).ok_or("AlphaFold DB named no model file.")?.to_string(), true) };
    if !url.starts_with("https://alphafold.ebi.ac.uk/files/") { return Err("AlphaFold DB named a file somewhere else, so it was not fetched.".into()) }
    let r = get(&url, tr)?;
    if !r.ok() { return Err(format!("AlphaFold DB answered with an error ({}) for the model file.", r.status)) }
    let text = text_of(&r.body, &url)?;
    let entry = m.get("modelEntityId").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Ok(Fetched { text, url, name: if entry.is_empty() { format!("AF-{acc}") } else { entry }, id: acc, source: "AlphaFold DB".into(), attribution: ALPHAFOLD_ATTRIBUTION.into(), mmcif: cif })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{FakeTransport, Response};
    use std::io::Write;

    fn gz(s: &str) -> Vec<u8> { let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()); e.write_all(s.as_bytes()).unwrap(); e.finish().unwrap() }

    #[test]
    fn ids() {
        assert_eq!(check_pdb_id(" 1ubq ").unwrap(), "1UBQ");
        for bad in ["", "ABCD", "1UB", "1UBQ1", "1U-Q", "0ABC"] { assert!(check_pdb_id(bad).is_err(), "{bad}") }
        for ok in ["P69905", "Q8N158", "A0A024R161", "O00001", "p0cg48"] { assert!(check_uniprot(ok).is_ok(), "{ok}") }
        for bad in ["", "123456", "P6990", "../etc", "P69905/x"] { assert!(check_uniprot(bad).is_err(), "{bad}") }
    }
    #[test]
    fn pdb_fetch_uses_the_exact_host_and_inflates() {
        let tr = FakeTransport::new(|r, _| { assert!(r.url.starts_with("https://files.rcsb.org/download/1UBQ.")); Ok(Response { status: 200, body: gz("HEADER    X\nATOM") }) });
        let f = fetch_pdb("1ubq", &tr).unwrap();
        assert_eq!(f.url, "https://files.rcsb.org/download/1UBQ.pdb.gz");
        assert!(f.text.starts_with("HEADER") && !f.mmcif);
        assert_eq!(tr.calls.borrow()[0].max_bytes, MAX_DOWNLOAD);
        assert_eq!(tr.calls.borrow()[0].timeout, Duration::from_millis(TIMEOUT_MS));
    }
    #[test]
    fn pdb_falls_back_to_cif_then_reports_missing() {
        let tr = FakeTransport::new(|r, _| Ok(Response { status: if r.url.ends_with("pdb.gz") { 404 } else { 200 }, body: gz("data_9XYZ") }));
        let f = fetch_pdb("9XYZ", &tr).unwrap();
        assert!(f.mmcif && f.url.ends_with("9XYZ.cif.gz"));
        let none = FakeTransport::new(|_, _| Ok(Response { status: 404, body: vec![] }));
        assert!(fetch_pdb("1ABC", &none).unwrap_err().contains("no entry"));
    }
    #[test]
    fn alphafold_two_step_and_attribution() {
        let tr = FakeTransport::new(|r, n| {
            if n == 1 { assert_eq!(r.url, "https://alphafold.ebi.ac.uk/api/prediction/P0CG48"); Ok(Response { status: 200, body: br#"[{"modelEntityId":"AF-P0CG48-F1","pdbUrl":"https://alphafold.ebi.ac.uk/files/AF-P0CG48-F1-model_v6.pdb"}]"#.to_vec() }) }
            else { assert_eq!(r.url, "https://alphafold.ebi.ac.uk/files/AF-P0CG48-F1-model_v6.pdb"); Ok(Response { status: 200, body: b"ATOM".to_vec() }) }
        });
        let f = fetch_alphafold("P0CG48", &tr).unwrap();
        assert_eq!(f.name, "AF-P0CG48-F1");
        assert!(f.attribution.contains("CC-BY 4.0"));
        assert_eq!(tr.call_count(), 2);
    }
    #[test]
    fn alphafold_refuses_a_file_url_on_another_host() {
        let tr = FakeTransport::new(|_, _| Ok(Response { status: 200, body: br#"[{"pdbUrl":"https://evil.example/x.pdb"}]"#.to_vec() }));
        assert!(fetch_alphafold("P0CG48", &tr).unwrap_err().contains("somewhere else"));
        assert_eq!(tr.call_count(), 1);
    }
    #[test]
    fn real_transport_allows_exactly_these_hosts() {
        use crate::transport::{check_allowed, ALLOWED_HOSTS};
        assert!(check_allowed("https://files.rcsb.org/download/1UBQ.pdb.gz", ALLOWED_HOSTS).is_ok());
        assert!(check_allowed("https://alphafold.ebi.ac.uk/files/x.pdb", ALLOWED_HOSTS).is_ok());
        assert!(check_allowed("https://rcsb.org/x", ALLOWED_HOSTS).is_err());
        assert!(check_allowed("http://files.rcsb.org/x", ALLOWED_HOSTS).is_err());
        assert!(check_allowed("https://files.rcsb.org.evil.com/x", ALLOWED_HOSTS).is_err());
    }
    #[test]
    fn gunzip_limit() {
        let g = gz(&"A".repeat(1000));
        assert!(gunzip(&g, 999).is_err());
        assert_eq!(gunzip(&g, 1000).unwrap().len(), 1000);
        assert!(gunzip(b"nope", 10).is_err());
    }
}
