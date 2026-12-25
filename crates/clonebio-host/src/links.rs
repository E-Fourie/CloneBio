//! Which web links the app opens without asking. Only https addresses are ever opened; the hosts below open at once, any other
//! host needs the person's confirmation. Pure. Port of `main:electron/links.js`.
//!
//! The JS leans on `new URL`; the part of the WHATWG rules that matters for an `https:` address is written out here (skipped
//! slashes, user name and password, host characters, port). Checked against Node on a list of awkward addresses.

pub const ALLOWED_HOSTS: [&str; 2] = ["github.com", "ncbi.nlm.nih.gov"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Open, Ask, Refuse }

/// The host name of a clean https address (lower case), or `None`.
pub fn parse_https(url: &str) -> Option<String> {
    if url.len() < 8 || !url[..8].eq_ignore_ascii_case("https://") { return None }
    // tab, line feed and carriage return are removed from a URL before it is read
    let cleaned: String = url.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let rest = cleaned[8..].trim_start_matches(['/', '\\']);
    let auth_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let (userinfo, hostport) = match authority.rfind('@') { Some(i) => (Some(&authority[..i]), &authority[i + 1..]), None => (None, authority) };
    if let Some(u) = userinfo {
        // `https://@host` has an empty user name and password and is allowed; anything in there is refused
        let (user, pass) = u.split_once(':').unwrap_or((u, ""));
        if !user.is_empty() || !pass.is_empty() { return None }
    }
    let (host, port) = if hostport.starts_with('[') {
        let close = hostport.find(']')?;
        (&hostport[..=close], &hostport[close + 1..])
    } else {
        match hostport.rfind(':') { Some(i) => (&hostport[..i], &hostport[i..]), None => (hostport, "") }
    };
    if !port.is_empty() {
        let digits = &port[1..];
        if !digits.chars().all(|c| c.is_ascii_digit()) || digits.parse::<u32>().map_or(!digits.is_empty(), |n| n > 65535) { return None }
    }
    if host.is_empty() { return None }
    // a percent-encoded host is decoded before it is judged (`github.com%2eevil.com` is `github.com.evil.com`)
    let decoded;
    let host = if host.contains('%') && !host.starts_with('[') {
        let b = host.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
                out.push(u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).ok()?, 16).ok()?);
                i += 3;
            } else { out.push(b[i]); i += 1 }
        }
        decoded = String::from_utf8(out).ok()?;
        decoded.as_str()
    } else { host };
    if host.is_empty() { return None }
    if !host.starts_with('[') && host.chars().any(|c| c <= ' ' || matches!(c, '#' | '%' | '/' | ':' | '<' | '>' | '?' | '@' | '\\' | '^' | '|' | '[' | ']' | '\u{7f}')) { return None }
    Some(host.to_lowercase())
}

/// True for a listed host or a sub-domain of one (www.ncbi.nlm.nih.gov, blast.ncbi.nlm.nih.gov).
pub fn host_allowed(host: &str) -> bool {
    let h = host.to_lowercase();
    ALLOWED_HOSTS.iter().any(|a| h == *a || h.ends_with(&format!(".{a}")))
}

/// `open` (listed host), `ask` (other https host) or `refuse` (not https, or not a clean address).
pub fn classify(url: &str) -> Kind {
    match parse_https(url) { None => Kind::Refuse, Some(h) => if host_allowed(&h) { Kind::Open } else { Kind::Ask } }
}

/// The whole of the JS `openLink` flow, around the dialog: nothing for a refused address, a confirmation for an unlisted host.
pub fn open_link(url: &str, d: &dyn crate::dialogs::Dialogs) {
    use crate::dialogs::{BoxKind, MessageBox};
    match classify(url) {
        Kind::Refuse => {}
        Kind::Ask => {
            let host = parse_https(url).unwrap_or_default();
            let b = MessageBox { kind: BoxKind::Question, message: "Open a link in your web browser?".into(), detail: format!("{host}\n\n{url}"), buttons: vec!["Cancel".into(), "Open in browser".into()], default_id: 0, cancel_id: 0 };
            if d.message_box(&b) == 1 { d.open_external(url) }
        }
        Kind::Open => d.open_external(url),
    }
}
