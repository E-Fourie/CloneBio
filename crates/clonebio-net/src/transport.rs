//! The one door to the internet. Everything that talks to a server does it through [`Transport`], so tests use a fake and run offline.
//!
//! [`UreqTransport`] is the real one. It follows the rules the Electron app kept in its main process:
//! - only `https://` addresses on a fixed list of hosts (NCBI's BLAST and Entrez servers, GitHub's API, pages and release CDN);
//! - redirects are followed by hand, at most [`MAX_REDIRECTS`], and every hop must pass the same host test (the JS `fetch` followed up to 20
//!   redirects to anywhere; this is deliberately stricter, and says so in the error);
//! - every request has a timeout and a size ceiling, and a body that goes over the ceiling is an error, never a silent cut;
//! - nothing is sent unless a caller asks (no background calls live in this crate; the daily update check is scheduled by the app).

use std::io::{Read, Write};
use std::time::Duration;

pub const MAX_REDIRECTS: usize = 5;
/// Hosts the app may talk to. A redirect to anything else is refused.
pub const ALLOWED_HOSTS: &[&str] = &[
    "blast.ncbi.nlm.nih.gov",
    "eutils.ncbi.nlm.nih.gov",
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    // structure viewer: RCSB PDB entry files (CC0) and AlphaFold DB models (CC-BY 4.0)
    "files.rcsb.org",
    "alphafold.ebi.ac.uk",
];
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method { Get, Post }

#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
    /// The most response bytes accepted; more is [`NetError::TooLarge`].
    pub max_bytes: usize,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Request {
        Request { method: Method::Get, url: url.into(), headers: vec![], body: None, timeout: DEFAULT_TIMEOUT, max_bytes: DEFAULT_MAX_BYTES }
    }
    pub fn post(url: impl Into<String>, body: Vec<u8>) -> Request {
        Request { method: Method::Post, body: Some(body), ..Request::get(url) }
    }
    pub fn header(mut self, k: &str, v: &str) -> Request { self.headers.push((k.to_string(), v.to_string())); self }
    pub fn timeout(mut self, t: Duration) -> Request { self.timeout = t; self }
    pub fn max_bytes(mut self, n: usize) -> Request { self.max_bytes = n; self }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool { (200..300).contains(&self.status) }
    /// UTF-8 text, bad bytes replaced (what `res.text()` does).
    pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    Timeout,
    TooLarge,
    /// The address is not https or its host is not on the list.
    Blocked(String),
    TooManyRedirects,
    Io(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::Timeout => write!(f, "The server did not answer in time."),
            NetError::TooLarge => write!(f, "The answer was larger than allowed and was not read."),
            NetError::Blocked(u) => write!(f, "CloneBio does not connect to {u}."),
            NetError::TooManyRedirects => write!(f, "The server redirected too many times."),
            NetError::Io(m) => write!(f, "{m}"),
        }
    }
}
impl std::error::Error for NetError {}

pub trait Transport {
    fn send(&self, req: &Request) -> Result<Response, NetError>;

    /// Like `send` but writes the body to `out` as it arrives (for large downloads). A non-2xx answer writes nothing.
    /// The default reads it whole; the real transport streams.
    fn download(&self, req: &Request, out: &mut dyn Write) -> Result<u16, NetError> {
        let r = self.send(req)?;
        if r.ok() { out.write_all(&r.body).map_err(|e| NetError::Io(e.to_string()))?; }
        Ok(r.status)
    }
}

/// `https://host[:port]/...` -> host, or None when the address is not https or is malformed.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..end];
    if auth.contains('@') || auth.is_empty() { return None }
    let (host, port) = match auth.rsplit_once(':') { Some((h, p)) => (h, Some(p)), None => (auth, None) };
    if let Some(p) = port { if p != "443" { return None } }
    Some(host.to_ascii_lowercase())
}

pub fn check_allowed(url: &str, hosts: &[&str]) -> Result<(), NetError> {
    match https_host(url) {
        Some(h) if hosts.iter().any(|a| *a == h) => Ok(()),
        _ => Err(NetError::Blocked(url.split(['?', '#']).next().unwrap_or("").to_string())),
    }
}

/// Resolves a `Location` header against the address that returned it (absolute, `//host/...`, `/path` or relative).
pub fn resolve_location(base: &str, loc: &str) -> String {
    if loc.starts_with("https://") || loc.starts_with("http://") { return loc.to_string() }
    let after = &base[base.find("://").map(|i| i + 3).unwrap_or(0)..];
    let scheme_end = base.len() - after.len();
    let host_end = after.find('/').unwrap_or(after.len());
    let origin = &base[..scheme_end + host_end];
    if let Some(r) = loc.strip_prefix("//") { return format!("{}//{}", &base[..scheme_end - 2], r) }
    if loc.starts_with('/') { return format!("{origin}{loc}") }
    let path = &base[origin.len()..];
    let dir = path.split(['?', '#']).next().unwrap_or("");
    let dir = &dir[..dir.rfind('/').map(|i| i + 1).unwrap_or(0)];
    format!("{origin}{}{loc}", if dir.is_empty() { "/" } else { dir })
}

pub struct UreqTransport {
    agent: ureq::Agent,
    hosts: Vec<String>,
}

impl Default for UreqTransport { fn default() -> Self { Self::new() } }

impl UreqTransport {
    pub fn new() -> UreqTransport { Self::with_hosts(ALLOWED_HOSTS) }
    pub fn with_hosts(hosts: &[&str]) -> UreqTransport {
        let agent = ureq::AgentBuilder::new().redirects(0).user_agent("CloneBio").build();
        UreqTransport { agent, hosts: hosts.iter().map(|s| s.to_string()).collect() }
    }

    fn open(&self, req: &Request) -> Result<ureq::Response, NetError> {
        let hosts: Vec<&str> = self.hosts.iter().map(String::as_str).collect();
        let mut url = req.url.clone();
        let mut method = req.method;
        let mut body = req.body.clone();
        for _ in 0..=MAX_REDIRECTS {
            check_allowed(&url, &hosts)?;
            let mut r = self.agent.request(if method == Method::Post { "POST" } else { "GET" }, &url).timeout(req.timeout);
            for (k, v) in &req.headers { r = r.set(k, v); }
            let res = match (method, &body) {
                (Method::Post, Some(b)) => r.send_bytes(b),
                _ => r.call(),
            };
            let res = match res {
                Ok(r) => r,
                Err(ureq::Error::Status(_, r)) => r,
                Err(ureq::Error::Transport(t)) => {
                    let m = t.to_string();
                    return Err(if m.to_lowercase().contains("timed out") || m.to_lowercase().contains("timeout") { NetError::Timeout } else { NetError::Io(m) });
                }
            };
            if matches!(res.status(), 301 | 302 | 303 | 307 | 308) {
                if let Some(loc) = res.header("location") {
                    url = resolve_location(&url, loc);
                    if matches!(res.status(), 301..=303) { method = Method::Get; body = None; }
                    continue;
                }
            }
            return Ok(res);
        }
        Err(NetError::TooManyRedirects)
    }
}

fn read_limited(res: ureq::Response, max: usize, mut sink: impl FnMut(&[u8]) -> Result<(), NetError>) -> Result<(), NetError> {
    if let Some(n) = res.header("content-length").and_then(|v| v.parse::<usize>().ok()) { if n > max { return Err(NetError::TooLarge) } }
    let mut r = res.into_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0usize;
    loop {
        let n = r.read(&mut buf).map_err(|e| if e.kind() == std::io::ErrorKind::TimedOut { NetError::Timeout } else { NetError::Io(e.to_string()) })?;
        if n == 0 { return Ok(()) }
        total += n;
        if total > max { return Err(NetError::TooLarge) }
        sink(&buf[..n])?;
    }
}

impl Transport for UreqTransport {
    fn send(&self, req: &Request) -> Result<Response, NetError> {
        let res = self.open(req)?;
        let status = res.status();
        let mut body = Vec::new();
        read_limited(res, req.max_bytes, |b| { body.extend_from_slice(b); Ok(()) })?;
        Ok(Response { status, body })
    }
    fn download(&self, req: &Request, out: &mut dyn Write) -> Result<u16, NetError> {
        let res = self.open(req)?;
        let status = res.status();
        if !(200..300).contains(&status) { return Ok(status) }
        read_limited(res, req.max_bytes, |b| out.write_all(b).map_err(|e| NetError::Io(e.to_string())))?;
        Ok(status)
    }
}

/// A scripted transport for tests: answers come from a closure, every request is recorded.
pub struct FakeTransport {
    pub calls: std::cell::RefCell<Vec<Request>>,
    script: Box<dyn Fn(&Request, usize) -> Result<Response, NetError>>,
}

impl FakeTransport {
    pub fn new(script: impl Fn(&Request, usize) -> Result<Response, NetError> + 'static) -> FakeTransport {
        FakeTransport { calls: Default::default(), script: Box::new(script) }
    }
    pub fn text(script: impl Fn(&Request, usize) -> String + 'static) -> FakeTransport {
        FakeTransport::new(move |r, n| Ok(Response { status: 200, body: script(r, n).into_bytes() }))
    }
    pub fn call_count(&self) -> usize { self.calls.borrow().len() }
}

impl Transport for FakeTransport {
    fn send(&self, req: &Request) -> Result<Response, NetError> {
        self.calls.borrow_mut().push(req.clone());
        let n = self.calls.borrow().len();
        (self.script)(req, n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosts_and_redirects() {
        assert_eq!(https_host("https://github.com/x?y"), Some("github.com".into()));
        assert_eq!(https_host("http://github.com/x"), None);
        assert_eq!(https_host("https://github.com@evil.example/"), None);
        assert_eq!(https_host("https://github.com:8443/"), None);
        assert!(check_allowed("https://evil.example/x", ALLOWED_HOSTS).is_err());
        assert!(check_allowed("https://objects.githubusercontent.com/a", ALLOWED_HOSTS).is_ok());
        assert_eq!(resolve_location("https://github.com/a/b?q=1", "/c"), "https://github.com/c");
        assert_eq!(resolve_location("https://github.com/a/b", "c"), "https://github.com/a/c");
        assert_eq!(resolve_location("https://github.com/a/b", "//x.org/z"), "https://x.org/z");
        assert_eq!(resolve_location("https://github.com/a", "https://y.org/q"), "https://y.org/q");
    }
}
