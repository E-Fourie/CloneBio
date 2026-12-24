//! The PDB file format, read from the wwPDB's Format Description v3.3 (fixed columns, 1-based in the spec, written 0-based here).
//! Reads ATOM/HETATM (altlocs, insertion codes, occupancy, B-factor, element), MODEL/ENDMDL, HELIX, SHEET, SEQRES, CONECT,
//! HEADER/TITLE/EXPDTA/REMARK 2, and writes a structure back out with the same records (header, SEQRES, HELIX, SHEET, atoms, CONECT, models).
use super::model::*;

/// Characters `a..b` (0-based, half-open) of a line, empty past the end.
fn cols(l: &str, a: usize, b: usize) -> &str {
    let n = l.len();
    if a >= n { return "" }
    let mut hi = b.min(n);
    while hi > a && !l.is_char_boundary(hi) { hi -= 1 }
    let mut lo = a;
    while lo < hi && !l.is_char_boundary(lo) { lo += 1 }
    if lo >= hi { return "" }
    &l[lo..hi]
}
fn ch(l: &str, i: usize) -> char { cols(l, i, i + 1).chars().next().unwrap_or(' ') }
fn int(l: &str, a: usize, b: usize) -> Option<i32> { cols(l, a, b).trim().parse().ok() }
fn num(l: &str, a: usize, b: usize) -> Option<f64> { cols(l, a, b).trim().parse().ok() }

pub fn parse(text: &str) -> Result<Structure, String> {
    let mut s = Structure { source: "PDB file".into(), ..Default::default() };
    let mut cur: Vec<Atom> = vec![];
    let mut in_model = false;
    let mut title = String::new();
    let mut strands: Vec<SheetRec> = vec![];
    for l in text.lines() {
        let rec = cols(l, 0, 6);
        match rec {
            "ATOM  " | "HETATM" => {
                let (Some(x), Some(y), Some(z)) = (num(l, 30, 38), num(l, 38, 46), num(l, 46, 54)) else { return Err(format!("Atom line with unreadable coordinates: {}", l.trim_end())) };
                let hetero = rec == "HETATM";
                let raw_name = cols(l, 12, 16);
                let el = cols(l, 76, 78).trim();
                let element = if el.is_empty() { guess_element(raw_name, hetero) } else { el.to_ascii_uppercase() };
                cur.push(Atom {
                    serial: int(l, 6, 11).unwrap_or(cur.len() as i32 + 1), name: raw_name.trim().to_string(), alt: ch(l, 16), res_name: cols(l, 17, 20).trim().to_string(),
                    chain: cols(l, 21, 22).trim().to_string(), res_seq: int(l, 22, 26).unwrap_or(0), icode: ch(l, 26), pos: [x, y, z],
                    occ: num(l, 54, 60).unwrap_or(1.0) as f32, bfac: num(l, 60, 66).unwrap_or(0.0) as f32, element, hetero,
                });
            }
            "MODEL " => { if in_model && !cur.is_empty() { s.models.push(std::mem::take(&mut cur)) } in_model = true; }
            "ENDMDL" => { s.models.push(std::mem::take(&mut cur)); in_model = false; }
            "HEADER" => { let id = cols(l, 62, 66).trim(); if !id.is_empty() { s.id = id.to_string() } }
            "TITLE " => { let t = cols(l, 10, 80).trim(); if !t.is_empty() { if !title.is_empty() { title.push(' ') } title.push_str(t) } }
            "EXPDTA" => { if s.method.is_empty() { s.method = cols(l, 10, 79).trim().to_string() } }
            "REMARK" => {
                if int(l, 7, 10) == Some(2) { if let Some(r) = cols(l, 10, 80).trim().strip_prefix("RESOLUTION.") { s.resolution = r.split_whitespace().next().and_then(|t| t.parse().ok()) } }
            }
            "HELIX " => {
                if let (Some(a), Some(b)) = (int(l, 21, 25), int(l, 33, 37)) {
                    s.helices.push(HelixRec { id: cols(l, 11, 14).trim().to_string(), chain: cols(l, 19, 20).trim().to_string(), start: (a, ch(l, 25)), end_chain: cols(l, 31, 32).trim().to_string(), end: (b, ch(l, 37)), class: int(l, 38, 40).unwrap_or(1) });
                }
            }
            "SHEET " => {
                if let (Some(a), Some(b)) = (int(l, 22, 26), int(l, 33, 37)) {
                    strands.push(SheetRec { sheet: cols(l, 11, 14).trim().to_string(), strand: int(l, 7, 10).unwrap_or(0), chain: cols(l, 21, 22).trim().to_string(), start: (a, ch(l, 26)), end_chain: cols(l, 32, 33).trim().to_string(), end: (b, ch(l, 37)), sense: int(l, 38, 40).unwrap_or(0) });
                }
            }
            "SEQRES" => {
                let chain = cols(l, 11, 12).trim().to_string();
                let names: Vec<String> = cols(l, 19, 70).split_whitespace().map(|x| x.to_string()).collect();
                match s.seqres.iter_mut().find(|(c, _)| *c == chain) { Some((_, v)) => v.extend(names), None => s.seqres.push((chain, names)) }
            }
            "CONECT" => {
                if let Some(a) = int(l, 6, 11) { for k in 0..4 { if let Some(b) = int(l, 11 + 5 * k, 16 + 5 * k) { s.conect.push((a, b)) } } }
            }
            _ => {}
        }
    }
    if !cur.is_empty() { s.models.push(cur) }
    if s.models.is_empty() { return Err("This PDB file has no ATOM or HETATM lines.".into()) }
    s.title = title;
    s.sheets = strands;
    // entities from SEQRES: chains with identical residue lists share one
    for (chain, names) in &s.seqres {
        let seq: String = names.iter().map(|n| one_letter(n).unwrap_or('X')).collect();
        match s.entities.iter_mut().find(|e| e.seq == seq) {
            Some(e) => e.chains.push(chain.clone()),
            None => { let id = (s.entities.len() + 1).to_string(); s.entities.push(Entity { id, kind: "polymer".into(), seq, chains: vec![chain.clone()] }) }
        }
    }
    Ok(s)
}

/// The header records of a PDB file (wwPDB format description v3.3): HEADER, TITLE, EXPDTA, REMARK 2, SEQRES, HELIX and SHEET.
/// What the reader has (id, title, method, resolution, SEQRES, secondary structure) is written back; HELIX and SHEET need the
/// residue names, which are looked up in the atoms.
fn header_records(s: &Structure) -> String {
    let mut out = String::new();
    if !s.id.is_empty() || !s.title.is_empty() { out.push_str(&format!("HEADER    {:<40}{:<9}   {:<4}\n", "", "", s.id)) }
    // the reader joins continuation lines with a blank, so lines break between words (a word longer than a line is cut)
    let mut lines: Vec<String> = vec![];
    for w in s.title.split_whitespace() {
        let w: Vec<char> = w.chars().collect();
        for piece in w.chunks(70) {
            let piece: String = piece.iter().collect();
            match lines.last_mut() {
                Some(l) if l.chars().count() + 1 + piece.chars().count() <= 70 => { l.push(' '); l.push_str(&piece) }
                _ => lines.push(piece),
            }
        }
    }
    for (i, line) in lines.iter().enumerate() { out.push_str(&if i == 0 { format!("TITLE     {line}\n") } else { format!("TITLE   {:>2} {line}\n", i + 1) }) }
    if !s.method.is_empty() { out.push_str(&format!("EXPDTA    {}\n", s.method)) }
    if let Some(r) = s.resolution { out.push_str(&format!("REMARK   2 RESOLUTION. {r:.2} ANGSTROMS.\n")) }
    for (chain, names) in &s.seqres {
        for (k, c) in names.chunks(13).enumerate() {
            out.push_str(&format!("SEQRES {:>3} {:>1} {:>4}  {}\n", k + 1, chain, names.len(), c.iter().map(|n| format!("{n:>3}")).collect::<Vec<_>>().join(" ")));
        }
    }
    let name_at = |chain: &str, seq: i32, ic: char| -> String { s.atoms().iter().find(|a| a.chain == chain && a.res_seq == seq && a.icode == ic).map(|a| a.res_name.clone()).unwrap_or_else(|| "UNK".into()) };
    for (i, h) in s.helices.iter().enumerate() {
        out.push_str(&format!("HELIX  {:>3} {:>3} {:>3} {:>1} {:>4}{} {:>3} {:>1} {:>4}{}{:>2}\n", i + 1, h.id, name_at(&h.chain, h.start.0, h.start.1), h.chain, h.start.0, h.start.1, name_at(&h.end_chain, h.end.0, h.end.1), h.end_chain, h.end.0, h.end.1, h.class));
    }
    for r in &s.sheets {
        let n = s.sheets.iter().filter(|x| x.sheet == r.sheet).count();
        out.push_str(&format!("SHEET  {:>3} {:>3}{:>2} {:>3} {:>1}{:>4}{} {:>3} {:>1}{:>4}{}{:>2}\n", r.strand, r.sheet, n, name_at(&r.chain, r.start.0, r.start.1), r.chain, r.start.0, r.start.1, name_at(&r.end_chain, r.end.0, r.end.1), r.end_chain, r.end.0, r.end.1, r.sense));
    }
    out
}

/// ATOM/HETATM lines of one model, atoms numbered from 1 (a TER line takes a number between chains). The map is the old serial to the new.
fn atom_records(s: &Structure, model: usize) -> (String, std::collections::HashMap<i32, i32>) {
    let mut out = String::new();
    let mut map = std::collections::HashMap::new();
    let atoms = s.models.get(model).map(|m| m.as_slice()).unwrap_or(&[]);
    let mut prev_chain: Option<&str> = None;
    let mut n = 0;
    for a in atoms {
        if let Some(p) = prev_chain { if p != a.chain && !a.hetero { n += 1; out.push_str(&format!("TER   {:>5}\n", n)); } }
        prev_chain = Some(&a.chain);
        n += 1;
        map.entry(a.serial).or_insert(n);
        let nm = if a.name.len() >= 4 || a.element.len() == 2 { format!("{:<4}", a.name) } else { format!(" {:<3}", a.name) };
        out.push_str(&format!("{:<6}{:>5} {}{}{:>3} {}{:>4}{}   {:>8.3}{:>8.3}{:>8.3}{:>6.2}{:>6.2}          {:>2}\n",
            if a.hetero { "HETATM" } else { "ATOM" }, n.min(99999), nm, a.alt, a.res_name, a.chain, a.res_seq, a.icode, a.pos[0], a.pos[1], a.pos[2], a.occ, a.bfac, a.element));
    }
    (out, map)
}

/// CONECT lines (each atom with up to four bonded atoms per line), numbers mapped to the new serials.
fn conect_records(s: &Structure, map: &std::collections::HashMap<i32, i32>) -> String {
    let mut order: Vec<i32> = vec![];
    let mut by: std::collections::HashMap<i32, Vec<i32>> = Default::default();
    for &(a, b) in &s.conect {
        let (Some(&na), Some(&nb)) = (map.get(&a), map.get(&b)) else { continue };
        if !by.contains_key(&na) { order.push(na) }
        by.entry(na).or_default().push(nb);
    }
    let mut out = String::new();
    for a in order { for c in by[&a].chunks(4) { out.push_str(&format!("CONECT{a:>5}")); for b in c { out.push_str(&format!("{b:>5}")) } out.push('\n') } }
    out
}

/// Writes one model as a PDB file: the header records the structure has, ATOM/HETATM lines (TER between chains), CONECT and END.
pub fn write(s: &Structure, model: usize) -> String {
    let (atoms, map) = atom_records(s, model);
    format!("{}{}{}END\n", header_records(s), atoms, conect_records(s, &map))
}

/// Writes every model (MODEL/ENDMDL records when there is more than one) followed by CONECT and END.
pub fn write_models(s: &Structure) -> String {
    let mut out = header_records(s);
    let mut first_map = Default::default();
    for k in 0..s.models.len() {
        let (body, map) = atom_records(s, k);
        if k == 0 { first_map = map }
        if s.models.len() > 1 { out.push_str(&format!("MODEL     {:>4}\n", k + 1)); }
        out.push_str(&body);
        if s.models.len() > 1 { out.push_str("ENDMDL\n"); }
    }
    out.push_str(&conect_records(s, &first_map));
    out.push_str("END\n");
    out
}
