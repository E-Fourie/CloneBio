//! What to do when a file about to be saved carries the same identifier as another file (a copy made in the file manager). Neither
//! file is changed, renamed or removed by this: the person is asked only when nothing says which one is the original, and a copy that
//! is saved then gets an identifier of its own (see `clonebio_store::identity` for the rules). Port of `main:electron/identity-host.js`.

use crate::folders::IdIndex;
use crate::fsutil::{basename, real, resolve};
use clonebio_store::identity;
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    /// `keep`, `new` or `cancel`.
    pub decision: &'static str,
    pub copy_attachments: bool,
    pub others: Vec<String>,
}
fn done(decision: &'static str, copy: bool, others: Vec<String>) -> Check { Check { decision, copy_attachments: copy, others } }

pub struct IdentityHost<'a> {
    pub folders: &'a dyn IdIndex,
    /// `(message, detail, buttons) -> index of the button pressed`
    pub ask: &'a dyn Fn(&str, &str, &[&str]) -> usize,
    /// Where a sequence with notes was last seen: `(root_id, rel)`.
    pub anchor_of: Option<&'a dyn Fn(&str) -> Option<(String, String)>>,
    pub has_records: Option<&'a dyn Fn(&str) -> bool>,
}

impl IdentityHost<'_> {
    pub fn check(&self, path: Option<&Path>, id: Option<&str>) -> Check {
        let (Some(file), Some(id)) = (path.filter(|p| !p.as_os_str().is_empty()), id.filter(|i| !i.is_empty())) else { return done("keep", false, vec![]) };
        let me = real(&resolve(file));
        let all = self.folders.entries_with_id(id);
        let others: Vec<_> = all.iter().filter(|x| x.real != me).collect();
        if others.is_empty() { return done("keep", false, vec![]) }
        // a file nothing has listed yet came after the ones that are
        let self_ft = all.iter().find(|x| x.real == me).map(|x| (Some((x.root_id.clone(), x.rel.clone())), x.ft)).unwrap_or((None, 9007199254740991.0));
        let key_of = |a: &Option<(String, String)>, real_: &Path| match a { Some((r, rel)) => format!("{r}:{rel}"), None => format!("file:{}", real_.display()) };
        let mut entries = vec![json!({ "key": key_of(&self_ft.0, &me), "ft": self_ft.1, "i": 0 })];
        for (n, x) in others.iter().enumerate() { entries.push(json!({ "key": format!("{}:{}", x.root_id, x.rel), "ft": x.ft, "i": n + 1 })); }
        let anchor = self.anchor_of.and_then(|f| f(id)).map(|(r, rel)| json!({ "key": format!("{r}:{rel}") }));
        let r = identity::resolve_duplicates(&entries, anchor.as_ref());
        let names: Vec<String> = others.iter().map(|x| basename(&x.real)).collect();
        let name = basename(&me);
        let quoted = if names.len() == 1 { format!("\"{}\"", names[0]) } else { format!("{} other files", names.len()) };
        if r.status == "resolved" && r.original.as_ref().is_some_and(|o| o["i"] == 0) { return done("keep", false, names) }
        if r.status == "resolved" {
            let with_records = self.has_records.is_some_and(|f| f(id));
            let mut buttons = vec!["Cancel", "Save with a new identifier"];
            if with_records { buttons.push("Save with a new identifier and copy the attachments") }
            let i = (self.ask)(
                &format!("\"{name}\" has the same identifier as {quoted}."),
                &format!("It looks like a copy. If you go on, it gets an identifier of its own and the two files stay separate; notes and attachments stay with the original{}. Nothing in either file has been changed so far.", if with_records { ", unless you choose to copy them" } else { "" }),
                &buttons,
            );
            return if i == 1 || i == 2 { done("new", i == 2, names) } else { done("cancel", false, names) };
        }
        let i = (self.ask)(
            &format!("\"{name}\" and {quoted} carry the same identifier. Which is the original?"),
            "Nothing says which was made first. Nothing in either file has been changed. If this one is a copy, it gets an identifier of its own when it is saved.",
            &["Cancel", "This one is the original", "This one is a copy"],
        );
        match i { 1 => done("keep", false, names), 2 => done("new", false, names), _ => done("cancel", false, names) }
    }
}
