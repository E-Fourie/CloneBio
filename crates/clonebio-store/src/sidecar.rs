//! The hidden .clonebio folder beside a person's sequence files: what the records look like, how they are written as text, how
//! untrusted text is read back, and how a report of what is inside is put together. Port of `main:app/js/store/sidecar.js`. Nothing
//! here touches a disk. Records are plain JSON objects (a record from a newer version keeps what this one does not know).

use crate::js::{is_finite, is_integer, is_integer_opt, to_s, trim, truthy, truthy_opt, utf16_len};
use clonebio_core::{ids, pathrules};
use serde_json::{json, Map, Value};

pub const SCHEMA: i64 = 1;
pub const KINDS: [&str; 6] = ["attachment", "note", "run", "anchor", "version", "history"];
pub const TOOLS: [&str; 6] = ["gel", "alignment", "cloning", "pcr", "digest", "assembly"];
pub const LIMIT_RECORD: usize = 1024 * 1024;
pub const LIMIT_NOTE: usize = 1024 * 1024;
pub const LIMIT_ATTACHMENT: f64 = 256.0 * 1024.0 * 1024.0;
pub const LIMIT_LABEL: usize = 200;
pub const LIMIT_HISTORY_OPS: usize = 2000;

fn hex64(s: &str) -> bool { s.len() == 64 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) }
fn forbidden(k: &str) -> bool { matches!(k, "__proto__" | "constructor" | "prototype") }

// ── text out ──

/// Sorted keys, two-space indent, LF, one final newline: the same record is always the same bytes.
pub fn canonical(value: &Value) -> String { out(value, "") + "\n" }

fn out(v: &Value, indent: &str) -> String {
    let pad = format!("{indent}  ");
    match v {
        Value::Array(a) => if a.is_empty() { "[]".into() } else { format!("[\n{}\n{indent}]", a.iter().map(|x| format!("{pad}{}", out(x, &pad))).collect::<Vec<_>>().join(",\n")) },
        Value::Object(m) => {
            if m.is_empty() { return "{}".into() }
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));      // JS sorts by UTF-16 units
            format!("{{\n{}\n{indent}}}", keys.iter().map(|k| format!("{pad}{}: {}", serde_json::to_string(k).unwrap(), out(&m[k.as_str()], &pad))).collect::<Vec<_>>().join(",\n"))
        }
        other => other.to_string(),
    }
}

// ── text in: a small JSON reader that does not accept what a hostile file could use ──

struct P { s: Vec<u16>, i: usize }

fn fail<T>(m: &str) -> Result<T, String> { Err(format!("Not a valid record: {m}")) }

impl P {
    fn at(&self, i: usize) -> Option<u16> { self.s.get(i).copied() }
    fn ws(&mut self) { while let Some(c) = self.at(self.i) { if matches!(c, 0x20 | 0x09 | 0x0a | 0x0d) { self.i += 1 } else { break } } }
    fn str(&mut self) -> Result<String, String> {
        if self.at(self.i) != Some(b'"' as u16) { return fail("a name or text was expected") }
        let mut j = self.i + 1;
        let mut out: Vec<u16> = vec![];
        loop {
            let Some(c) = self.at(j) else { return fail("text is not closed") };
            if c == b'"' as u16 { self.i = j + 1; return Ok(String::from_utf16_lossy(&out)) }
            if c < 0x20 { return fail("a control character in text") }
            if c == b'\\' as u16 {
                let e = self.at(j + 1);
                if e == Some(b'u' as u16) {
                    let h: Vec<u16> = self.s.iter().skip(j + 2).take(4).copied().collect();
                    if h.len() != 4 || !h.iter().all(|c| char::from_u32(*c as u32).is_some_and(|c| c.is_ascii_hexdigit())) { return fail("a bad escape") }
                    let n = u16::from_str_radix(&String::from_utf16_lossy(&h), 16).unwrap();
                    out.push(n);
                    j += 6;
                    continue;
                }
                let m = match e.and_then(|e| char::from_u32(e as u32)) {
                    Some('"') => b'"', Some('\\') => b'\\', Some('/') => b'/', Some('b') => 8, Some('f') => 12, Some('n') => b'\n', Some('r') => b'\r', Some('t') => b'\t',
                    _ => return fail("a bad escape"),
                };
                out.push(m as u16);
                j += 2;
                continue;
            }
            out.push(c);
            j += 1;
        }
    }
    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > 32 { return fail("nested too deeply") }
        self.ws();
        match self.at(self.i) {
            Some(c) if c == b'{' as u16 => {
                self.i += 1;
                let mut o = Map::new();
                self.ws();
                if self.at(self.i) == Some(b'}' as u16) { self.i += 1; return Ok(Value::Object(o)) }
                loop {
                    self.ws();
                    let k = self.str()?;
                    if forbidden(&k) { return fail(&format!("the name {k} is not allowed")) }
                    if o.contains_key(&k) { return fail(&format!("the name {k} appears twice")) }
                    self.ws();
                    if self.at(self.i) != Some(b':' as u16) { return fail("a colon was expected") }
                    self.i += 1;
                    let v = self.value(depth + 1)?;
                    o.insert(k, v);
                    self.ws();
                    match self.at(self.i) {
                        Some(c) if c == b',' as u16 => { self.i += 1; continue }
                        Some(c) if c == b'}' as u16 => { self.i += 1; return Ok(Value::Object(o)) }
                        _ => return fail("a comma or } was expected"),
                    }
                }
            }
            Some(c) if c == b'[' as u16 => {
                self.i += 1;
                let mut a = vec![];
                self.ws();
                if self.at(self.i) == Some(b']' as u16) { self.i += 1; return Ok(Value::Array(a)) }
                loop {
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.at(self.i) {
                        Some(c) if c == b',' as u16 => { self.i += 1; continue }
                        Some(c) if c == b']' as u16 => { self.i += 1; return Ok(Value::Array(a)) }
                        _ => return fail("a comma or ] was expected"),
                    }
                }
            }
            Some(c) if c == b'"' as u16 => Ok(Value::String(self.str()?)),
            _ => {
                // /^(?:true|false|null|-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?)/ on the next 40 units
                let w: Vec<u8> = self.s.iter().skip(self.i).take(40).map(|c| if *c < 128 { *c as u8 } else { 0xff }).collect();
                let Some(n) = literal_len(&w) else { return fail("unexpected text") };
                let text = std::str::from_utf8(&w[..n]).unwrap();
                self.i += n;
                Ok(match text { "true" => Value::Bool(true), "false" => Value::Bool(false), "null" => Value::Null, t => number(t) })
            }
        }
    }
}

fn number(t: &str) -> Value {
    if !t.contains(['.', 'e', 'E']) {
        if let Ok(i) = t.parse::<i64>() { return Value::from(i) }
        if let Ok(u) = t.parse::<u64>() { return Value::from(u) }
    }
    let f: f64 = t.parse().unwrap_or(0.0);
    if f == 0.0 { return Value::from(0) }
    serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
}

fn literal_len(w: &[u8]) -> Option<usize> {
    for lit in ["true", "false", "null"] { if w.starts_with(lit.as_bytes()) { return Some(lit.len()) } }
    let mut i = 0;
    if w.first() == Some(&b'-') { i = 1 }
    match w.get(i) {
        Some(b'0') => i += 1,
        Some(c) if (b'1'..=b'9').contains(c) => { while w.get(i).is_some_and(u8::is_ascii_digit) { i += 1 } }
        _ => return None,
    }
    if w.get(i) == Some(&b'.') && w.get(i + 1).is_some_and(u8::is_ascii_digit) { i += 1; while w.get(i).is_some_and(u8::is_ascii_digit) { i += 1 } }
    if matches!(w.get(i), Some(b'e') | Some(b'E')) {
        let mut k = i + 1;
        if matches!(w.get(k), Some(b'+') | Some(b'-')) { k += 1 }
        if w.get(k).is_some_and(u8::is_ascii_digit) { while w.get(k).is_some_and(u8::is_ascii_digit) { k += 1 } i = k }
    }
    Some(i)
}

/// JSON that refuses duplicate keys and the names `__proto__`, `constructor` and `prototype`.
pub fn parse_strict(text: &str) -> Result<Value, String> {
    let mut p = P { s: text.encode_utf16().collect(), i: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.i < p.s.len() { return fail("text after the end") }
    Ok(v)
}

// ── what a record must look like ──

fn is_iso(v: Option<&Value>) -> bool {
    // /^\d{4}-\d{2}-\d{2}T[\d:.]+Z$/
    let Some(s) = v.and_then(Value::as_str) else { return false };
    let b = s.as_bytes();
    if b.len() < 17 || !s.is_ascii() { return false }
    let d = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    d(0..4) && b[4] == b'-' && d(5..7) && b[7] == b'-' && d(8..10) && b[10] == b'T' && b[b.len() - 1] == b'Z' && b.len() > 12 && b[11..b.len() - 1].iter().all(|c| c.is_ascii_digit() || *c == b':' || *c == b'.')
}
fn is_id(v: Option<&Value>) -> bool { v.and_then(Value::as_str).is_some_and(|s| ids::normalise(s).is_some()) }
fn is_label(v: Option<&Value>) -> bool { v.and_then(Value::as_str).is_some_and(|s| utf16_len(s) <= LIMIT_LABEL && !s.chars().any(|c| (c as u32) <= 0x1f)) }
fn is_hex(v: Option<&Value>) -> bool { v.and_then(Value::as_str).is_some_and(hex64) }
fn is_str(v: Option<&Value>) -> bool { v.is_some_and(Value::is_string) }

fn owner_problems(o: Option<&Value>) -> Vec<String> {
    let Some(o) = o.filter(|o| o.is_object()) else { return vec!["the owner is missing".into()] };
    let has_id = o.get("id").is_some();
    let has_path = o.get("path").is_some() || o.get("sha256").is_some();
    if has_id && has_path { return vec!["the owner is named two ways".into()] }
    if has_id { return if is_id(o.get("id")) { vec![] } else { vec!["the owner's identifier is not one".into()] } }
    if has_path {
        let ok = o.get("path").and_then(Value::as_str).is_some_and(|p| pathrules::check_rel(p) && !p.is_empty()) && is_hex(o.get("sha256"));
        return if ok { vec![] } else { vec!["the owner's file is not named properly".into()] };
    }
    vec!["the owner is missing".into()]
}

fn step_key(k: &str) -> bool {
    // /^[A-Za-z][A-Za-z0-9_]{0,40}$/
    let b = k.as_bytes();
    !b.is_empty() && b.len() <= 41 && b[0].is_ascii_alphabetic() && b[1..].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

fn history_step_ok(s: &Value) -> bool {
    let Some(_) = s.as_object() else { return false };
    let Some(patch) = s.get("patch").filter(|p| p.is_object()) else { return false };
    let Some(set) = patch.get("set").filter(|p| p.is_object()) else { return false };
    let int_gt0 = s.get("id").is_some_and(|v| is_integer(v) && v.as_f64().is_some_and(|f| f > 0.0));
    let label_ok = s.get("label").and_then(Value::as_str).is_some_and(|l| utf16_len(l) <= 400);
    let kind_ok = s.get("kind").and_then(Value::as_str).is_some_and(|l| utf16_len(l) <= 40);
    let at_ok = s.get("at").is_some_and(is_finite);
    let keys_ok = patch.as_object().unwrap().keys().all(|k| k == "seq" || k == "set");
    let seq_ok = match patch.get("seq") {
        Some(Value::Null) => true,
        Some(q) if q.is_object() => is_integer_opt(q.get("at")) && q["at"].as_f64().is_some_and(|f| f >= 0.0) && is_str(q.get("del")) && is_str(q.get("ins")),
        _ => false,
    };
    let set_ok = set.as_object().unwrap().iter().all(|(k, v)| step_key(k) && k != "seq" && v.as_array().is_some_and(|a| a.len() == 2));
    int_gt0 && label_ok && kind_ok && at_ok && keys_ok && seq_ok && set_ok
}

fn num_of(v: Option<&Value>) -> f64 { v.and_then(Value::as_f64).unwrap_or(f64::NAN) }

/// What is wrong with a record, as sentences (an empty list: nothing).
pub fn validate(r: &Value) -> Vec<String> {
    let mut p: Vec<String> = vec![];
    if !r.is_object() { return vec!["not a record".into()] }
    let g = |k: &str| r.get(k);
    let kind = g("kind").and_then(Value::as_str);
    if !kind.is_some_and(|k| KINDS.contains(&k)) { p.push("an unknown kind of record".into()) }
    if !is_integer_opt(g("schema")) { p.push("no schema number".into()) }
    if !is_id(g("id")) { p.push("no identifier".into()) }
    let size_ok = |v: Option<&Value>| is_integer_opt(v) && { let n = num_of(v); (0.0..=LIMIT_ATTACHMENT).contains(&n) };
    match kind {
        Some("attachment") => {
            p.extend(owner_problems(g("owner")));
            pb(&mut p, !is_label(g("label")), "a bad label");
            pb(&mut p, !g("fileName").and_then(Value::as_str).is_some_and(|f| !f.is_empty() && utf16_len(f) <= 255 && !f.contains(['\\', '/', '\u{0}'])), "a bad file name");
            pb(&mut p, !is_str(g("mime")), "no file type");
            pb(&mut p, !size_ok(g("size")), "a bad size");
            pb(&mut p, !is_hex(g("sha256")), "a bad content hash");
            pb(&mut p, !is_iso(g("created")), "no time");
        }
        Some("note") => {
            p.extend(owner_problems(g("owner")));
            pb(&mut p, !is_label(g("label")), "a bad label");
            pb(&mut p, !g("text").and_then(Value::as_str).is_some_and(|t| utf16_len(t) <= LIMIT_NOTE), "bad text");
            pb(&mut p, !is_iso(g("created")) || !is_iso(g("modified")), "no time");
        }
        Some("run") => {
            pb(&mut p, !g("tool").and_then(Value::as_str).is_some_and(|t| TOOLS.contains(&t)), "an unknown tool");
            pb(&mut p, !g("inputs").and_then(Value::as_array).is_some_and(|a| a.iter().all(|x| x.is_object() && is_id(x.get("id")) && x.get("sha256").is_none_or(|s| hex64(&to_s(s))))), "bad inputs");
            pb(&mut p, !(g("params").is_some_and(Value::is_object) && g("result").is_some_and(Value::is_object)), "bad parameters or result");
            pb(&mut p, !g("attachments").and_then(Value::as_array).is_some_and(|a| a.iter().all(|x| is_id(Some(x)))), "bad attachments");
            pb(&mut p, !is_iso(g("created")), "no time");
        }
        Some("version") => {
            // a named version of a sequence: its text is stored as an object by hash, like an attachment
            p.extend(owner_problems(g("owner")));
            pb(&mut p, !is_label(g("name")) || trim(g("name").and_then(Value::as_str).unwrap_or("")).is_empty(), "a bad name");
            pb(&mut p, g("note").is_some_and(|n| !n.as_str().is_some_and(|s| utf16_len(s) <= LIMIT_NOTE)), "a bad note");
            pb(&mut p, !is_str(g("format")), "no format");
            pb(&mut p, !size_ok(g("size")), "a bad size");
            pb(&mut p, !is_hex(g("sha256")), "a bad content hash");
            pb(&mut p, !is_iso(g("created")), "no time");
        }
        Some("history") => {
            // the operation log of a sequence: the steps that can still be walked, and how many of them are in force
            p.extend(owner_problems(g("owner")));
            let ops = g("ops").and_then(Value::as_array);
            match ops {
                Some(o) if o.len() <= LIMIT_HISTORY_OPS => pb(&mut p, !o.iter().all(history_step_ok), "a step that is not one"),
                _ => pb(&mut p, true, "a bad list of steps"),
            }
            let at_bad = !is_integer_opt(g("at")) || num_of(g("at")) < 0.0 || ops.is_none_or(|o| num_of(g("at")) > o.len() as f64);
            pb(&mut p, at_bad, "a bad position in the history");
            pb(&mut p, g("seqSha256").is_some_and(|s| !is_hex(Some(s))), "a bad sequence hash");
            pb(&mut p, !is_iso(g("created")) || !is_iso(g("modified")), "no time");
        }
        Some("anchor") => {
            pb(&mut p, !g("lastRelPath").and_then(Value::as_str).is_some_and(|s| pathrules::check_rel(s) && !s.is_empty()), "a bad last path");
            pb(&mut p, !is_hex(g("lastSha256")), "a bad hash");
            pb(&mut p, !is_label(g("label")), "a bad label");
            pb(&mut p, !is_iso(g("firstSeen")), "no time");
        }
        _ => {}
    }
    p
}

/// text -> `{ record }` | `{ problem }`; a record with a newer schema is returned as it is, marked `newer`, and must never be rewritten.
#[derive(Debug, Clone, PartialEq)]
pub enum Read { Record(Value), Newer(Value), Problem(String) }

impl Read {
    pub fn to_json(&self) -> Value {
        match self {
            Read::Record(r) => json!({ "record": r }),
            Read::Newer(r) => json!({ "record": r, "newer": true }),
            Read::Problem(p) => json!({ "problem": p }),
        }
    }
}

pub fn read_record(text: &str, kind: Option<&str>) -> Read {
    if utf16_len(text) > LIMIT_RECORD { return Read::Problem("It is too big to be a record.".into()) }
    let r = match parse_strict(text) { Ok(r) => r, Err(e) => return Read::Problem(e) };
    if r.is_object() && r.get("schema").is_some_and(|s| is_integer(s) && s.as_f64().is_some_and(|f| f > SCHEMA as f64)) { return Read::Newer(r) }
    let bad = validate(&r);
    if let Some(b) = bad.first() { return Read::Problem(format!("Not a valid record: {b}.")) }
    if let Some(k) = kind.filter(|k| !k.is_empty()) { if r.get("kind").and_then(Value::as_str) != Some(k) { return Read::Problem("It is in the wrong folder for its kind.".into()) } }
    Read::Record(r)
}

// ── new records: the fields a caller gives, `undefined` (absent) ones left out ──

fn base(kind: &str, f: &Value) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("kind".into(), json!(kind));
    m.insert("schema".into(), json!(SCHEMA));
    if let Some(id) = f.get("id") { m.insert("id".into(), id.clone()); }
    m
}
fn put(m: &mut Map<String, Value>, f: &Value, keys: &[&str]) { for k in keys { if let Some(v) = f.get(*k) { m.insert((*k).into(), v.clone()); } } }
fn or_val(f: &Value, k: &str, d: Value) -> Value { match f.get(k) { Some(v) if truthy(v) => v.clone(), _ => d } }

pub fn new_attachment(f: &Value) -> Value { let mut m = base("attachment", f); put(&mut m, f, &["owner", "label", "fileName", "mime", "size", "sha256", "created"]); Value::Object(m) }
pub fn new_note(f: &Value) -> Value {
    let mut m = base("note", f);
    put(&mut m, f, &["owner", "label", "text", "created"]);
    if let Some(v) = f.get("modified").filter(|v| truthy(v)).or(f.get("created")) { m.insert("modified".into(), v.clone()); }
    Value::Object(m)
}
pub fn new_version(f: &Value) -> Value {
    let mut m = base("version", f);
    put(&mut m, f, &["owner", "name"]);
    if truthy_opt(f.get("note")) { m.insert("note".into(), f["note"].clone()); }
    m.insert("format".into(), or_val(f, "format", json!("genbank")));
    put(&mut m, f, &["size", "sha256", "length", "features", "created"]);
    Value::Object(m)
}
pub fn new_history(f: &Value) -> Value {
    let mut m = base("history", f);
    put(&mut m, f, &["owner", "ops", "at"]);
    if truthy_opt(f.get("seqSha256")) { m.insert("seqSha256".into(), f["seqSha256"].clone()); }
    put(&mut m, f, &["created"]);
    if let Some(v) = f.get("modified").filter(|v| truthy(v)).or(f.get("created")) { m.insert("modified".into(), v.clone()); }
    Value::Object(m)
}
pub fn new_run(f: &Value) -> Value {
    let mut m = base("run", f);
    put(&mut m, f, &["tool"]);
    m.insert("inputs".into(), or_val(f, "inputs", json!([])));
    m.insert("params".into(), or_val(f, "params", json!({})));
    m.insert("result".into(), or_val(f, "result", json!({})));
    m.insert("attachments".into(), or_val(f, "attachments", json!([])));
    put(&mut m, f, &["created"]);
    Value::Object(m)
}
pub fn new_anchor(f: &Value) -> Value { let mut m = base("anchor", f); put(&mut m, f, &["lastRelPath", "lastSha256", "label", "firstSeen"]); Value::Object(m) }

/// Does a record belong to the sequence `who` (`{ id, sha256 }`)? An identifier is compared by itself; a file with no identifier is
/// known by its content hash only.
pub fn owner_matches(owner: &Value, who: &Value) -> bool {
    if !owner.is_object() || !truthy(who) { return false }
    if let Some(id) = owner.get("id") {
        return truthy_opt(who.get("id")) && to_s(id).to_lowercase() == to_s(&who["id"]).to_lowercase();
    }
    !truthy_opt(who.get("id")) && owner.get("sha256").and_then(Value::as_str).is_some() && owner.get("sha256") == who.get("sha256")
}

// ── names inside the folder ──

/// `^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\.json$`
pub fn is_record_name(name: &str) -> bool {
    let b = name.as_bytes();
    if b.len() != 36 + 5 || !name.ends_with(".json") { return false }
    let hex = |c: &u8| c.is_ascii_digit() || (b'a'..=b'f').contains(c);
    for (i, c) in b[..36].iter().enumerate() {
        let ok = match i {
            8 | 13 | 18 | 23 => *c == b'-',
            14 => (b'1'..=b'8').contains(c),
            19 => matches!(c, b'8' | b'9' | b'a' | b'b'),
            _ => hex(c),
        };
        if !ok { return false }
    }
    true
}
pub fn record_rel(kind: &str, id: &str) -> String { format!("records/{kind}/{id}.json") }
pub fn object_rel(sha: &str) -> String { format!("objects/{}/{sha}", &sha[..2.min(sha.len())]) }

pub const README_TEXT: &str = "This is CloneBio's hidden folder for the files beside it.\n\nYour sequence files are in the folder above, exactly as you made them. This folder holds the things a sequence file cannot hold:\ngel photographs and other attachments, notes, named versions of a sequence, saved histories (the steps of the History tab), and records of runs. It was made the first time you attached something,\nwrote a note or saved a named version.\n\nWhat is safe to delete\n  cache/ and tmp/   always. They only make CloneBio faster, and are made again when needed.\n  records/ and objects/   these are your notes, attachments, named versions and run records. Deleting them loses those and nothing else;\n                          your sequence files are never changed by it. CloneBio can list what is in here (File > Sidecar Report).\n\nMoving or copying\n  Copy the whole folder with your sequences and everything stays tied to the right sequences, because records point at a\n  sequence by its identifier (kept inside the sequence file), not by where it is stored.\n\nSharing and version control\n  Each item is its own small file, so a sync program or git can merge them without trouble. cache/ and tmp/ are best left out\n  of syncing (a .gitignore for that is already here).\n";
pub const GITIGNORE_TEXT: &str = "cache/\ntmp/\n";

pub fn sidecar_info(f: &Value) -> Value {
    let mut m = Map::new();
    m.insert("kind".into(), json!("sidecar"));
    m.insert("schema".into(), json!(SCHEMA));
    if let Some(v) = f.get("sidecarId") { m.insert("sidecarId".into(), v.clone()); }
    if let Some(v) = f.get("created") { m.insert("created".into(), v.clone()); }
    m.insert("minReaderSchema".into(), json!(1));
    m.insert("space".into(), or_val(f, "space", json!({})));
    Value::Object(m)
}

// ── the report ──

pub struct Report { pub lines: Vec<String>, pub counts: Map<String, Value>, pub orphans: Vec<Value>, pub problems: Vec<Value> }

impl Report {
    pub fn to_json(&self) -> Value { json!({ "lines": self.lines, "counts": self.counts, "orphans": self.orphans, "problems": self.problems }) }
}

/// `facts`: `{ records: [{ record, file }], strays: [name], problems: [{ file, text }], objects: { count, bytes }, missingObjects: [sha] }`.
/// `is_live(owner)` says whether a record's sequence is in a folder the app knows; without it nothing is reported as gone.
pub fn build_report(f: &Value, is_live: Option<&dyn Fn(&Value) -> bool>) -> Report {
    let mut counts = Map::new();
    for k in KINDS { counts.insert(k.into(), json!(0)); }
    let mut orphans = vec![];
    for rf in f.get("records").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let record = &rf["record"];
        let file = rf.get("file").cloned().unwrap_or(Value::Null);
        if truthy_opt(record.get("newer")) { continue }
        let kind = to_s(&record["kind"]);
        let n = counts.get(&kind).and_then(Value::as_i64).unwrap_or(0) + 1;
        counts.insert(kind.clone(), json!(n));
        if let Some(live) = is_live {
            if kind == "anchor" {
                if !live(&json!({ "id": record["id"] })) {
                    let label = if truthy_opt(record.get("label")) { to_s(&record["label"]) } else { to_s(&record["id"]) };
                    orphans.push(json!({ "file": file, "why": format!("the sequence \"{label}\" is not in any folder CloneBio knows") }));
                }
            } else if kind != "run" && truthy_opt(record.get("owner")) && !live(&record["owner"]) {
                let extra = if truthy_opt(record["owner"].get("path")) { " (a file with no identifier that changed or moved)" } else { "" };
                orphans.push(json!({ "file": file, "why": format!("its sequence is not in any folder CloneBio knows{extra}") }));
            }
        }
    }
    let cnt = |k: &str| counts.get(k).and_then(Value::as_i64).unwrap_or(0);
    let n = |c: i64, one: &str, many: &str| format!("{c} {}", if c == 1 { one } else { many });
    let (oc, ob) = (f.get("objects").and_then(|o| o.get("count")).and_then(Value::as_i64).unwrap_or(0), f.get("objects").and_then(|o| o.get("bytes")).and_then(Value::as_f64).unwrap_or(0.0));
    let mut lines = vec![];
    lines.push(format!("{} ({oc} stored {}, {})", n(cnt("attachment"), "attachment", "attachments"), if oc == 1 { "file" } else { "files" }, bytes_text(ob)));
    lines.push(n(cnt("note"), "note", "notes"));
    lines.push(n(cnt("run"), "run record", "run records"));
    if cnt("version") > 0 { lines.push(n(cnt("version"), "named version", "named versions")) }
    if cnt("history") > 0 { lines.push(format!("{} (the steps of the History tab, kept so undo can come back)", n(cnt("history"), "saved history", "saved histories"))) }
    if cnt("anchor") > 0 { lines.push(format!("{} (where a sequence with notes was last seen)", n(cnt("anchor"), "place marker", "place markers"))) }
    if !orphans.is_empty() { lines.push(format!("{} (kept; removing them is a separate step)", n(orphans.len() as i64, "item whose sequence is gone", "items whose sequence is gone"))) }
    let strays: Vec<String> = f.get("strays").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(to_s).collect());
    if !strays.is_empty() {
        lines.push(format!("{} (kept and never read): {}{}", n(strays.len() as i64, "file that is not a record", "files that are not records"), strays.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if strays.len() > 3 { "…" } else { "" }));
    }
    let mut problems: Vec<Value> = f.get("problems").and_then(Value::as_array).cloned().unwrap_or_default();
    for sha in f.get("missingObjects").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        problems.push(json!({ "file": crate::js::slice16(&to_s(sha), 0, 12), "text": "an attached file is missing" }));
    }
    for p in problems.iter().take(6) { lines.push(format!("Problem: {}: {}", join(p.get("file")), join(p.get("text")))) }
    if problems.len() > 6 { lines.push(format!("… and {} more problems", problems.len() - 6)) }
    Report { lines, counts, orphans, problems }
}
fn join(v: Option<&Value>) -> String { match v { None => "undefined".into(), Some(x) => to_s(x) } }

/// `b < 1024 ? b + ' bytes' : b < 1048576 ? (b / 1024).toFixed(1) + ' KB' : (b / 1048576).toFixed(1) + ' MB'`
pub fn bytes_text(b: f64) -> String {
    // toFixed picks the larger candidate on an exact tie, where Rust's formatting picks the even one
    let fixed = |x: f64| { let n = (x * 10.0).round() as i64; format!("{}.{}", n / 10, n % 10) };
    if b < 1024.0 { format!("{} bytes", crate::js::num_str(b)) } else if b < 1_048_576.0 { format!("{} KB", fixed(b / 1024.0)) } else { format!("{} MB", fixed(b / 1_048_576.0)) }
}
fn pb(p: &mut Vec<String>, c: bool, t: &str) { if c { p.push(t.into()) } }
