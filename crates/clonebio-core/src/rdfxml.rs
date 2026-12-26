//! A reader for RDF/XML (W3C Recommendation, https://www.w3.org/TR/rdf-syntax-grammar/) that gives triples. It reads what SBOL and
//! similar files use: `rdf:RDF` with node elements (`rdf:Description` or typed), `rdf:about`, `rdf:ID`, `rdf:nodeID`, property
//! elements with `rdf:resource`, `rdf:nodeID`, `rdf:datatype`, `rdf:parseType="Resource"`, nested node elements, text values,
//! property attributes on node elements, `xml:base`, XML entities (also ones the file declares as plain text). It refuses, by name,
//! what it does not read (`rdf:parseType` Literal and Collection, `rdf:li`, property attributes on an empty property element).
//! Limits: 64 MiB of text, depth 100, 2 million triples.

use std::collections::HashMap;

pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Term {
    Iri(String),
    Blank(String),
    Literal { value: String, datatype: Option<String>, lang: Option<String> },
}
impl Term {
    pub fn iri(&self) -> Option<&str> { if let Term::Iri(s) = self { Some(s) } else { None } }
    pub fn text(&self) -> Option<&str> { if let Term::Literal { value, .. } = self { Some(value) } else { None } }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Triple { pub s: Term, pub p: String, pub o: Term }

const MAX_TEXT: usize = 64 << 20;
const MAX_DEPTH: usize = 100;
const MAX_TRIPLES: usize = 2_000_000;

// ───────── XML ─────────

#[derive(Debug)]
enum Ev { Start { name: String, attrs: Vec<(String, String)>, empty: bool }, End, Text(String) }

fn entity(name: &str, custom: &HashMap<String, String>) -> Result<String, String> {
    Ok(match name {
        "lt" => "<".into(), "gt" => ">".into(), "amp" => "&".into(), "quot" => "\"".into(), "apos" => "'".into(),
        n if n.starts_with("#x") => char::from_u32(u32::from_str_radix(&n[2..], 16).map_err(|_| "A bad character reference.")?).ok_or("A bad character reference.")?.to_string(),
        n if n.starts_with('#') => char::from_u32(n[1..].parse().map_err(|_| "A bad character reference.")?).ok_or("A bad character reference.")?.to_string(),
        n => custom.get(n).cloned().ok_or_else(|| format!("The entity &{n}; is not declared."))?,
    })
}
fn unescape(s: &str, custom: &HashMap<String, String>) -> Result<String, String> {
    if !s.contains('&') { return Ok(s.to_string()) }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find(';').ok_or("An & in the XML is not closed with ;")?;
        out.push_str(&entity(&rest[i + 1..i + j], custom)?);
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn tokenize(t: &str) -> Result<Vec<Ev>, String> {
    let b = t.as_bytes();
    let (mut i, mut evs) = (0usize, vec![]);
    let mut custom: HashMap<String, String> = HashMap::new();
    while i < b.len() {
        if b[i] != b'<' {
            let j = t[i..].find('<').map_or(b.len(), |x| x + i);
            let raw = &t[i..j];
            if !raw.trim().is_empty() || !evs.is_empty() { evs.push(Ev::Text(unescape(raw, &custom)?)) }
            i = j;
            continue;
        }
        let rest = &t[i..];
        if rest.starts_with("<!--") { i += rest.find("-->").ok_or("A comment is not closed.")? + 3 }
        else if rest.starts_with("<![CDATA[") { let e = rest.find("]]>").ok_or("A CDATA section is not closed.")?; evs.push(Ev::Text(rest[9..e].to_string())); i += e + 3 }
        else if rest.starts_with("<?") { i += rest.find("?>").ok_or("A processing instruction is not closed.")? + 2 }
        else if rest.starts_with("<!DOCTYPE") {
            // find the end, skipping an internal subset in [ ]
            let (mut depth, mut k, mut q) = (0i32, 0usize, None::<u8>);
            for (n, &c) in rest.as_bytes().iter().enumerate() {
                match (q, c) { (Some(m), c) if c == m => q = None, (Some(_), _) => {}, (None, b'"') | (None, b'\'') => q = Some(c), (None, b'[') => depth += 1, (None, b']') => depth -= 1, (None, b'>') if depth <= 0 => { k = n; break } _ => {} }
            }
            if k == 0 { return Err("The DOCTYPE is not closed.".into()) }
            let dt = &rest[..k];
            let mut r = dt;
            while let Some(p) = r.find("<!ENTITY") {
                r = &r[p + 8..];
                let r2 = r.trim_start();
                let name_end = r2.find(char::is_whitespace).ok_or("A bad ENTITY declaration.")?;
                let (name, r3) = (&r2[..name_end], r2[name_end..].trim_start());
                if let Some(q) = r3.chars().next().filter(|c| *c == '"' || *c == '\'') {
                    let e = r3[1..].find(q).ok_or("A bad ENTITY declaration.")?;
                    let v = &r3[1..1 + e];
                    // an entity may use only the five built-in entities and character references, which keeps it from growing
                    let plain = unescape(v, &HashMap::new()).unwrap_or_else(|_| v.to_string());
                    if plain.len() > 4096 { return Err("An ENTITY value is too long.".into()) }
                    custom.insert(name.to_string(), plain);
                }
            }
            i += k + 1;
        } else if rest.starts_with("</") { let e = rest.find('>').ok_or("A closing tag is not closed.")?; evs.push(Ev::End); i += e + 1 }
        else {
            let (mut k, mut q) = (1usize, None::<u8>);
            let rb = rest.as_bytes();
            while k < rb.len() { match (q, rb[k]) { (Some(m), c) if c == m => q = None, (Some(_), _) => {}, (None, c @ (b'"' | b'\'')) => q = Some(c), (None, b'>') => break, _ => {} } k += 1 }
            if k >= rb.len() { return Err("A tag is not closed.".into()) }
            let mut inner = &rest[1..k];
            let empty = inner.ends_with('/');
            if empty { inner = &inner[..inner.len() - 1] }
            let ne = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
            let name = inner[..ne].to_string();
            let mut attrs = vec![];
            let mut a = inner[ne..].trim_start();
            while !a.is_empty() {
                let eq = a.find('=').ok_or("An attribute has no value.")?;
                let key = a[..eq].trim().to_string();
                let v = a[eq + 1..].trim_start();
                let qc = v.chars().next().filter(|c| *c == '"' || *c == '\'').ok_or("An attribute value is not quoted.")?;
                let end = v[1..].find(qc).ok_or("An attribute value is not closed.")?;
                attrs.push((key, unescape(&v[1..1 + end], &custom)?));
                a = v[end + 2..].trim_start();
            }
            evs.push(Ev::Start { name, attrs, empty });
            if empty { evs.push(Ev::End) }
            i += k + 1;
        }
    }
    Ok(evs)
}

// ───────── RDF ─────────

struct P { evs: Vec<Ev>, at: usize, out: Vec<Triple>, blank: usize }

type Ns = Vec<HashMap<String, String>>;

fn resolve(ns: &Ns, qname: &str, attr: bool) -> Result<(String, String), String> {
    let (prefix, local) = qname.split_once(':').map_or(("", qname), |(p, l)| (p, l));
    if prefix == "xml" { return Ok(("http://www.w3.org/XML/1998/namespace".into(), local.to_string())) }
    if prefix.is_empty() && attr { return Ok((String::new(), local.to_string())) }
    for m in ns.iter().rev() { if let Some(u) = m.get(prefix) { return Ok((u.clone(), local.to_string())) } }
    Err(format!("The prefix \"{prefix}\" in <{qname}> has no namespace."))
}

fn join_base(base: &str, r: &str) -> String {
    if r.contains(':') && r.split(':').next().is_some_and(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !s.is_empty()) { return r.to_string() }
    if base.is_empty() { return r.to_string() }
    let nofrag = base.split('#').next().unwrap_or(base);
    if r.is_empty() { return nofrag.to_string() }
    if r.starts_with('#') { return format!("{nofrag}{r}") }
    if let Some(p) = r.strip_prefix("//") { return format!("{}//{p}", nofrag.split("//").next().unwrap_or("")) }
    if r.starts_with('/') {
        let after = nofrag.find("//").map_or(0, |x| x + 2);
        let host_end = nofrag[after..].find('/').map_or(nofrag.len(), |x| x + after);
        return format!("{}{r}", &nofrag[..host_end]);
    }
    let dir = nofrag.rfind('/').map_or(String::new(), |x| nofrag[..=x].to_string());
    format!("{dir}{r}")
}

struct Ctx<'a> { ns: &'a mut Ns, bases: &'a mut Vec<String> }

impl P {
    fn fresh(&mut self) -> Term { self.blank += 1; Term::Blank(format!("b{}", self.blank)) }
    fn emit(&mut self, s: Term, p: String, o: Term) -> Result<(), String> { if self.out.len() >= MAX_TRIPLES { return Err("This file holds more statements than CloneBio will read.".into()) } self.out.push(Triple { s, p, o }); Ok(()) }
    fn next(&mut self) -> Option<&Ev> { let e = self.evs.get(self.at); self.at += 1; e }

    /// Reads the start tag at `self.at - 1` into (qname, attrs, empty), pushing its namespace scope.
    fn open(&mut self, c: &mut Ctx, name: String, attrs: Vec<(String, String)>) -> Result<(String, String, Vec<(String, String, String)>), String> {
        let mut scope = HashMap::new();
        let mut base = c.bases.last().cloned().unwrap_or_default();
        for (k, v) in &attrs {
            if k == "xmlns" { scope.insert(String::new(), v.clone()) }
            else if let Some(p) = k.strip_prefix("xmlns:") { scope.insert(p.to_string(), v.clone()) }
            else if k == "xml:base" { base = join_base(&base, v); None }
            else { None };
        }
        c.ns.push(scope);
        c.bases.push(base);
        let (u, l) = resolve(c.ns, &name, false)?;
        let mut out = vec![];
        for (k, v) in attrs { if k == "xmlns" || k.starts_with("xmlns:") || k == "xml:base" || k.starts_with("xml:") { continue } let (au, al) = resolve(c.ns, &k, true)?; out.push((au, al, v)) }
        Ok((u, l, out))
    }
    fn close(&mut self, c: &mut Ctx) { c.ns.pop(); c.bases.pop(); }

    fn skip_text(&mut self) -> Result<(), String> { while let Some(Ev::Text(t)) = self.evs.get(self.at) { if !t.trim().is_empty() { return Err("Text was found where an RDF element should be.".into()) } self.at += 1 } Ok(()) }

    fn node(&mut self, c: &mut Ctx, depth: usize) -> Result<Term, String> {
        if depth > MAX_DEPTH { return Err("The XML is nested too deeply.".into()) }
        let Some(Ev::Start { name, attrs, empty }) = self.next().map(|e| match e { Ev::Start { name, attrs, empty } => Ev::Start { name: name.clone(), attrs: attrs.clone(), empty: *empty }, _ => Ev::End }) else { return Err("An RDF node element was expected.".into()) };
        let _ = empty;
        let (u, l, at) = self.open(c, name, attrs)?;
        let base = c.bases.last().cloned().unwrap_or_default();
        let mut subject: Option<Term> = None;
        let mut props: Vec<(String, String)> = vec![];
        for (au, al, v) in at {
            if au == RDF {
                match al.as_str() {
                    "about" => subject = Some(Term::Iri(join_base(&base, &v))),
                    "ID" => subject = Some(Term::Iri(format!("{}#{v}", base.split('#').next().unwrap_or("")))),
                    "nodeID" => subject = Some(Term::Blank(format!("n{v}"))),
                    "type" => props.push((format!("{RDF}type"), format!("\u{1}{}", join_base(&base, &v)))),
                    o => return Err(format!("The attribute rdf:{o} is not read.")),
                }
            } else if !au.is_empty() { props.push((format!("{au}{al}"), v)) }
        }
        let s = match subject { Some(s) => s, None => self.fresh() };
        if !(u == RDF && l == "Description") { self.emit(s.clone(), format!("{RDF}type"), Term::Iri(format!("{u}{l}")))? }
        for (p, v) in props {
            let o = if let Some(i) = v.strip_prefix('\u{1}') { Term::Iri(i.to_string()) } else { Term::Literal { value: v, datatype: None, lang: None } };
            self.emit(s.clone(), p, o)?;
        }
        loop {
            self.skip_text()?;
            match self.evs.get(self.at) {
                Some(Ev::End) => { self.at += 1; break }
                Some(Ev::Start { .. }) => self.property(c, &s, depth + 1)?,
                _ => return Err("The XML ends inside an element.".into()),
            }
        }
        self.close(c);
        Ok(s)
    }

    fn property(&mut self, c: &mut Ctx, s: &Term, depth: usize) -> Result<(), String> {
        let Some(Ev::Start { name, attrs, .. }) = self.next().map(|e| match e { Ev::Start { name, attrs, empty } => Ev::Start { name: name.clone(), attrs: attrs.clone(), empty: *empty }, _ => Ev::End }) else { return Err("A property element was expected.".into()) };
        let (u, l, at) = self.open(c, name, attrs)?;
        let base = c.bases.last().cloned().unwrap_or_default();
        if u == RDF && l == "li" { return Err("rdf:li is not read.".into()) }
        let p = format!("{u}{l}");
        let (mut resource, mut node_id, mut datatype, mut parse_type) = (None, None, None, None);
        let mut others = 0;
        for (au, al, v) in at {
            if au == RDF { match al.as_str() { "resource" => resource = Some(join_base(&base, &v)), "nodeID" => node_id = Some(v), "datatype" => datatype = Some(v), "parseType" => parse_type = Some(v), "ID" => {}, o => return Err(format!("The attribute rdf:{o} is not read.")) } }
            else { others += 1 }
        }
        if others > 0 { return Err("Property attributes on a property element are not read.".into()) }
        if let Some(pt) = parse_type {
            if pt != "Resource" { return Err(format!("rdf:parseType=\"{pt}\" is not read.")) }
            let b = self.fresh();
            self.emit(s.clone(), p, b.clone())?;
            loop {
                self.skip_text()?;
                match self.evs.get(self.at) { Some(Ev::End) => { self.at += 1; break } Some(Ev::Start { .. }) => self.property(c, &b, depth + 1)?, _ => return Err("The XML ends inside an element.".into()) }
            }
            self.close(c);
            return Ok(());
        }
        // what is inside: nothing / text / one node element
        let mut text = String::new();
        let mut obj: Option<Term> = None;
        loop {
            match self.evs.get(self.at) {
                Some(Ev::Text(t)) => { text.push_str(t); self.at += 1 }
                Some(Ev::End) => { self.at += 1; break }
                Some(Ev::Start { .. }) => {
                    if !text.trim().is_empty() || obj.is_some() { return Err("A property holds both text and an element, or two elements.".into()) }
                    text.clear();
                    obj = Some(self.node(c, depth + 1)?);
                }
                None => return Err("The XML ends inside an element.".into()),
            }
        }
        self.close(c);
        let o = if let Some(o) = obj { o }
            else if let Some(r) = resource { Term::Iri(r) }
            else if let Some(n) = node_id { Term::Blank(format!("n{n}")) }
            else { Term::Literal { value: text, datatype, lang: None } };
        self.emit(s.clone(), p, o)
    }
}

/// The triples of an RDF/XML document.
pub fn parse(text: &str) -> Result<Vec<Triple>, String> {
    if text.len() > MAX_TEXT { return Err("This file is larger than CloneBio will read as RDF.".into()) }
    let evs = tokenize(text)?;
    let mut p = P { evs, at: 0, out: vec![], blank: 0 };
    let (mut ns, mut bases): (Ns, Vec<String>) = (vec![], vec![]);
    let mut c = Ctx { ns: &mut ns, bases: &mut bases };
    p.skip_text()?;
    let root_is_rdf = match p.evs.get(p.at) { Some(Ev::Start { name, attrs, .. }) => { let pre = name.split_once(':').map_or("", |x| x.0); let decl = if pre.is_empty() { "xmlns".to_string() } else { format!("xmlns:{pre}") }; attrs.iter().any(|(k, v)| *k == decl && v == RDF) && name.ends_with("RDF") } _ => return Err("This is not RDF/XML: there is no root element.".into()) };
    if root_is_rdf {
        let Some(Ev::Start { name, attrs, .. }) = p.next().map(|e| match e { Ev::Start { name, attrs, empty } => Ev::Start { name: name.clone(), attrs: attrs.clone(), empty: *empty }, _ => Ev::End }) else { unreachable!() };
        p.open(&mut c, name, attrs)?;
        loop {
            p.skip_text()?;
            match p.evs.get(p.at) { Some(Ev::End) => { p.at += 1; break } Some(Ev::Start { .. }) => { p.node(&mut c, 1)?; } _ => return Err("The XML ends inside the rdf:RDF element.".into()) }
        }
    } else { p.node(&mut c, 0)?; }
    Ok(p.out)
}
