//! The named lists of enzymes the Cut sites view can show: the built-in ones, and lists people make themselves.
//! Port of `main:app/js/core/enzymelists.js`, plus the "Common Lab Set" table from `main:app/js/data/enzyme-sets.js`.

use crate::enzymes;
use crate::gel::split_tokens;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// `[value, label]` for each built-in list. A list is always chosen: untick lists in Settings to hide them.
pub const BUILTIN: [(&str, &str); 6] = [
    ("unique6", "Unique cutters, 6+ bp sites"),
    ("unique", "All unique cutters"),
    ("dual", "Unique and dual cutters"),
    ("preset", "Common Lab Set"),
    ("gg", "Golden Gate enzymes"),
    ("neb", "NEB enzymes"),
];

/// The Type IIS enzymes used for Golden Gate assembly, under every name they are sold by.
pub const GG: [&str; 13] = ["BsaI", "Eco31I", "BsmBI", "Esp3I", "BbsI", "BpiI", "SapI", "BspQI", "LguI", "PciSI", "PaqCI", "AarI", "BtgZI"];

/// What reading a typed list found: the recognised enzyme names (in order, no repeats) and the words that are not enzymes.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Parsed { pub names: Vec<String>, pub unknown: Vec<String> }

fn lookup() -> &'static HashMap<String, String> {
    static L: OnceLock<HashMap<String, String>> = OnceLock::new();
    L.get_or_init(|| enzymes::catalog().iter().map(|e| (e.name.to_lowercase(), e.name.clone())).collect())
}

/// Reads a typed list ("EcoRI, BamHI HindIII") into recognised enzyme names (in order, no repeats) and the words that
/// are not enzymes in the catalogue. Words are split on white space, commas, semicolons and plus signs; case is ignored.
pub fn parse(text: Option<&str>) -> Parsed {
    let (mut names, mut unknown) = (Vec::<String>::new(), Vec::<String>::new());
    for tok in split_tokens(text.unwrap_or(""), &[',', ';', '+']) {
        match lookup().get(&tok.to_lowercase()) {
            Some(n) => if !names.contains(n) { names.push(n.clone()) },
            None => if !unknown.contains(&tok) { unknown.push(tok) },
        }
    }
    Parsed { names, unknown }
}

/// One of the person's own lists: its id and its name.
#[derive(Debug, Clone, Deserialize)]
pub struct CustomList { pub id: String, pub name: String }

/// The lists offered in a dropdown, as `(value, label)`: the built-in ones that are not switched off, then the person's own.
pub fn options(hidden: &[String], custom: &[CustomList]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = BUILTIN.iter().filter(|(v, _)| !hidden.iter().any(|h| h == v)).map(|(v, l)| (v.to_string(), l.to_string())).collect();
    out.extend(custom.iter().map(|l| (format!("list:{}", l.id), format!("{} (mine)", l.name))));
    out
}

/// A named set of enzymes from `main:app/js/data/enzyme-sets.js` (the "Common Lab Set").
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EnzymeSet { pub id: String, pub name: String, pub enzymes: Vec<String> }

/// The built-in enzyme sets (`data/enzyme-sets.json`).
pub fn enzyme_sets() -> &'static [EnzymeSet] {
    static S: OnceLock<Vec<EnzymeSet>> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("../data/enzyme-sets.json")).expect("enzyme-sets.json is valid"))
}
