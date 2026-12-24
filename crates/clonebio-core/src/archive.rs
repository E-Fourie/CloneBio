//! Reading ZIP archives and gzip / BGZF files, in pure Rust (the inflate is `flate2`'s Rust backend).
//!
//! ZIP: the layout of PKWARE's APPNOTE.TXT (end-of-central-directory record, central directory, local file headers); entries stored or
//! deflated are read, anything else (encrypted, other methods) is skipped and counted. gzip (RFC 1952) and BGZF (a run of gzip
//! members, which `MultiGzDecoder` reads in one go). Every read is capped, so a small file that inflates to a huge one is refused.

use std::io::Read;

/// The most one archive may inflate to: a lab file is never this big, a zip bomb is.
pub const MAX_INFLATED: u64 = 400 * 1024 * 1024;

pub fn is_gzip(b: &[u8]) -> bool { b.len() > 2 && b[0] == 0x1f && b[1] == 0x8b }
pub fn is_zip(b: &[u8]) -> bool { b.len() >= 22 && (b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06")) }

fn capped(mut r: impl Read) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    r.by_ref().take(MAX_INFLATED + 1).read_to_end(&mut out).map_err(|e| format!("The compressed data is damaged: {e}"))?;
    if out.len() as u64 > MAX_INFLATED { return Err("The file inflates to more than 400 MB, which is not a sequence file.".into()) }
    Ok(out)
}

/// The bytes inside a gzip or BGZF file.
pub fn gunzip(b: &[u8]) -> Result<Vec<u8>, String> { capped(flate2::read::MultiGzDecoder::new(b)) }

/// One file of an archive.
#[derive(Debug, Clone)]
pub struct Entry { pub path: String, pub data: Vec<u8> }

/// What was read from a ZIP: its files, and how many entries could not be read (encrypted, an unknown method, damaged).
#[derive(Debug, Clone, Default)]
pub struct Zip { pub entries: Vec<Entry>, pub skipped: usize }

fn u16le(b: &[u8], at: usize) -> Option<usize> { Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize) }
fn u32le(b: &[u8], at: usize) -> Option<usize> { Some(u32::from_le_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?]) as usize) }

/// Reads every file of a ZIP (directories are left out).
pub fn read_zip(b: &[u8]) -> Result<Zip, String> {
    const BAD: &str = "This is not a readable ZIP file.";
    // the end-of-central-directory record is the last 22+ bytes: find its signature scanning back over a possible comment
    let lo = b.len().saturating_sub(22 + 65535);
    let eocd = (lo..=b.len().saturating_sub(22)).rev().find(|&i| b[i..].starts_with(b"PK\x05\x06")).ok_or(BAD)?;
    let count = u16le(b, eocd + 10).ok_or(BAD)?;
    let cd = u32le(b, eocd + 16).ok_or(BAD)?;
    let mut z = Zip::default();
    let mut p = cd;
    let mut total: u64 = 0;
    for _ in 0..count {
        if b.get(p..p + 4) != Some(b"PK\x01\x02") { return Err(BAD.into()) }
        let flags = u16le(b, p + 8).ok_or(BAD)?;
        let method = u16le(b, p + 10).ok_or(BAD)?;
        let csize = u32le(b, p + 20).ok_or(BAD)?;
        let usize_ = u32le(b, p + 24).ok_or(BAD)?;
        let (nl, el, cl) = (u16le(b, p + 28).ok_or(BAD)?, u16le(b, p + 30).ok_or(BAD)?, u16le(b, p + 32).ok_or(BAD)?);
        let local = u32le(b, p + 42).ok_or(BAD)?;
        let name = String::from_utf8_lossy(b.get(p + 46..p + 46 + nl).ok_or(BAD)?).into_owned();
        p += 46 + nl + el + cl;
        if name.ends_with('/') { continue }
        // a name with .. or a drive would be dangerous to anything that wrote it out; nothing here writes, but keep names plain
        if name.split(['/', '\\']).any(|c| c == "..") { z.skipped += 1; continue }
        if flags & 1 != 0 || !matches!(method, 0 | 8) { z.skipped += 1; continue }
        total += usize_ as u64;
        if total > MAX_INFLATED { return Err("The archive inflates to more than 400 MB, which is not a sequence archive.".into()) }
        // the local header repeats the name and extra field with lengths of its own
        if b.get(local..local + 4) != Some(b"PK\x03\x04") { z.skipped += 1; continue }
        let start = local + 30 + u16le(b, local + 26).ok_or(BAD)? + u16le(b, local + 28).ok_or(BAD)?;
        let Some(raw) = b.get(start..start.saturating_add(csize)) else { z.skipped += 1; continue };
        let data = if method == 0 { raw.to_vec() } else { match capped(flate2::read::DeflateDecoder::new(raw)) { Ok(d) => d, Err(_) => { z.skipped += 1; continue } } };
        z.entries.push(Entry { path: name, data });
    }
    Ok(z)
}

/// Writes a ZIP of stored (uncompressed) files, for tests and exports that bundle several records. CRC-32 per the ZIP specification.
pub fn write_zip_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    fn crc32(d: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &x in d { c ^= x as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 } } }
        !c
    }
    let (mut out, mut cd) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);          // version, flags, stored, time 0, date 1980-01-01
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        cd.extend_from_slice(b"PK\x01\x02");
        cd.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
        cd.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);          // extra, comment, disk, internal attrs, external attrs
        cd.extend_from_slice(&off.to_le_bytes());
        cd.extend_from_slice(name.as_bytes());
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&cd);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}
