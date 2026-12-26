//! Operation log: every change to a document is an operation record, and undo, redo and "go back to step N" are
//! worked out from the log. Port of `main:app/js/core/oplog.js`.
//!
//! A record holds the change in both directions, so a document can be rebuilt from the file as it was opened plus
//! the records, and any step can be walked back without keeping a second copy of the document.
//!
//! Documents here are plain JSON objects ([`Doc`]): a patch only knows "the sequence" and "every other field is a whole
//! value", so it works for any document shape. Convert a [`crate::edit::Document`] with `serde_json::to_value`.
//!
//! Differences from the JS, all invisible in the JSON the log writes:
//!   - `undefined` (a key that was absent) is `None`; it is written as `null`, exactly as the JS does when it copies a record.
//!   - Keys keep insertion order (`serde_json` `preserve_order`), as in the JS.
//!   - Times (`at`) are whole milliseconds.

use serde::de::Error as _;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::rc::Rc;

use crate::edit::{u16_len, u16_slice};

/// A document as the log sees it: a JSON object.
pub type Doc = Map<String, Value>;

fn num_eq(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    match (a.as_i64(), b.as_i64()) { (Some(x), Some(y)) => x == y, _ => a.as_f64() == b.as_f64() }
}

/// `deepEqual`: structural equality as the JS means it (numbers compare by value, so 1 equals 1.0).
pub fn deep_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => num_eq(x, y),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| deep_equal(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| deep_equal(v, w))),
        _ => a == b,
    }
}

/// `deepEqual` where either side may be `undefined` (a missing key): two missing values are equal, a missing and a present one are not.
pub fn deep_equal_opt(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) { (None, None) => true, (Some(x), Some(y)) => deep_equal(x, y), _ => false }
}

fn deep_equal_doc(a: &Doc, b: &Doc) -> bool {
    a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| deep_equal(v, w)))
}

// ── patches ──

/// The sequence changes as one splice: what was there from `at` (`del`) and what is there instead (`ins`). `at` counts UTF-16 units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeqPatch { pub at: usize, pub del: String, pub ins: String }

/// A changed field: `[old, new]`, either of which may be absent (`None` is the JS `undefined`).
pub type Pair = (Option<Value>, Option<Value>);

/// The fields other than the sequence that changed, as `[old, new]` pairs, in the order they were found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SetMap(pub Vec<(String, Pair)>);

impl SetMap {
    pub fn get(&self, k: &str) -> Option<&Pair> { self.0.iter().find(|(n, _)| n == k).map(|(_, p)| p) }
    pub fn has(&self, k: &str) -> bool { self.get(k).is_some() }
    fn put(&mut self, k: &str, p: Pair) {
        if let Some(e) = self.0.iter_mut().find(|(n, _)| n == k) { e.1 = p } else { self.0.push((k.to_string(), p)) }
    }
}

impl Serialize for SetMap {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, (a, b)) in &self.0 {
            m.serialize_entry(k, &[a.clone().unwrap_or(Value::Null), b.clone().unwrap_or(Value::Null)])?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for SetMap {
    // From JSON, `null` is a value (the copy the JS makes turns `undefined` into `null`), so every entry is present.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let mut out = SetMap::default();
        for (k, v) in m {
            match v { Value::Array(mut a) if a.len() == 2 => { let b = a.pop().unwrap(); let x = a.pop().unwrap(); out.0.push((k, (Some(x), Some(b)))) } _ => return Err(D::Error::custom("not a pair")) }
        }
        Ok(out)
    }
}

/// What changed between two documents: `{ seq: null | { at, del, ins }, set: { key: [old, new] } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch { pub seq: Option<SeqPatch>, pub set: SetMap }

fn seq_of(d: &Doc) -> String {
    match d.get("seq") { Some(Value::String(s)) => s.clone(), _ => String::new() }
}

/// What changed from `a` to `b`.
pub fn make_patch(a: &Doc, b: &Doc) -> Patch {
    let mut seq = None;
    let (sa, sb) = (seq_of(a), seq_of(b));
    if sa != sb {
        let (ua, ub): (Vec<u16>, Vec<u16>) = (sa.encode_utf16().collect(), sb.encode_utf16().collect());
        let max = ua.len().min(ub.len());
        let mut p = 0;
        while p < max && ua[p] == ub[p] { p += 1 }
        let mut s = 0;
        while s < max - p && ua[ua.len() - 1 - s] == ub[ub.len() - 1 - s] { s += 1 }
        seq = Some(SeqPatch { at: p, del: String::from_utf16_lossy(&ua[p..ua.len() - s]), ins: String::from_utf16_lossy(&ub[p..ub.len() - s]) });
    }
    let mut set = SetMap::default();
    let mut keys: Vec<&String> = a.keys().collect();
    for k in b.keys() { if !a.contains_key(k) { keys.push(k) } }
    for k in keys {
        if k == "seq" { continue }
        if deep_equal_opt(a.get(k), b.get(k)) { continue }
        set.put(k, (a.get(k).cloned(), b.get(k).cloned()));
    }
    Patch { seq, set }
}

/// The patch that undoes `p`.
pub fn invert(p: &Patch) -> Patch {
    Patch {
        seq: p.seq.as_ref().map(|s| SeqPatch { at: s.at, del: s.ins.clone(), ins: s.del.clone() }),
        set: SetMap(p.set.0.iter().map(|(k, (a, b))| (k.clone(), (b.clone(), a.clone()))).collect()),
    }
}

/// Applies a patch (or, `backwards`, undoes it) and returns a new document; errors when the patch does not fit.
///
/// `header_free` (used when loading a saved history onto a file read back from disk): the header facts (`meta`) are not checked
/// against the record, and only the header entries the record itself changed are set.
pub fn apply_patch(doc: &Doc, patch: &Patch, backwards: bool, header_free: bool) -> Result<Doc, String> {
    let inverted;
    let p = if backwards { inverted = invert(patch); &inverted } else { patch };
    let mut out = doc.clone();
    if let Some(sp) = &p.seq {
        let cur = seq_of(doc);
        if u16_slice(&cur, sp.at, sp.at + u16_len(&sp.del)) != sp.del { return Err("The history does not fit this sequence.".to_string()) }
        out.insert("seq".to_string(), Value::String(format!("{}{}{}", u16_slice(&cur, 0, sp.at), sp.ins, u16_slice(&cur, sp.at + u16_len(&sp.del), usize::MAX))));
    }
    for (k, (from, to)) in &p.set.0 {
        if header_free && k == "meta" {
            if let (Some(Value::Object(f)), Some(Value::Object(t)), Some(Value::Object(dm))) = (from, to, doc.get("meta")) {
                let mut m = dm.clone();
                let mut keys: Vec<&String> = f.keys().collect();
                for mk in t.keys() { if !f.contains_key(mk) { keys.push(mk) } }
                for mk in keys {
                    if deep_equal_opt(f.get(mk), t.get(mk)) { continue }
                    match t.get(mk) { None => { m.shift_remove(mk); } Some(v) => { m.insert(mk.clone(), v.clone()); } }
                }
                out.insert("meta".to_string(), Value::Object(m));
                continue;
            }
        }
        if !deep_equal_opt(doc.get(k), from.as_ref()) { return Err(format!("The history does not fit this document ({k}).")) }
        match to { None => { out.shift_remove(k); } Some(v) => { out.insert(k.clone(), v.clone()); } }
    }
    Ok(out)
}

/// What sort of edit a patch was: 'sequence', 'annotations', 'topology', 'rename' or 'other'.
pub fn kind_of(patch: &Patch) -> &'static str {
    if patch.seq.is_some() { "sequence" }
    else if patch.set.has("features") || patch.set.has("primers") { "annotations" }
    else if patch.set.has("circular") { "topology" }
    else if patch.set.has("name") { "rename" }
    else { "other" }
}

// ── records, events and the folded state ──

/// An operation record: `{ id, kind, label, at (ms), selBefore, selAfter, patch }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub at: i64,
    #[serde(rename = "selBefore")]
    pub sel_before: Value,
    #[serde(rename = "selAfter")]
    pub sel_after: Value,
    pub patch: Patch,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `clone(op)`: a copy through JSON, which turns every absent value in the patch into `null`.
fn clone_op(o: &Op) -> Op {
    let mut c = o.clone();
    for (_, (a, b)) in c.patch.set.0.iter_mut() {
        if a.is_none() { *a = Some(Value::Null) }
        if b.is_none() { *b = Some(Value::Null) }
    }
    c
}

/// One entry of the log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Event { Op { op: Op }, Undo, Redo, Goto { at: i64 }, Compact }

/// The name and time of a step folded into the starting point.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Archived { pub label: String, pub at: i64 }

/// The log folded: the starting document, the records on the line that can be walked, and how many are in force.
#[derive(Debug, Clone)]
pub struct State {
    pub base: Doc,
    pub base_label: String,
    pub base_at: i64,
    pub base_sel: Value,
    pub opened: bool,
    pub line: Vec<Op>,
    pub at: usize,
    pub archive: Vec<Archived>,
}

fn start(doc: Doc, selection: Value, at: i64) -> State {
    State { base: doc, base_label: "Opened".to_string(), base_at: at, base_sel: selection, opened: true, line: vec![], at: 0, archive: vec![] }
}

fn reduce(st: &mut State, ev: &Event) -> Result<(), String> {
    match ev {
        Event::Op { op } => { st.line.truncate(st.at); st.line.push(op.clone()); st.at += 1 }
        Event::Undo => { if st.at > 0 { st.at -= 1 } }
        Event::Redo => { if st.at < st.line.len() { st.at += 1 } }
        Event::Goto { at } => { if *at >= 0 && *at as usize <= st.line.len() { st.at = *at as usize } }
        Event::Compact => {
            // the oldest record is folded into the starting point; what it was called is kept for the saved record
            if st.line.is_empty() || st.at < 1 { return Ok(()) }
            let op = st.line.remove(0);
            if !st.opened { st.archive.push(Archived { label: st.base_label.clone(), at: st.base_at }) }
            st.base = apply_patch(&st.base, &op.patch, false, false)?;
            st.base_label = op.label;
            st.base_at = op.at;
            st.base_sel = op.sel_after;
            st.opened = false;
            st.at -= 1;
        }
    }
    Ok(())
}

fn doc_of(st: &State) -> Result<Doc, String> {
    let mut d = st.base.clone();
    for i in 0..st.at { d = apply_patch(&d, &st.line[i].patch, false, false)? }
    Ok(d)
}

/// The log folded over the document it started from: the reference every other path must match.
#[derive(Debug, Clone)]
pub struct Replayed { pub doc: Doc, pub at: usize, pub line: Vec<Op>, pub archive: Vec<Archived>, pub state: State }

pub fn replay(base: &Doc, events: &[Event], selection: Option<Value>, at: Option<i64>) -> Result<Replayed, String> {
    let mut st = start(base.clone(), selection.unwrap_or(Value::Null), at.unwrap_or(0));
    for ev in events { reduce(&mut st, ev)? }
    Ok(Replayed { doc: doc_of(&st)?, at: st.at, line: st.line.clone(), archive: st.archive.clone(), state: st })
}

// ── the history ──

/// One state of the history: the document, the selection to show, the selection the edit started from, its label and time.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StateAt { pub doc: Doc, pub selection: Value, pub before: Value, pub label: String, pub at: i64 }

/// What an undo hands back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Undone { pub doc: Doc, pub selection: Value }

/// A row of the history list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListEntry { pub index: usize, pub label: String, pub at: i64, pub current: bool, pub length: usize, pub features: usize }

/// `{ ops, at }`: the records on the line that can be walked and how many are in force; what is saved to disk.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot { pub ops: Vec<Op>, pub at: usize }

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// An undo history kept as an operation log.
pub struct History {
    max: usize,
    now: Box<dyn FnMut() -> i64>,
    t0: i64,
    start_doc: Doc,
    selection: Value,
    st: State,
    events: Vec<Event>,
    next_id: i64,
    // documents held for speed, by record id (0 is the starting point); anything not held is rebuilt by applying records
    cache: HashMap<i64, Rc<Doc>>,
}

impl History {
    /// `createHistory(doc, selection, limit, clock)`; `limit` 0 or `None` means 300.
    pub fn new(doc: Doc, selection: Value, limit: Option<usize>, mut clock: Box<dyn FnMut() -> i64>) -> History {
        let max = match limit { Some(l) if l > 0 => l, _ => 300 };
        let t0 = clock();
        let mut cache = HashMap::new();
        cache.insert(0, Rc::new(doc.clone()));
        History { max, now: clock, t0, start_doc: doc.clone(), selection: selection.clone(), st: start(doc, selection, t0), events: vec![], next_id: 1, cache }
    }

    fn id_at(&self, k: usize) -> i64 { if k == 0 { 0 } else { self.st.line[k - 1].id } }

    fn push(&mut self, ev: Event) -> Result<(), String> {
        reduce(&mut self.st, &ev)?;
        self.events.push(ev);
        Ok(())
    }

    fn doc_at_index(&mut self, k: usize) -> Result<Rc<Doc>, String> {
        if let Some(h) = self.cache.get(&self.id_at(k)) { return Ok(h.clone()) }
        let mut j = k as i64 - 1;
        let mut d: Option<Rc<Doc>> = None;
        while j >= 0 {
            d = self.cache.get(&self.id_at(j as usize)).cloned();
            if d.is_some() { break }
            j -= 1;
        }
        let mut cur = match d { Some(d) => d, None => { j = 0; Rc::new(self.st.base.clone()) } };
        for i in j as usize..k {
            cur = Rc::new(apply_patch(&cur, &self.st.line[i].patch, false, false)?);
            let id = self.id_at(i + 1);
            self.cache.insert(id, cur.clone());
        }
        Ok(cur)
    }

    fn sel_at(&self, k: usize) -> Value { if k == 0 { self.st.base_sel.clone() } else { self.st.line[k - 1].sel_after.clone() } }

    fn state_at(&mut self, k: usize) -> Result<StateAt, String> {
        let doc = (*self.doc_at_index(k)?).clone();
        Ok(if k == 0 {
            StateAt { doc, selection: self.st.base_sel.clone(), before: Value::Null, label: self.st.base_label.clone(), at: self.st.base_at }
        } else {
            let o = &self.st.line[k - 1];
            StateAt { doc, selection: o.sel_after.clone(), before: o.sel_before.clone(), label: o.label.clone(), at: o.at }
        })
    }

    fn compact(&mut self) -> Result<(), String> {
        while self.st.line.len() + 1 > self.max && self.st.at > 0 {
            let first = self.st.line[0].id;
            let held = self.cache.get(&first).cloned();
            self.push(Event::Compact)?;
            // the folded record's document is the new starting point (kept as the same object when it was held)
            let base = held.unwrap_or_else(|| Rc::new(self.st.base.clone()));
            self.cache.insert(0, base);
            self.cache.remove(&first);
        }
        Ok(())
    }

    /// Records the edit that turned the current document into `next`. `label` defaults to "Edit".
    pub fn commit(&mut self, next: &Doc, sel: Option<Value>, before: Option<Value>, label: Option<&str>) -> Result<(), String> {
        let cur = self.doc_at_index(self.st.at)?;
        let patch = make_patch(&cur, next);
        let orn = |v: Option<Value>| match v { Some(x) if truthy(&x) => x, _ => Value::Null };
        let id = self.next_id;
        self.next_id += 1;
        let op = Op {
            id, kind: kind_of(&patch).to_string(), label: match label { Some(l) if !l.is_empty() => l.to_string(), _ => "Edit".to_string() },
            at: (self.now)(), sel_before: orn(before), sel_after: orn(sel), patch, extra: Map::new(),
        };
        // the records that could have been redone are dropped from the line; their documents are no longer held
        for i in self.st.at..self.st.line.len() { let id = self.st.line[i].id; self.cache.remove(&id); }
        self.push(Event::Op { op })?;
        self.cache.insert(id, Rc::new(next.clone()));
        self.compact()
    }

    pub fn undo(&mut self) -> Result<Option<Undone>, String> {
        if self.st.at == 0 { return Ok(None) }
        let undone_before = self.st.line[self.st.at - 1].sel_before.clone();
        self.push(Event::Undo)?;
        let at = self.st.at;
        let doc = (*self.doc_at_index(at)?).clone();
        let selection = if truthy(&undone_before) { undone_before } else { self.sel_at(at) };
        Ok(Some(Undone { doc, selection }))
    }

    pub fn redo(&mut self) -> Result<Option<StateAt>, String> {
        if self.st.at >= self.st.line.len() { return Ok(None) }
        self.push(Event::Redo)?;
        let at = self.st.at;
        self.state_at(at).map(Some)
    }

    pub fn goto(&mut self, i: i64) -> Result<Option<StateAt>, String> {
        if i < 0 || i as usize > self.st.line.len() { return Ok(None) }
        self.push(Event::Goto { at: i })?;
        let at = self.st.at;
        self.state_at(at).map(Some)
    }

    pub fn can_undo(&self) -> bool { self.st.at > 0 }
    pub fn can_redo(&self) -> bool { self.st.at < self.st.line.len() }
    pub fn current(&mut self) -> Result<StateAt, String> { let at = self.st.at; self.state_at(at) }
    pub fn archive(&self) -> Vec<Archived> { self.st.archive.clone() }

    /// One row per state, the current one marked, with the length and annotation count of each.
    pub fn list(&mut self) -> Result<Vec<ListEntry>, String> {
        let mut out = Vec::new();
        let d0 = self.doc_at_index(0)?;
        out.push(ListEntry { index: 0, label: self.st.base_label.clone(), at: self.st.base_at, current: self.st.at == 0, length: seq_len(&d0), features: feat_len(&d0) });
        for i in 0..self.st.line.len() {
            let d = self.doc_at_index(i + 1)?;
            let op = &self.st.line[i];
            out.push(ListEntry { index: i + 1, label: op.label.clone(), at: op.at, current: self.st.at == i + 1, length: seq_len(&d), features: feat_len(&d) });
        }
        Ok(out)
    }

    /// The log, copied.
    pub fn events(&self) -> Vec<Event> {
        self.events.iter().map(|e| match e { Event::Op { op } => Event::Op { op: clone_op(op) }, o => o.clone() }).collect()
    }
    /// The records on the line that can still be walked, oldest first.
    pub fn ops(&self) -> Vec<Op> { self.st.line.iter().map(clone_op).collect() }
    /// Forgets the documents held for speed; they are rebuilt from the log when asked for.
    pub fn drop_cache(&mut self) {
        self.cache.clear();
        self.cache.insert(0, Rc::new(self.st.base.clone()));
    }
    pub fn snapshot(&self) -> Snapshot { Snapshot { ops: self.ops(), at: self.st.at } }

    /// Puts saved records into an empty history (one that has had no edit).
    pub fn load(&mut self, ops: &Value, at: &Value) -> Result<(), String> {
        if !self.events.is_empty() || !self.st.line.is_empty() { return Err("A saved history can only be loaded before the first edit.".to_string()) }
        let not_saved = || "That is not a saved history.".to_string();
        let Value::Array(list) = ops else { return Err(not_saved()) };
        let Some(at) = as_integer(at) else { return Err(not_saved()) };
        if at < 0 || at as usize > list.len() { return Err(not_saved()) }
        for v in list {
            let op: Op = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
            let id = op.id;
            self.push(Event::Op { op })?;
            self.next_id = self.next_id.max(id + 1);
        }
        self.push(Event::Goto { at })?;
        self.compact()
    }

    /// Rebuilds every step from the log and compares it with what is held; returns the problems found (none when all is well).
    pub fn verify(&mut self) -> Vec<String> {
        let mut problems = Vec::new();
        let r = match replay(&self.start_doc, &self.events, Some(self.selection.clone()), Some(self.t0)) { Ok(r) => r, Err(e) => return vec![e] };
        if r.at != self.st.at { problems.push("the position in the log differs".to_string()) }
        let mut d = r.state.base.clone();
        for i in 0..=self.st.line.len() {
            if i > 0 { d = match apply_patch(&d, &r.state.line[i - 1].patch, false, false) { Ok(x) => x, Err(e) => { problems.push(e); return problems } } }
            let held = self.cache.get(&self.id_at(i));
            if let Some(h) = held { if !deep_equal_doc(h, &d) { problems.push(format!("step {i} does not match the log")) } }
            // a record undone and redone must give back the same document
            if i > 0 {
                let patch = &r.state.line[i - 1].patch;
                let ok = apply_patch(&d, patch, true, false).and_then(|back| apply_patch(&back, patch, false, false)).map(|again| deep_equal_doc(&again, &d));
                if ok != Ok(true) { problems.push(format!("step {i} does not undo cleanly")) }
            }
        }
        problems
    }
}

fn seq_len(d: &Doc) -> usize { match d.get("seq") { Some(Value::String(s)) if !s.is_empty() => u16_len(s), _ => 0 } }
fn feat_len(d: &Doc) -> usize { match d.get("features") { Some(Value::Array(a)) => a.len(), _ => 0 } }

fn as_integer(v: &Value) -> Option<i64> {
    match v { Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|x| x.fract() == 0.0 && x.abs() < 9e15).map(|x| x as i64)), _ => None }
}

/// A history from saved records `{ ops, at }` and the document as it is NOW (the document at position `at`): the starting
/// point is found by walking the records backwards, and every record is checked to fit in both directions. Errors with
/// "The saved history does not fit this document." when it does not, so a file changed in another program never gets a
/// history that belongs to something else.
pub fn restore(current: &Doc, saved: &Value, selection: Value, limit: Option<usize>, clock: Box<dyn FnMut() -> i64>) -> Result<History, String> {
    let not_saved = || "That is not a saved history.".to_string();
    let (ops_v, at_v) = (saved.get("ops"), saved.get("at"));
    let Some(Value::Array(ops_list)) = ops_v else { return Err(not_saved()) };
    let Some(at) = at_v.and_then(as_integer) else { return Err(not_saved()) };
    if at < 0 || at as usize > ops_list.len() { return Err(not_saved()) }
    let at = at as usize;
    let fail = || "The saved history does not fit this document.".to_string();
    // The file read back is the sequence as saved, and a Save adds header facts the edited copy in memory never had. Those
    // are not part of what the steps changed, so the match is on everything but the header.
    let no_header = |d: &Doc| { let mut c = d.clone(); c.shift_remove("meta"); c };
    let same = |a: &Doc, b: &Doc| deep_equal_doc(&no_header(a), &no_header(b));
    let ops: Vec<Op> = ops_list.iter().map(|v| serde_json::from_value::<Op>(v.clone())).collect::<Result<_, _>>().map_err(|_| fail())?;
    let mut base = current.clone();
    let mut fixed: Vec<Op> = ops.clone();
    for i in (0..at).rev() { base = apply_patch(&base, &ops[i].patch, true, true).map_err(|_| fail())? }
    // forwards over the whole line: the records after `at` (still to be redone) must fit too, and the way back must land on `current`
    let mut d = base.clone();
    for i in 0..ops.len() {
        let next = apply_patch(&d, &ops[i].patch, false, true).map_err(|_| fail())?;
        // a record that changed the header is written against the header as it is here, so every later check is a plain one
        if ops[i].patch.set.has("meta") {
            fixed[i] = clone_op(&ops[i]);
            fixed[i].patch.set.put("meta", (d.get("meta").cloned(), next.get("meta").cloned()));
        }
        d = next;
        if i + 1 == at && !same(&d, current) { return Err(fail()) }
    }
    if at == 0 && !same(&base, current) { return Err(fail()) }
    let mut h = History::new(base, selection, limit, clock);
    let fixed_v = serde_json::to_value(&fixed).map_err(|e| e.to_string())?;
    h.load(&fixed_v, &Value::from(at as i64))?;
    Ok(h)
}
