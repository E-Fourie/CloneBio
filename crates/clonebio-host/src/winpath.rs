//! `node:path`'s `win32` flavour, as pure string functions, so a Windows path can be reasoned about (and tested) on any machine.
//! Only what the host needs: root, is-absolute, resolve and relative. Comparisons ignore case, as Node's do on Windows.

/// The root of a Windows path (`C:\`, `\\server\share\`, `\`) and the byte where the rest begins; `("", 0)` for a relative path.
pub fn root(p: &str) -> (String, usize) {
    let b = p.as_bytes();
    let sep = |c: u8| c == b'\\' || c == b'/';
    if b.len() >= 2 && sep(b[0]) && sep(b[1]) {
        // \\server\share
        let mut i = 2;
        let s0 = i;
        while i < b.len() && !sep(b[i]) { i += 1 }
        if i > s0 && i < b.len() {
            let h0 = i + 1;
            let mut j = h0;
            while j < b.len() && !sep(b[j]) { j += 1 }
            if j > h0 { return (format!("\\\\{}\\{}\\", &p[s0..i], &p[h0..j]), if j < b.len() { j + 1 } else { j }) }
        }
        return ("\\".into(), 1);
    }
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        if b.len() >= 3 && sep(b[2]) { return (format!("{}:\\", &p[..1]), 3) }
        return (format!("{}:", &p[..1]), 2);
    }
    if !b.is_empty() && sep(b[0]) { return ("\\".into(), 1) }
    (String::new(), 0)
}

pub fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    let sep = |c: u8| c == b'\\' || c == b'/';
    !b.is_empty() && (sep(b[0]) || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && sep(b[2])))
}

fn parts(rest: &str) -> Vec<String> { rest.split(['\\', '/']).filter(|s| !s.is_empty()).map(str::to_string).collect() }

fn fold_dots(mut comps: Vec<String>, rooted: bool) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in comps.drain(..) {
        if c == "." { continue }
        if c == ".." {
            if out.last().is_some_and(|l| l != "..") { out.pop(); } else if !rooted { out.push(c) }
            continue;
        }
        out.push(c);
    }
    out
}

/// `path.win32.resolve(base, ...segs)`; a relative result is made against a root of `\` only if `base` has none.
pub fn resolve(base: &str, segs: &[&str]) -> String {
    let mut cur = base.to_string();
    for s in segs {
        if is_absolute(s) || (root(s).0.len() >= 2 && root(s).0.ends_with(':')) { cur = s.to_string() } else if !s.is_empty() { cur = format!("{}\\{}", cur.trim_end_matches(['\\', '/']), s) }
    }
    let (r, at) = root(&cur);
    let rooted = !r.is_empty();
    let comps = fold_dots(parts(&cur[at..]), rooted);
    let body = comps.join("\\");
    if r.ends_with('\\') || r.is_empty() { format!("{r}{body}") } else if body.is_empty() { format!("{r}\\") } else { format!("{r}\\{body}") }
}

/// `path.win32.relative(from, to)`: the target as it is when the two are on different drives.
pub fn relative(from: &str, to: &str) -> String {
    let (f, t) = (resolve(from, &[]), resolve(to, &[]));
    let ((fr, fa), (tr, ta)) = (root(&f), root(&t));
    if fr.to_lowercase() != tr.to_lowercase() { return t }
    let (fc, tc) = (parts(&f[fa..]), parts(&t[ta..]));
    let mut i = 0;
    while i < fc.len() && i < tc.len() && fc[i].to_lowercase() == tc[i].to_lowercase() { i += 1 }
    let mut out: Vec<String> = vec![];
    for _ in i..fc.len() { out.push("..".into()) }
    out.extend(tc[i..].iter().cloned());
    out.join("\\")
}
