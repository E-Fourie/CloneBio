//! A sequence's identity as the files carry it. Port of `main:app/js/core/docid.js`.
//!
//! `/clonebio_id` (and `/clonebio_parent`, the sequence it was copied from) travel on the source feature of GenBank, EMBL and DDBJ
//! files, and as a comment line plus an attribute in GFF3. Pure: documents in, documents out.

use crate::formats::{Doc, HistoryItem};
use crate::ids;
use serde::Serialize;

pub const ID_KEY: &str = "clonebio_id";
pub const PARENT_KEY: &str = "clonebio_parent";
const CARRIERS: [&str; 5] = ["gbk", "gp", "embl", "ddbj", "gff3"];

/// What `read` finds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Identity {
    pub id: Option<String>,
    pub parent: Option<String>,
    /// The file has an identifier that is not one.
    pub unreadable: bool,
}

/// The identifier (lower case) and the parent's, or `None`; `unreadable` when the file has an identifier that is not one.
pub fn read(doc: &Doc) -> Identity {
    let Some(src) = doc.meta.source.as_ref() else { return Identity { id: None, parent: None, unreadable: false } };
    let first = |k: &str| src.qualifiers.get(k).and_then(|v| v.first()).cloned();
    let (raw_id, raw_parent) = (first(ID_KEY), first(PARENT_KEY));
    let id = raw_id.as_deref().and_then(ids::normalise);
    let parent = raw_parent.as_deref().and_then(ids::normalise);
    Identity { unreadable: raw_id.is_some() && id.is_none(), id, parent }
}

/// What `stamp` adds.
#[derive(Debug, Clone, Default)]
pub struct StampOpts {
    pub id: Option<String>,
    pub parent: Option<String>,
    pub history: Vec<HistoryItem>,
}

/// A copy of the document that carries the identifier (and parent) and any new history lines; the live document is never changed.
/// A source feature is made when there is none.
pub fn stamp(doc: &Doc, o: &StampOpts) -> Doc {
    let mut out = doc.clone();
    let mut src = out.meta.source.take().unwrap_or_default();
    if let Some(id) = o.id.as_deref().filter(|s| !s.is_empty()) { src.qualifiers.set(ID_KEY, vec![id.to_string()]) }
    if let Some(p) = o.parent.as_deref().filter(|s| !s.is_empty()) { src.qualifiers.set(PARENT_KEY, vec![p.to_string()]) }
    out.meta.source = Some(src);
    if !o.history.is_empty() {
        let mut h = out.meta.history.take().unwrap_or_default();
        h.extend(o.history.iter().cloned());
        out.meta.history = Some(h);
    }
    out
}

/// Does this file format keep an identifier? (FASTA and plain text do not: they stay plain.)
pub fn carried_by(format_id: &str) -> bool { CARRIERS.contains(&format_id) }
/// Two identifiers are the same sequence (compared in lower case).
pub fn same(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) { (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => a.to_lowercase() == b.to_lowercase(), _ => false }
}
