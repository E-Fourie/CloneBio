//! Bond perception. Standard amino-acid residues use a connectivity template (the textbook structure of each side chain);
//! everything else (ligands, nucleotides, waters, sugars, hydrogens) is joined by distance: two atoms are bonded when they are closer
//! than the sum of their covalent radii plus 0.45 A (the tolerance Open Babel's perception uses). The covalent radii are the single-bond
//! radii of Cordero et al., "Covalent radii revisited", Dalton Trans. 2008, 2832-2838. Metals are bonded only by CONECT records.
//! Peptide C-N, disulfide S-S and O3'-P links are found between residues; alternate locations never bond to each other.
use super::model::*;
use std::collections::HashMap;

/// Single-bond covalent radius in angstrom (Cordero 2008, table 2), 0.76 for an unknown element.
pub fn covalent_radius(el: &str) -> f64 {
    match el.to_ascii_uppercase().as_str() {
        "H" | "D" => 0.31, "C" => 0.76, "N" => 0.71, "O" => 0.66, "F" => 0.57, "P" => 1.07, "S" => 1.05, "CL" => 1.02, "BR" => 1.20, "I" => 1.39,
        "SE" => 1.20, "SI" => 1.11, "B" => 0.84, "AS" => 1.19, "FE" => 1.32, "ZN" => 1.22, "MG" => 1.41, "CA" => 1.76, "NA" => 1.66, "K" => 2.03,
        "MN" => 1.39, "CO" => 1.26, "NI" => 1.24, "CU" => 1.32, _ => 0.76,
    }
}

/// Side-chain bonds of the 20 standard residues plus selenomethionine; the backbone is added to every one.
fn side_chain(res: &str) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match res {
        "ALA" => &[], "GLY" => &[],
        "ARG" => &[("CB", "CG"), ("CG", "CD"), ("CD", "NE"), ("NE", "CZ"), ("CZ", "NH1"), ("CZ", "NH2")],
        "ASN" => &[("CB", "CG"), ("CG", "OD1"), ("CG", "ND2")],
        "ASP" => &[("CB", "CG"), ("CG", "OD1"), ("CG", "OD2")],
        "CYS" => &[("CB", "SG")],
        "GLN" => &[("CB", "CG"), ("CG", "CD"), ("CD", "OE1"), ("CD", "NE2")],
        "GLU" => &[("CB", "CG"), ("CG", "CD"), ("CD", "OE1"), ("CD", "OE2")],
        "HIS" => &[("CB", "CG"), ("CG", "ND1"), ("CG", "CD2"), ("ND1", "CE1"), ("CD2", "NE2"), ("CE1", "NE2")],
        "ILE" => &[("CB", "CG1"), ("CB", "CG2"), ("CG1", "CD1")],
        "LEU" => &[("CB", "CG"), ("CG", "CD1"), ("CG", "CD2")],
        "LYS" => &[("CB", "CG"), ("CG", "CD"), ("CD", "CE"), ("CE", "NZ")],
        "MET" => &[("CB", "CG"), ("CG", "SD"), ("SD", "CE")],
        "MSE" => &[("CB", "CG"), ("CG", "SE"), ("SE", "CE")],
        "PHE" => &[("CB", "CG"), ("CG", "CD1"), ("CG", "CD2"), ("CD1", "CE1"), ("CD2", "CE2"), ("CE1", "CZ"), ("CE2", "CZ")],
        "PRO" => &[("CB", "CG"), ("CG", "CD"), ("CD", "N")],
        "SER" => &[("CB", "OG")],
        "THR" => &[("CB", "OG1"), ("CB", "CG2")],
        "TRP" => &[("CB", "CG"), ("CG", "CD1"), ("CG", "CD2"), ("CD1", "NE1"), ("NE1", "CE2"), ("CD2", "CE2"), ("CD2", "CE3"), ("CE2", "CZ2"), ("CE3", "CZ3"), ("CZ2", "CH2"), ("CZ3", "CH2")],
        "TYR" => &[("CB", "CG"), ("CG", "CD1"), ("CG", "CD2"), ("CD1", "CE1"), ("CD2", "CE2"), ("CE1", "CZ"), ("CE2", "CZ"), ("CZ", "OH")],
        "VAL" => &[("CB", "CG1"), ("CB", "CG2")],
        _ => return None,
    })
}
const BACKBONE: [(&str, &str); 5] = [("N", "CA"), ("CA", "C"), ("C", "O"), ("CA", "CB"), ("C", "OXT")];

/// Heavy-atom bonds a standard residue is supposed to have (used by tests and by `perceive`).
pub fn template_bonds(res: &str) -> Option<Vec<(&'static str, &'static str)>> {
    let sc = side_chain(res)?;
    let mut v: Vec<(&str, &str)> = BACKBONE.iter().copied().filter(|b| !(res == "GLY" && b.1 == "CB")).collect();
    v.extend_from_slice(sc);
    Some(v)
}

fn is_hydrogen(a: &Atom) -> bool { a.element == "H" || a.element == "D" }

/// Atom pairs (indices, `i < j`) that are bonded, sorted. `conect` are serial pairs from CONECT records.
pub fn perceive(atoms: &[Atom], conect: &[(i32, i32)]) -> Vec<(u32, u32)> {
    let n = atoms.len();
    let res = residues(atoms);
    let mut res_of = vec![0u32; n];
    for (ri, r) in res.iter().enumerate() { for i in r.start..r.end { res_of[i] = ri as u32 } }
    // spatial hash, cell 3 A
    let cell = 3.0;
    let key = |p: [f64; 3]| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
    for (i, a) in atoms.iter().enumerate() { grid.entry(key(a.pos)).or_default().push(i as u32); }
    let mut out: Vec<(u32, u32)> = vec![];
    // per residue: name -> index for template lookups
    let tmpl: Vec<Option<Vec<(&str, &str)>>> = res.iter().map(|r| if is_amino(&r.name) || r.name == "MSE" { template_bonds(if r.name == "MSE" { "MSE" } else { &r.name }).or_else(|| template_bonds("ALA")) } else { None }).collect();
    let mut tset: Vec<Option<std::collections::HashSet<(String, String)>>> = vec![];
    for t in &tmpl { tset.push(t.as_ref().map(|v| v.iter().flat_map(|(a, b)| [(a.to_string(), b.to_string()), (b.to_string(), a.to_string())]).collect())); }
    for (i, a) in atoms.iter().enumerate() {
        if super::model::is_metal(&a.element) && !a.element.is_empty() && a.hetero { continue }
        let (cx, cy, cz) = key(a.pos);
        for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
            let Some(list) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
            for &j in list {
                let j = j as usize;
                if j <= i { continue }
                let b = &atoms[j];
                if super::model::is_metal(&b.element) && b.hetero { continue }
                if a.alt != ' ' && b.alt != ' ' && a.alt != b.alt { continue }
                let d2 = super::geom::dist2(a.pos, b.pos);
                if d2 < 0.16 { continue }
                let lim = covalent_radius(&a.element) + covalent_radius(&b.element) + 0.45;
                if d2 > lim * lim { continue }
                let (ra, rb) = (res_of[i] as usize, res_of[j] as usize);
                if ra == rb {
                    // inside a standard residue only template bonds (and hydrogens on their parent) count
                    if let Some(set) = &tset[ra] {
                        if !is_hydrogen(a) && !is_hydrogen(b) && !set.contains(&(a.name.clone(), b.name.clone())) { continue }
                    }
                } else {
                    let (ia, ib) = if ra < rb { (a, b) } else { (b, a) };
                    let (ria, rib) = if ra < rb { (ra, rb) } else { (rb, ra) };
                    let peptide = ia.name == "C" && ib.name == "N" && rib == ria + 1 && is_amino(&res[ria].name) && is_amino(&res[rib].name) && res[ria].chain == res[rib].chain;
                    let ss = a.name == "SG" && b.name == "SG";
                    let phos = ia.name == "O3'" && ib.name == "P" && rib == ria + 1 && res[ria].chain == res[rib].chain;
                    let hyd = is_hydrogen(a) || is_hydrogen(b);
                    let polymer_pair = (is_amino(&res[ra].name) || is_nucleotide(&res[ra].name)) && (is_amino(&res[rb].name) || is_nucleotide(&res[rb].name));
                    // between two polymer residues only the real links; hydrogens never reach across residues; ligand to anything by distance
                    if polymer_pair { if !(peptide || ss || phos) { continue } } else if hyd { continue }
                    if !polymer_pair && (is_water(&res[ra].name) || is_water(&res[rb].name)) { continue }
                }
                if is_hydrogen(a) && is_hydrogen(b) { continue }
                out.push((i as u32, j as u32));
            }
        } } }
    }
    if !conect.is_empty() {
        let by_serial: HashMap<i32, Vec<u32>> = atoms.iter().enumerate().fold(HashMap::new(), |mut m, (i, a)| { m.entry(a.serial).or_default().push(i as u32); m });
        for (a, b) in conect {
            if let (Some(x), Some(y)) = (by_serial.get(a), by_serial.get(b)) {
                for &i in x { for &j in y { if i != j && (atoms[i as usize].alt == ' ' || atoms[j as usize].alt == ' ' || atoms[i as usize].alt == atoms[j as usize].alt) { out.push((i.min(j), i.max(j))) } } }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
