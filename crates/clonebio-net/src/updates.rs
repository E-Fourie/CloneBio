//! Looks for a newer CloneBio on GitHub Releases. Port of `main:electron/updates.js`.
//!
//! Releases are not signed and carry no signed manifest: the feed is GitHub's public release list, and a download is trusted only after it matches
//! the SHA256SUMS file of the same release (see `macupdate`). Anyone can build and publish their own copy the same way.

use crate::transport::{Request, Transport};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::time::Duration;

pub const REPO: &str = "E-Fourie/CloneBio";
/// The newest releases, not just "latest": CloneBio's releases are marked as betas, which "latest" skips.
pub const API: &str = "https://api.github.com/repos/E-Fourie/CloneBio/releases?per_page=10";
pub const PAGE_PREFIX: &str = "https://github.com/E-Fourie/CloneBio/";
/// The check runs about once a day.
pub const CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;

/// Whether the daily check is due. `last` is when the last successful check finished (unix ms), if there was one.
pub fn check_due(last: Option<i64>, now: i64) -> bool {
    match last { None => true, Some(l) => now < l || now - l >= CHECK_INTERVAL_MS }
}

#[derive(Debug, Clone, Default)]
pub struct Env { pub platform: String, pub portable: bool }

#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    Available { version: String, url: String, notes: String, download: Option<String>, sums: Option<String> },
    Latest { version: String },
    Error { message: String },
}

impl Check {
    pub fn to_json(&self) -> Value {
        match self {
            Check::Available { version, url, notes, download, sums } => json!({ "state": "available", "version": version, "url": url, "notes": notes, "download": download, "sums": sums }),
            Check::Latest { version } => json!({ "state": "latest", "version": version }),
            Check::Error { message } => json!({ "state": "error", "message": message }),
        }
    }
}

/// -1, 0 or 1 comparing dotted versions such as 0.9.1 and 0.10.0 (a leading v is ignored; a release outranks its own -beta or -rc versions).
pub fn compare(a: &str, b: &str) -> i32 {
    fn split(v: &str) -> (String, String) {
        let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
        let s = v.split('+').next().unwrap_or("");
        match s.find('-') { Some(i) => (s[..i].to_string(), s[i + 1..].to_string()), None => (s.to_string(), String::new()) }
    }
    // parseInt(n, 10) || 0
    fn int(n: &str) -> f64 {
        let t = n.trim_start();
        let (neg, t) = match t.strip_prefix('-') { Some(r) => (true, r), None => (false, t.strip_prefix('+').unwrap_or(t)) };
        let d: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if d.is_empty() { return 0.0 }
        let v: f64 = d.parse().unwrap_or(0.0);
        if neg { -v } else { v }
    }
    let ((na, pa), (nb, pb)) = (split(a), split(b));
    let x: Vec<f64> = na.split('.').map(int).collect();
    let y: Vec<f64> = nb.split('.').map(int).collect();
    for i in 0..x.len().max(y.len()) {
        let d = x.get(i).copied().unwrap_or(0.0) - y.get(i).copied().unwrap_or(0.0);
        if d != 0.0 { return if d < 0.0 { -1 } else { 1 } }
    }
    if pa == pb { return 0 }
    if pa.is_empty() { return 1 }
    if pb.is_empty() { return -1 }
    let qa: Vec<&str> = pa.split('.').collect();
    let qb: Vec<&str> = pb.split('.').collect();
    let isnum = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    for i in 0..qa.len().max(qb.len()) {
        let (Some(p), Some(q)) = (qa.get(i), qb.get(i)) else { return if qa.get(i).is_none() { -1 } else { 1 } };
        let (ia, ib) = (isnum(p), isnum(q));
        if ia && ib {
            let d = p.parse::<f64>().unwrap_or(0.0) - q.parse::<f64>().unwrap_or(0.0);
            if d != 0.0 { return if d < 0.0 { -1 } else { 1 } }
        } else if ia != ib { return if ia { -1 } else { 1 } }
        else if p != q { return match p.cmp(q) { Ordering::Less => -1, _ => 1 } }
    }
    0
}

fn truthy(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) => false, Some(Value::Bool(b)) => *b, Some(Value::String(s)) => !s.is_empty(), Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(true), _ => true }
}
fn js_string(v: Option<&Value>) -> String {
    match v { Some(Value::String(s)) => s.clone(), Some(Value::Number(n)) => n.to_string(), Some(Value::Bool(b)) => b.to_string(), _ => String::new() }
}

pub fn check(current: &str, transport: &dyn Transport, env: &Env) -> Check {
    let err = |m: &str| Check::Error { message: m.to_string() };
    let req = Request::get(API).header("Accept", "application/vnd.github+json").header("User-Agent", "CloneBio-update-check").timeout(Duration::from_secs(20)).max_bytes(8 * 1024 * 1024);
    let res = match transport.send(&req) { Ok(r) => r, Err(_) => return err("Could not reach GitHub. Check your internet connection.") };
    if res.status == 404 { return err("No public release was found yet.") }
    if !res.ok() { return Check::Error { message: format!("GitHub answered with an error ({}).", res.status) } }
    let Ok(parsed) = serde_json::from_slice::<Value>(&res.body) else { return err("GitHub sent something unreadable.") };
    let mut r = parsed;
    if let Value::Array(list) = &r {
        let real: Vec<&Value> = list.iter().filter(|x| x.is_object() && !truthy(x.get("draft")) && truthy(x.get("tag_name"))).collect();
        if real.is_empty() { return err("No public release was found yet.") }
        let mut best = real[0];
        for x in &real[1..] { if compare(&js_string(best.get("tag_name")), &js_string(x.get("tag_name"))) < 0 { best = x } }
        r = best.clone();
    }
    let tag = js_string(r.get("tag_name"));
    let version = tag.strip_prefix(['v', 'V']).unwrap_or(&tag).to_string();
    if version.is_empty() { return err("The latest release has no version number.") }
    let url = match r.get("html_url").and_then(Value::as_str) { Some(u) if u.starts_with(PAGE_PREFIX) => u.to_string(), _ => format!("{PAGE_PREFIX}releases/latest") };
    if compare(current, &version) < 0 {
        let body = if truthy(r.get("body")) { js_string(r.get("body")) } else { String::new() };
        let units: Vec<u16> = body.encode_utf16().take(1500).collect();
        return Check::Available { version, url, notes: String::from_utf16_lossy(&units), download: pick_asset(r.get("assets"), &env.platform, env.portable), sums: pick_sums(r.get("assets")) };
    }
    Check::Latest { version }
}

fn own_asset(a: &Value) -> Option<(&str, &str)> {
    let n = a.get("name")?.as_str()?;
    let u = a.get("browser_download_url")?.as_str()?;
    u.starts_with(&format!("{PAGE_PREFIX}releases/download/")).then_some((n, u))
}

/// The release file that suits this computer (None if there is none). Only files on CloneBio's own release downloads are ever returned.
pub fn pick_asset(assets: Option<&Value>, platform: &str, portable: bool) -> Option<String> {
    let list = assets.and_then(Value::as_array)?;
    list.iter().filter_map(own_asset).find(|(n, _)| {
        let l = n.to_lowercase();
        match platform {
            "darwin" => l.ends_with(".dmg"),
            "win32" => l.ends_with(".exe") && l.contains("portable") == portable,
            _ => false,
        }
    }).map(|(_, u)| u.to_string())
}

/// The checksum file of a release, which an update is checked against before it is installed.
pub fn pick_sums(assets: Option<&Value>) -> Option<String> {
    let list = assets.and_then(Value::as_array)?;
    list.iter().filter_map(own_asset).find(|(n, _)| { let l = n.to_lowercase(); l == "sha256sums" || l == "sha256sums.txt" }).map(|(_, u)| u.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Download, verify against the release checksums, install (Mac: `macupdate`; installed Windows copy: run the setup file).
    Install,
    /// Only show the release page (portable Windows exe, a copy that is not packaged, or a release without the files an install needs).
    OpenReleasePage,
}

/// What the Update button does on this computer. The portable Windows exe never installs anything: it opens the release page.
pub fn plan(platform: &str, portable: bool, packaged: bool, download: bool, sums: bool) -> Action {
    if !packaged || portable || !download || !sums { return Action::OpenReleasePage }
    match platform { "darwin" | "win32" => Action::Install, _ => Action::OpenReleasePage }
}
