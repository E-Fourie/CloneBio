//! Online BLAST through NCBI's public BLAST URL API. Port of `main:electron/blast.js`.
//!
//! It runs only when the person presses the button and agrees to it. NCBI's rules: no more than one request every 10 seconds, no polling one
//! search more than once a minute, and say which tool is calling. The pacing is enforced here, so a caller cannot get it wrong.

use crate::transport::{Request, Transport};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const HOST: &str = "https://blast.ncbi.nlm.nih.gov/Blast.cgi";
pub const MIN_GAP_MS: i64 = 10_000;
pub const POLL_MS: i64 = 60_000;
pub const FIRST_WAIT_MS: i64 = 15_000;
pub const MAX_WAIT_MS: i64 = 20 * 60_000;
pub const PROGRAMS: [&str; 5] = ["blastn", "blastp", "blastx", "tblastn", "tblastx"];
pub const DATABASES: [&str; 8] = ["core_nt", "nt", "refseq_select", "nr", "swissprot", "refseq_protein", "pdbnt", "pdbaa"];

/// Time, as the search sees it. The real one is [`SystemClock`]; tests move a fake clock by hand.
pub trait Clock {
    fn now_ms(&self) -> i64;
    fn sleep_ms(&self, ms: i64);
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
    }
    fn sleep_ms(&self, ms: i64) { if ms > 0 { std::thread::sleep(Duration::from_millis(ms as u64)) } }
}

/// What the person asked for. Anything unknown falls back to a safe default in [`clean`].
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub seq: String,
    pub program: Option<String>,
    pub database: Option<String>,
    /// `false` turns megablast off; anything else (including unset) leaves it on for blastn.
    pub megablast: Option<bool>,
    /// JS `Number(q.hits)`; NaN, 0 and unset all mean 20.
    pub hits: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clean {
    pub program: String,
    pub database: String,
    pub seq: String,
    pub megablast: bool,
    pub hits: f64,
}

impl Clean {
    pub fn to_json(&self) -> Value { json!({ "program": self.program, "database": self.database, "seq": self.seq, "megablast": self.megablast, "hits": self.hits }) }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Job { pub rid: String, pub rtoe: f64, pub query: Clean }

#[derive(Debug, Clone, PartialEq)]
pub struct Status { pub status: String, pub hits: bool }

#[derive(Debug, Clone, Default)]
pub struct Progress { pub stage: &'static str, pub rid: Option<String>, pub seconds: Option<i64> }

#[derive(Debug, Clone, PartialEq)]
pub struct Results { pub query_length: Value, pub hits: Vec<Value>, pub program: Value, pub database: Value }

impl Results {
    pub fn to_json(&self) -> Value {
        json!({ "queryLength": self.query_length, "hits": self.hits, "program": self.program, "database": self.database })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome { pub rid: String, pub query: Clean, pub none: bool, pub results: Option<Results> }

impl Outcome {
    /// The same shape the JS `run` returned.
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("rid".into(), json!(self.rid));
        m.insert("query".into(), self.query.to_json());
        match &self.results {
            Some(r) => { if let Value::Object(o) = r.to_json() { for (k, v) in o { m.insert(k, v); } } }
            None => { m.insert("hits".into(), json!([])); m.insert("none".into(), json!(true)); }
        }
        Value::Object(m)
    }
}

/// `URLSearchParams` serialisation (application/x-www-form-urlencoded).
pub fn form_encode(pairs: &[(String, String)]) -> String {
    fn enc(s: &str, out: &mut String) {
        for b in s.bytes() {
            match b {
                b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => out.push(b as char),
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
    }
    let mut out = String::new();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 { out.push('&') }
        enc(k, &mut out); out.push('='); enc(v, &mut out);
    }
    out
}

pub struct Client<'a> {
    pub transport: &'a dyn Transport,
    pub clock: &'a dyn Clock,
    pub tool: String,
    pub email: String,
    pub gap: i64,
    pub poll: i64,
    pub first_wait: i64,
    pub max_wait: i64,
    /// Shared between clients so the 10-second gap also holds between searches. Starts at 0.
    pub state: Arc<AtomicI64>,
}

impl<'a> Client<'a> {
    pub fn new(transport: &'a dyn Transport, clock: &'a dyn Clock) -> Client<'a> {
        Client { transport, clock, tool: "CloneBio".into(), email: String::new(), gap: MIN_GAP_MS, poll: POLL_MS, first_wait: FIRST_WAIT_MS, max_wait: MAX_WAIT_MS, state: Arc::new(AtomicI64::new(0)) }
    }

    fn request(&self, post: bool, params: &[(String, String)]) -> Result<String, String> {
        let wait = self.state.load(Ordering::SeqCst) + self.gap - self.clock.now_ms();
        if wait > 0 { self.clock.sleep_ms(wait) }
        self.state.store(self.clock.now_ms(), Ordering::SeqCst);
        let mut all: Vec<(String, String)> = vec![("tool".into(), self.tool.clone())];
        if !self.email.is_empty() { all.push(("email".into(), self.email.clone())) }
        for (k, v) in params {
            if let Some(slot) = all.iter_mut().find(|(ek, _)| ek == k) { slot.1 = v.clone() } else { all.push((k.clone(), v.clone())) }
        }
        let p = form_encode(&all);
        let req = if post {
            Request::post(HOST, p.into_bytes()).header("Content-Type", "application/x-www-form-urlencoded")
        } else { Request::get(format!("{HOST}?{p}")) }
            .timeout(Duration::from_secs(120)).max_bytes(64 * 1024 * 1024);
        let res = self.transport.send(&req).map_err(|e| e.to_string())?;
        if !res.ok() { return Err(format!("NCBI answered with an error ({}). Try again in a few minutes.", res.status)) }
        Ok(res.text())
    }

    pub fn clean(&self, q: &Query) -> Result<Clean, String> { clean(q) }

    pub fn submit(&self, q: &Query) -> Result<Job, String> {
        let c = clean(q)?;
        let mut params: Vec<(String, String)> = vec![
            ("CMD".into(), "Put".into()), ("PROGRAM".into(), c.program.clone()), ("DATABASE".into(), c.database.clone()),
            ("QUERY".into(), c.seq.clone()), ("HITLIST_SIZE".into(), js_num(c.hits)),
        ];
        if c.megablast { params.push(("MEGABLAST".into(), "on".into())) }
        if c.seq.chars().count() < 30 && c.program == "blastn" {
            params.push(("WORD_SIZE".into(), "7".into())); params.push(("EXPECT".into(), "1000".into()));
            params.retain(|(k, _)| k != "MEGABLAST");
        }
        let text = self.request(true, &params)?;
        let rid = find_after(&text, "RID", |s| { let n = s.chars().take_while(|c| !c.is_whitespace()).count(); (n > 0).then_some(n) });
        let rtoe = find_after(&text, "RTOE", |s| { let n = s.bytes().take_while(u8::is_ascii_digit).count(); (n > 0).then_some(n) });
        let Some(rid) = rid else { return Err("NCBI did not accept the search.".into()) };
        let rtoe = rtoe.and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        Ok(Job { rid, rtoe, query: c })
    }

    pub fn status(&self, rid: &str) -> Result<Status, String> {
        let text = self.request(false, &[("CMD".into(), "Get".into()), ("FORMAT_OBJECT".into(), "SearchInfo".into()), ("RID".into(), rid.into())])?;
        let st = text.match_indices("Status=").find_map(|(i, m)| {
            let w: String = text[i + m.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            (!w.is_empty()).then_some(w)
        }).unwrap_or_else(|| "UNKNOWN".into());
        Ok(Status { status: st, hits: text.contains("ThereAreHits=yes") })
    }

    pub fn fetch_results(&self, rid: &str) -> Result<Results, String> {
        let text = self.request(false, &[("CMD".into(), "Get".into()), ("RID".into(), rid.into()), ("FORMAT_TYPE".into(), "JSON2_S".into())])?;
        let data: Value = serde_json::from_str(&text).map_err(|_| "NCBI sent results in a form CloneBio could not read.".to_string())?;
        parse_results(&data)
    }

    /// Runs a whole search: send it, wait, collect the hits. `progress` is called along the way; `cancelled` is checked between waits.
    pub fn run(&self, q: &Query, progress: &mut dyn FnMut(Progress), cancelled: &dyn Fn() -> bool) -> Result<Outcome, String> {
        progress(Progress { stage: "sending", ..Default::default() });
        let job = self.submit(q)?;
        let started = self.clock.now_ms();
        progress(Progress { stage: "waiting", rid: Some(job.rid.clone()), seconds: Some(0) });
        self.clock.sleep_ms(self.first_wait.max(((job.rtoe * 1000.0).min(120_000.0)) as i64));
        loop {
            if cancelled() { return Err("Cancelled.".into()) }
            if self.clock.now_ms() - started > self.max_wait { return Err(format!("NCBI took too long. Try again later; the search was {}.", job.rid)) }
            let s = self.status(&job.rid)?;
            if s.status == "READY" {
                if !s.hits { return Ok(Outcome { rid: job.rid, query: job.query, none: true, results: None }) }
                progress(Progress { stage: "reading", rid: Some(job.rid.clone()), seconds: None });
                let r = self.fetch_results(&job.rid)?;
                return Ok(Outcome { rid: job.rid, query: job.query, none: false, results: Some(r) });
            }
            if s.status == "FAILED" || s.status == "UNKNOWN" { return Err(format!("NCBI could not run this search ({}).", s.status.to_lowercase())) }
            let secs = ((self.clock.now_ms() - started) as f64 / 1000.0).round() as i64;
            progress(Progress { stage: "waiting", rid: Some(job.rid.clone()), seconds: Some(secs) });
            self.clock.sleep_ms(self.poll);
        }
    }
}

/// JS `RegExp` of the shape `KEY\s*=\s*(token)`: the first place the key is followed by `=` and a token that `take` accepts (it returns the token's length).
fn find_after(text: &str, key: &str, take: impl Fn(&str) -> Option<usize>) -> Option<String> {
    for (i, _) in text.match_indices(key) {
        let rest = text[i + key.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        if let Some(n) = take(rest) {
            // n counts chars for the non-space token and bytes for digits; both are whole-character prefixes here
            let end = rest.char_indices().nth(n).map(|(b, _)| b).unwrap_or(rest.len());
            return Some(rest[..end.min(rest.len())].to_string());
        }
    }
    None
}

/// A JS number printed the way `String(n)` does for the values that occur here.
fn js_num(n: f64) -> String { if n.fract() == 0.0 { format!("{}", n as i64) } else { format!("{n}") } }

/// What to search for, checked before anything is sent.
pub fn clean(q: &Query) -> Result<Clean, String> {
    let program = match &q.program { Some(p) if PROGRAMS.contains(&p.as_str()) => p.clone(), _ => "blastn".to_string() };
    let database = match &q.database {
        Some(d) if DATABASES.contains(&d.as_str()) => d.clone(),
        _ => if matches!(program.as_str(), "blastn" | "tblastn" | "tblastx") { "core_nt".into() } else { "nr".into() },
    };
    let seq: String = q.seq.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*' || *c == '-').collect::<String>().to_ascii_uppercase();
    let n = seq.chars().count();
    if n < 7 { return Err("The sequence is too short to search.".into()) }
    if n > 500_000 { return Err("The sequence is too long to send (limit 500,000 bases).".into()) }
    let h = q.hits.filter(|h| !h.is_nan() && *h != 0.0).unwrap_or(20.0);
    Ok(Clean { megablast: program == "blastn" && q.megablast != Some(false), program, database, seq, hits: h.min(100.0).max(1.0) })
}

fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(true), Value::String(s) => !s.is_empty(), _ => true }
}
/// JS `a || b`.
fn or(a: Option<&Value>, b: Value) -> Value { match a { Some(v) if truthy(v) => v.clone(), _ => b } }

/// NCBI's single-file JSON: `BlastOutput2[0].report.results.search` with a list of hits, each with alignments (hsps).
pub fn parse_results(data: &Value) -> Result<Results, String> {
    let bad = || "NCBI sent results in a form CloneBio could not read.".to_string();
    let report = data.get("BlastOutput2").and_then(|a| a.get(0)).and_then(|o| o.get("report")).filter(|v| truthy(v)).ok_or_else(bad)?;
    let search = report.get("results").and_then(|r| r.get("search")).filter(|v| truthy(v)).ok_or_else(bad)?;
    let mut hits = vec![];
    if let Some(list) = search.get("hits").filter(|v| truthy(v)) {
        let list = list.as_array().ok_or_else(bad)?;
        for h in list {
            let empty = json!({});
            let d = h.get("description").and_then(|d| d.get(0)).filter(|v| truthy(v)).unwrap_or(&empty);
            let mut hsps = vec![];
            if let Some(hl) = h.get("hsps").filter(|v| truthy(v)) {
                for x in hl.as_array().ok_or_else(bad)? {
                    let minus = |k: &str| x.get(k).and_then(Value::as_str) == Some("Minus");
                    let mut m = Map::new();
                    // fields that are undefined in JS are left out, as JSON.stringify leaves them out
                    let put = |m: &mut Map<String, Value>, k: &str, src: &str| { if let Some(v) = x.get(src) { m.insert(k.into(), v.clone()); } };
                    put(&mut m, "bits", "bit_score"); put(&mut m, "score", "score"); put(&mut m, "evalue", "evalue"); put(&mut m, "identity", "identity"); put(&mut m, "positive", "positive");
                    m.insert("gaps".into(), or(x.get("gaps"), json!(0)));
                    put(&mut m, "length", "align_len"); put(&mut m, "queryFrom", "query_from"); put(&mut m, "queryTo", "query_to"); put(&mut m, "hitFrom", "hit_from"); put(&mut m, "hitTo", "hit_to");
                    m.insert("strand".into(), json!(if minus("hit_strand") || minus("query_strand") { "-" } else { "+" }));
                    m.insert("qseq".into(), or(x.get("qseq"), json!("")));
                    m.insert("hseq".into(), or(x.get("hseq"), json!("")));
                    m.insert("midline".into(), or(x.get("midline"), json!("")));
                    hsps.push(Value::Object(m));
                }
            }
            hits.push(json!({
                "accession": or(d.get("accession"), or(d.get("id"), json!(""))),
                "title": or(d.get("title"), json!("")),
                "organism": or(d.get("sciname"), json!("")),
                "taxid": or(d.get("taxid"), Value::Null),
                "length": or(h.get("len"), json!(0)),
                "hsps": hsps,
            }));
        }
    }
    let db = report.get("search_target").and_then(|t| t.get("db")).filter(|v| truthy(v)).cloned().unwrap_or(json!(""));
    Ok(Results { query_length: or(search.get("query_len"), json!(0)), hits, program: or(report.get("program"), json!("")), database: db })
}
