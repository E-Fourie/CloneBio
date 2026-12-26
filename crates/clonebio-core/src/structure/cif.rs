//! mmCIF / PDBx, read from the CIF 1.1 syntax (IUCr) and the PDBx/mmCIF dictionary's category names.
//! A small tokenizer (single and double quotes, `;` text blocks, `loop_`, comments) feeds a table per category; the structure is then
//! built from `_atom_site`, `_struct_conf`, `_struct_sheet_range`/`_struct_sheet_order`, `_entity_poly`, `_entity_poly_seq`,
//! `_struct`, `_entry`, `_exptl` and `_refine`/`_reflns`. Chains and residue numbers are the author's (`auth_*`) as in a PDB file, falling back to `label_*`.
use super::model::*;
use std::collections::HashMap;

#[derive(Default, Debug)]
pub struct Table { pub cols: Vec<String>, pub data: Vec<String>, pub nrows: usize }

impl Table {
    pub fn col(&self, name: &str) -> Option<usize> { self.cols.iter().position(|c| c == name) }
    pub fn get(&self, row: usize, name: &str) -> Option<&str> {
        let c = self.col(name)?;
        let v = self.data.get(row * self.cols.len() + c)?.as_str();
        if v == "." || v == "?" { None } else { Some(v) }
    }
}

/// Splits the text into tokens: (text, was_quoted_or_block). Comments and blank lines vanish.
fn tokens(text: &str) -> Vec<(String, bool)> {
    let mut out = vec![];
    let b = text.as_bytes();
    let mut i = 0;
    let n = b.len();
    let mut line_start = true;
    while i < n {
        let c = b[i];
        if c == b'\n' { line_start = true; i += 1; continue }
        if c == b' ' || c == b'\t' || c == b'\r' { i += 1; continue }
        if c == b'#' { while i < n && b[i] != b'\n' { i += 1 } continue }
        if c == b';' && line_start {
            // text block: until a line that starts with ';'
            let mut j = i + 1;
            let mut s = String::new();
            loop {
                let eol = text[j..].find('\n').map(|k| j + k).unwrap_or(n);
                s.push_str(&text[j..eol]);
                if eol >= n { j = n; break }
                if b.get(eol + 1) == Some(&b';') { j = eol + 2; break }
                s.push('\n');
                j = eol + 1;
            }
            out.push((s, true));
            i = j;
            line_start = false;
            continue
        }
        line_start = false;
        if c == b'\'' || c == b'"' {
            // a quote closes only when followed by whitespace
            let mut j = i + 1;
            while j < n {
                if b[j] == c && (j + 1 >= n || matches!(b[j + 1], b' ' | b'\t' | b'\r' | b'\n')) { break }
                if b[j] == b'\n' { break }
                j += 1;
            }
            out.push((text[i + 1..j.min(n)].to_string(), true));
            i = (j + 1).min(n);
            continue
        }
        let mut j = i;
        while j < n && !matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') { j += 1 }
        out.push((text[i..j].to_string(), false));
        i = j;
    }
    out
}

/// Parses the first data block with atoms: category (`_atom_site`) -> table.
pub fn tables(text: &str) -> HashMap<String, Table> {
    let toks = tokens(text);
    let mut out: HashMap<String, Table> = HashMap::new();
    let mut i = 0;
    let mut seen_block = false;
    while i < toks.len() {
        let (t, q) = (&toks[i].0, toks[i].1);
        if !q && is_data_tag(t) {
            if seen_block && out.contains_key("_atom_site") { break }
            seen_block = true; i += 1; continue
        }
        if !q && t.eq_ignore_ascii_case("loop_") {
            i += 1;
            let mut names: Vec<String> = vec![];
            while i < toks.len() && !toks[i].1 && toks[i].0.starts_with('_') { names.push(toks[i].0.clone()); i += 1 }
            if names.is_empty() { continue }
            let cat = names[0].split('.').next().unwrap_or("").to_string();
            let cols: Vec<String> = names.iter().map(|n| n.split_once('.').map(|x| x.1).unwrap_or(n).to_string()).collect();
            let mut tb = Table { cols, ..Default::default() };
            while i < toks.len() {
                let (v, vq) = (&toks[i].0, toks[i].1);
                if !vq && (v.starts_with('_') || v.eq_ignore_ascii_case("loop_") || is_data_tag(v)) { break }
                tb.data.push(v.clone());
                i += 1;
            }
            let nc = tb.cols.len();
            tb.nrows = tb.data.len() / nc;
            tb.data.truncate(tb.nrows * nc);
            out.insert(cat, tb);
            continue
        }
        if !q && t.starts_with('_') {
            if let Some((cat, item)) = t.split_once('.') {
                let val = toks.get(i + 1).map(|x| x.0.clone()).unwrap_or_default();
                let tb = out.entry(cat.to_string()).or_insert_with(|| Table { nrows: 1, ..Default::default() });
                if tb.nrows == 1 && tb.data.len() == tb.cols.len() { tb.cols.push(item.to_string()); tb.data.push(val); }
                i += 2; continue
            }
        }
        i += 1;
    }
    out
}

fn fnum(t: &Table, r: usize, k: &str) -> Option<f64> { t.get(r, k).and_then(|v| v.split('(').next().and_then(|x| x.parse().ok())) }
fn icode(t: &Table, r: usize, k: &str) -> char { t.get(r, k).and_then(|v| v.chars().next()).unwrap_or(' ') }

pub fn parse(text: &str) -> Result<Structure, String> {
    let t = tables(text);
    let Some(a) = t.get("_atom_site") else { return Err("This mmCIF file has no _atom_site table (no atoms).".into()) };
    if a.nrows == 0 { return Err("This mmCIF file has no atoms.".into()) }
    let mut s = Structure { source: "mmCIF file".into(), ..Default::default() };
    if let Some(e) = t.get("_entry") { if let Some(id) = e.get(0, "id") { s.id = id.to_string() } }
    if let Some(e) = t.get("_struct") { if let Some(x) = e.get(0, "title") { s.title = x.split_whitespace().collect::<Vec<_>>().join(" ") } }
    if let Some(e) = t.get("_exptl") { if let Some(x) = e.get(0, "method") { s.method = x.to_string() } }
    if let Some(e) = t.get("_refine") { s.resolution = e.get(0, "ls_d_res_high").and_then(|v| v.parse().ok()) }
    if s.resolution.is_none() { if let Some(e) = t.get("_reflns") { s.resolution = e.get(0, "d_resolution_high").and_then(|v| v.parse().ok()) } }
    let model_col = a.col("pdbx_PDB_model_num");
    let mut cur_model: Option<String> = None;
    let mut cur: Vec<Atom> = vec![];
    for r in 0..a.nrows {
        let (Some(x), Some(y), Some(z)) = (fnum(a, r, "Cartn_x"), fnum(a, r, "Cartn_y"), fnum(a, r, "Cartn_z")) else { continue };
        if let Some(mc) = model_col {
            let m = a.data[r * a.cols.len() + mc].clone();
            if cur_model.as_deref() != Some(m.as_str()) { if cur_model.is_some() && !cur.is_empty() { s.models.push(std::mem::take(&mut cur)) } cur_model = Some(m); }
        }
        let name = a.get(r, "auth_atom_id").or_else(|| a.get(r, "label_atom_id")).unwrap_or("").trim_matches('"').to_string();
        let res_name = a.get(r, "auth_comp_id").or_else(|| a.get(r, "label_comp_id")).unwrap_or("").to_string();
        let chain = a.get(r, "auth_asym_id").or_else(|| a.get(r, "label_asym_id")).unwrap_or("").to_string();
        let res_seq = a.get(r, "auth_seq_id").or_else(|| a.get(r, "label_seq_id")).and_then(|v| v.parse().ok()).unwrap_or(0);
        let element = a.get(r, "type_symbol").map(|e| e.to_ascii_uppercase()).unwrap_or_else(|| guess_element(&format!(" {name}"), false));
        cur.push(Atom {
            serial: a.get(r, "id").and_then(|v| v.parse().ok()).unwrap_or(cur.len() as i32 + 1), name, alt: a.get(r, "label_alt_id").and_then(|v| v.chars().next()).unwrap_or(' '),
            res_name, chain, res_seq, icode: icode(a, r, "pdbx_PDB_ins_code"), pos: [x, y, z], occ: fnum(a, r, "occupancy").unwrap_or(1.0) as f32,
            bfac: fnum(a, r, "B_iso_or_equiv").unwrap_or(0.0) as f32, element, hetero: a.get(r, "group_PDB") == Some("HETATM"),
        });
    }
    if !cur.is_empty() { s.models.push(cur) }
    if s.models.is_empty() { return Err("This mmCIF file has no readable atoms.".into()) }
    if let Some(c) = t.get("_struct_conf") {
        for r in 0..c.nrows {
            if c.get(r, "conf_type_id").is_some_and(|x| !x.starts_with("HELX")) { continue }
            let g = |k1: &str, k2: &str| c.get(r, k1).or_else(|| c.get(r, k2)).map(|x| x.to_string());
            let (Some(a1), Some(b1)) = (g("beg_auth_seq_id", "beg_label_seq_id"), g("end_auth_seq_id", "end_label_seq_id")) else { continue };
            let (Ok(a1), Ok(b1)) = (a1.parse::<i32>(), b1.parse::<i32>()) else { continue };
            s.helices.push(HelixRec {
                id: c.get(r, "id").unwrap_or("").into(), chain: g("beg_auth_asym_id", "beg_label_asym_id").unwrap_or_default(), start: (a1, icode(c, r, "pdbx_beg_PDB_ins_code")),
                end_chain: g("end_auth_asym_id", "end_label_asym_id").unwrap_or_default(), end: (b1, icode(c, r, "pdbx_end_PDB_ins_code")),
                class: c.get(r, "pdbx_PDB_helix_class").and_then(|v| v.parse().ok()).unwrap_or(1),
            });
        }
    }
    if let Some(c) = t.get("_struct_sheet_range") {
        // sense of each strand from struct_sheet_order: (sheet, range_id_2) -> sense
        let mut sense: HashMap<(String, String), i32> = HashMap::new();
        if let Some(o) = t.get("_struct_sheet_order") {
            for r in 0..o.nrows {
                let v = match o.get(r, "sense") { Some("parallel") => 1, Some("anti-parallel") => -1, _ => 0 };
                sense.insert((o.get(r, "sheet_id").unwrap_or("").into(), o.get(r, "range_id_2").unwrap_or("").into()), v);
            }
        }
        for r in 0..c.nrows {
            let g = |k1: &str, k2: &str| c.get(r, k1).or_else(|| c.get(r, k2)).map(|x| x.to_string());
            let (Some(a1), Some(b1)) = (g("beg_auth_seq_id", "beg_label_seq_id"), g("end_auth_seq_id", "end_label_seq_id")) else { continue };
            let (Ok(a1), Ok(b1)) = (a1.parse::<i32>(), b1.parse::<i32>()) else { continue };
            let sheet = c.get(r, "sheet_id").unwrap_or("").to_string();
            let id = c.get(r, "id").unwrap_or("").to_string();
            s.sheets.push(SheetRec {
                strand: id.parse().unwrap_or(0), sense: sense.get(&(sheet.clone(), id)).copied().unwrap_or(0), sheet,
                chain: g("beg_auth_asym_id", "beg_label_asym_id").unwrap_or_default(), start: (a1, icode(c, r, "pdbx_beg_PDB_ins_code")),
                end_chain: g("end_auth_asym_id", "end_label_asym_id").unwrap_or_default(), end: (b1, icode(c, r, "pdbx_end_PDB_ins_code")),
            });
        }
    }
    if let Some(e) = t.get("_entity_poly") {
        for r in 0..e.nrows {
            let seq: String = e.get(r, "pdbx_seq_one_letter_code_can").unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
            let chains: Vec<String> = e.get(r, "pdbx_strand_id").unwrap_or("").split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
            s.entities.push(Entity { id: e.get(r, "entity_id").unwrap_or("").into(), kind: e.get(r, "type").unwrap_or("").into(), seq, chains });
        }
    }
    if let Some(p) = t.get("_entity_poly_seq") {
        for e in &s.entities.clone() {
            let names: Vec<String> = (0..p.nrows).filter(|&r| p.get(r, "entity_id") == Some(e.id.as_str())).filter_map(|r| p.get(r, "mon_id").map(|x| x.to_string())).collect();
            // hetero rows (alternative monomers) repeat a number; keep the first of each
            let mut seen: Vec<String> = vec![];
            let mut uniq: Vec<String> = vec![];
            for r in (0..p.nrows).filter(|&r| p.get(r, "entity_id") == Some(e.id.as_str())) {
                let num = p.get(r, "num").unwrap_or("").to_string();
                if !seen.contains(&num) { seen.push(num); uniq.push(p.get(r, "mon_id").unwrap_or("").to_string()) }
            }
            let _ = names;
            for c in &e.chains { s.seqres.push((c.clone(), uniq.clone())) }
        }
    }
    Ok(s)
}

/// True for a `data_` block name (any case). Compares bytes: a token may hold multi-byte text, which a `[..5]` slice would split.
fn is_data_tag(t: &str) -> bool { t.len() >= 5 && t.as_bytes()[..5].eq_ignore_ascii_case(b"data_") }
