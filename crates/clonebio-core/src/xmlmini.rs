//! A small XML reader: elements, attributes and text, with the five standard entities and numeric character references. Comments,
//! processing instructions, `<!DOCTYPE>` and CDATA are handled (CDATA is text). Nothing is fetched and no entity is declared, so a
//! file cannot pull in anything. Depth is limited to 200 and the text to 64 MiB.

#[derive(Debug, Clone, Default)]
pub struct Node { pub name: String, pub attrs: Vec<(String, String)>, pub children: Vec<Node>, pub text: String }

impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> { self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()) }
    /// First direct child with this (local) name.
    pub fn child(&self, n: &str) -> Option<&Node> { self.children.iter().find(|c| local(&c.name) == n) }
    pub fn kids<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Node> { self.children.iter().filter(move |c| local(&c.name) == n) }
    /// Trimmed text of the first direct child with this name.
    pub fn child_text(&self, n: &str) -> Option<String> { self.child(n).map(|c| c.text.trim().to_string()) }
    /// The first descendant (depth first) with this name.
    pub fn find(&self, n: &str) -> Option<&Node> {
        for c in &self.children { if local(&c.name) == n { return Some(c) } if let Some(x) = c.find(n) { return Some(x) } }
        None
    }
    /// Every descendant with this name, outermost first, not looking inside a match.
    pub fn find_all<'a>(&'a self, n: &str, out: &mut Vec<&'a Node>) {
        for c in &self.children { if local(&c.name) == n { out.push(c) } else { c.find_all(n, out) } }
    }
}
fn local(n: &str) -> &str { n.rsplit(':').next().unwrap_or(n) }

fn decode(s: &str) -> String {
    if !s.contains('&') { return s.to_string() }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match rest.find(';').filter(|&e| e <= 10) {
            Some(e) => {
                let ent = &rest[1..e];
                let ch = match ent {
                    "lt" => Some('<'), "gt" => Some('>'), "amp" => Some('&'), "quot" => Some('"'), "apos" => Some('\''),
                    x if x.starts_with("#x") || x.starts_with("#X") => u32::from_str_radix(&x[2..], 16).ok().and_then(char::from_u32),
                    x if x.starts_with('#') => x[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                match ch { Some(c) => { out.push(c); rest = &rest[e + 1..] } None => { out.push('&'); rest = &rest[1..] } }
            }
            None => { out.push('&'); rest = &rest[1..] }
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(text: &str) -> Result<Node, String> {
    const BAD: &str = "This is not well-formed XML.";
    if text.len() > 64 << 20 { return Err("The XML is larger than 64 MiB.".into()) }
    let b = text.as_bytes();
    let mut i = 0;
    let mut stack: Vec<Node> = vec![];
    let mut root: Option<Node> = None;
    while i < b.len() {
        if b[i] != b'<' {
            let e = text[i..].find('<').map_or(b.len(), |x| i + x);
            if let Some(top) = stack.last_mut() { top.text.push_str(&decode(&text[i..e])) }
            i = e;
            continue;
        }
        let rest = &text[i..];
        if rest.starts_with("<!--") { i += rest.find("-->").ok_or(BAD)? + 3; continue }
        if rest.starts_with("<![CDATA[") {
            let e = rest.find("]]>").ok_or(BAD)?;
            if let Some(top) = stack.last_mut() { top.text.push_str(&rest[9..e]) }
            i += e + 3;
            continue;
        }
        if rest.starts_with("<?") { i += rest.find("?>").ok_or(BAD)? + 2; continue }
        if rest.starts_with("<!") {
            // a DOCTYPE, maybe with an internal subset in [ ]
            let mut depth = 0;
            let mut j = i + 2;
            while j < b.len() { match b[j] { b'[' => depth += 1, b']' => depth -= 1, b'>' if depth <= 0 => break, _ => {} } j += 1 }
            i = j + 1;
            continue;
        }
        if rest.starts_with("</") {
            let e = rest.find('>').ok_or(BAD)?;
            let node = stack.pop().ok_or(BAD)?;
            if node.name != rest[2..e].trim() { return Err(BAD.into()) }
            match stack.last_mut() { Some(p) => p.children.push(node), None => root = Some(node) }
            i += e + 1;
            continue;
        }
        // a start tag: find its end, skipping quoted attribute values
        let mut j = i + 1;
        let mut q = 0u8;
        while j < b.len() { let c = b[j]; if q != 0 { if c == q { q = 0 } } else if c == b'"' || c == b'\'' { q = c } else if c == b'>' { break } j += 1 }
        if j >= b.len() { return Err(BAD.into()) }
        let mut inner = &text[i + 1..j];
        let empty = inner.ends_with('/');
        if empty { inner = &inner[..inner.len() - 1] }
        let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
        let mut node = Node { name: inner[..name_end].to_string(), ..Node::default() };
        let mut a = inner[name_end..].trim_start();
        while !a.is_empty() {
            let eq = a.find('=').ok_or(BAD)?;
            let key = a[..eq].trim().to_string();
            let v = a[eq + 1..].trim_start();
            let qc = v.chars().next().filter(|c| *c == '"' || *c == '\'').ok_or(BAD)?;
            let end = v[1..].find(qc).ok_or(BAD)?;
            node.attrs.push((key, decode(&v[1..1 + end])));
            a = v[end + 2..].trim_start();
        }
        i = j + 1;
        if empty {
            match stack.last_mut() { Some(p) => p.children.push(node), None => root = Some(node) }
        } else {
            if stack.len() >= 200 { return Err("The XML is nested too deeply.".into()) }
            stack.push(node);
        }
    }
    if !stack.is_empty() { return Err(BAD.into()) }
    root.ok_or_else(|| BAD.to_string())
}
