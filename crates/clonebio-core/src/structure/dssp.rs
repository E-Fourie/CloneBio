//! Secondary structure from coordinates, after W. Kabsch and C. Sander, "Dictionary of protein secondary structure: pattern recognition
//! of hydrogen-bonded and geometrical features", Biopolymers 22, 2577-2637 (1983).
//!
//! * The amide hydrogen is placed 1.0 A from N, opposite the previous residue's C=O.
//! * The electrostatic H-bond energy of NH(i) with CO(j) is `E = q1 q2 f (1/r(ON) + 1/r(CH) - 1/r(OH) - 1/r(CN))` with q1 = 0.42 e, q2 = 0.20 e,
//!   f = 332 kcal/mol A; a bond exists when E < -0.5 kcal/mol, and each NH keeps its two best acceptors.
//! * n-turns (n = 3, 4, 5) are CO(i)...NH(i+n) bonds; two consecutive n-turns make a helix (4: H, 3: G, 5: I).
//! * Bridges are the parallel and antiparallel patterns of two bonds between residues i and j; two or more consecutive bridges of one kind
//!   make a strand E, a lone bridge is B.
//! * Bend S where the angle between CA(i-2)->CA(i) and CA(i)->CA(i+2) exceeds 70 degrees; T for the rest of a hydrogen-bonded turn.
//! Priority when several apply: H, B, E, G, I, T, S. Beta bulges are not merged (so a strand interrupted by a bulge stays interrupted).
use super::geom::*;
use super::model::*;

/// DSSP code per residue (parallel to `residues(atoms)`): H G I E B T S, or `'-'` for loop and `' '` when the residue has no protein backbone.
pub fn assign(atoms: &[Atom]) -> Vec<char> {
    let res = residues(atoms);
    let mut ss = vec![' '; res.len()];
    struct Bb { ri: usize, n: V3, ca: V3, c: V3, o: V3, pro: bool }
    let mut bb: Vec<Bb> = vec![];
    for (ri, r) in res.iter().enumerate() {
        if !is_amino(&r.name) { continue }
        let find = |nm: &str| atoms[r.start..r.end].iter().find(|a| a.name == nm).map(|a| a.pos);
        if let (Some(n), Some(ca), Some(c), Some(o)) = (find("N"), find("CA"), find("C"), find("O")) { bb.push(Bb { ri, n, ca, c, o, pro: r.name == "PRO" }); }
        else { ss[ri] = '-' }
    }
    let m = bb.len();
    for b in &bb { ss[b.ri] = '-' }
    if m < 3 { return ss }
    // chain break between consecutive backbone entries
    let linked: Vec<bool> = (0..m.saturating_sub(1)).map(|i| distance(bb[i].c, bb[i + 1].n) < 2.5 && res[bb[i].ri].chain == res[bb[i + 1].ri].chain).collect();
    // amide H
    let h: Vec<Option<V3>> = (0..m).map(|i| {
        if i == 0 || !linked[i - 1] || bb[i].pro { return None }
        let d = unit(sub(bb[i - 1].c, bb[i - 1].o));
        Some(add(bb[i].n, d))
    }).collect();
    // hb[donor] = up to two acceptors with their energy, donor = NH, acceptor = CO
    let mut hb: Vec<Vec<(usize, f64)>> = vec![vec![]; m];
    for i in 0..m {
        let Some(hi) = h[i] else { continue };
        for j in 0..m {
            if j == i || j + 1 == i || (j == i + 1 && false) { continue }
            if dist2(bb[i].ca, bb[j].ca) > 81.0 { continue }
            // the donor and acceptor of the same residue or a neighbour cannot bond (i-1 is the covalent neighbour)
            let (ron, rch, roh, rcn) = (distance(bb[j].o, bb[i].n), distance(bb[j].c, hi), distance(bb[j].o, hi), distance(bb[j].c, bb[i].n));
            if ron < 0.5 || rch < 0.5 || roh < 0.5 || rcn < 0.5 { continue }
            let e = (0.42 * 0.20 * 332.0 * (1.0 / ron + 1.0 / rch - 1.0 / roh - 1.0 / rcn)).max(-9.9);
            if e < -0.5 { hb[i].push((j, e)); }
        }
        hb[i].sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        hb[i].truncate(2);
    }
    // co_nh(a, b): CO of a is bonded to NH of b
    let co_nh = |a: usize, b: usize| -> bool { b < m && a < m && hb[b].iter().any(|(j, _)| *j == a) };
    // codes by index in `bb`
    let mut code = vec!['-'; m];
    // bends
    let mut bend = vec![false; m];
    for i in 2..m.saturating_sub(2) {
        if linked[i - 2] && linked[i - 1] && linked[i] && linked[i + 1] {
            let (u, v) = (sub(bb[i].ca, bb[i - 2].ca), sub(bb[i + 2].ca, bb[i].ca));
            let ang = (dot(unit(u), unit(v)).clamp(-1.0, 1.0)).acos().to_degrees();
            if ang > 70.0 { bend[i] = true }
        }
    }
    // turns
    let mut turn_start = [vec![false; m], vec![false; m], vec![false; m]]; // strides 3,4,5
    for (k, stride) in [3usize, 4, 5].iter().enumerate() {
        for i in 0..m.saturating_sub(*stride) {
            if (i..i + stride).all(|q| q + 1 >= m || linked[q.min(m - 2)]) && co_nh(i, i + stride) { turn_start[k][i] = true }
        }
    }
    // T: residues inside an n-turn
    for (k, stride) in [3usize, 4, 5].iter().enumerate() {
        for i in 0..m { if turn_start[k][i] { for q in i + 1..i + stride { if q < m { code[q] = 'T' } } } }
    }
    for i in 0..m { if bend[i] && code[i] == '-' { code[i] = 'S' } }
    // helices: consecutive starts at i-1 and i give residues i..i+stride-1
    for (k, (stride, ch)) in [(3usize, 'G'), (4, 'H'), (5, 'I')].iter().enumerate() {
        let _ = k;
        let ki = stride - 3;
        for i in 1..m {
            if i + stride <= m && turn_start[ki][i] && turn_start[ki][i - 1] {
                for q in i..(i + stride).min(m) {
                    let cur = code[q];
                    let rank = |c: char| match c { 'H' => 6, 'B' => 5, 'E' => 4, 'G' => 3, 'I' => 2, 'T' => 1, _ => 0 };
                    if rank(*ch) > rank(cur) { code[q] = *ch }
                }
            }
        }
    }
    // bridges
    #[derive(Clone, Copy, PartialEq)]
    enum Br { Par, Anti }
    let mut bridges: Vec<(usize, usize, Br)> = vec![];
    for i in 1..m.saturating_sub(1) {
        for j in i + 3..m.saturating_sub(1) {
            if dist2(bb[i].ca, bb[j].ca) > 100.0 { continue }
            if !(linked[i - 1] && linked[i] && linked[j - 1] && linked[j]) { continue }
            let par = (co_nh(i - 1, j) && co_nh(j, i + 1)) || (co_nh(j - 1, i) && co_nh(i, j + 1));
            let anti = (co_nh(i, j) && co_nh(j, i)) || (co_nh(i - 1, j + 1) && co_nh(j - 1, i + 1));
            if par { bridges.push((i, j, Br::Par)) } else if anti { bridges.push((i, j, Br::Anti)) }
        }
    }
    let mut in_bridge = vec![false; m];
    let mut strand = vec![false; m];
    for &(i, j, t) in &bridges {
        in_bridge[i] = true; in_bridge[j] = true;
        let next = match t { Br::Par => (i + 1, j + 1), Br::Anti => (i + 1, j.wrapping_sub(1)) };
        if bridges.iter().any(|&(a, b, tt)| tt == t && ((a, b) == next || (b, a) == next)) {
            strand[i] = true; strand[i + 1] = true; strand[j] = true;
            if next.1 < m { strand[next.1] = true }
        }
    }
    for i in 0..m {
        if code[i] == 'H' { continue }
        if strand[i] { code[i] = 'E' } else if in_bridge[i] && !matches!(code[i], 'H' | 'E') { code[i] = 'B' }
    }
    for (i, b) in bb.iter().enumerate() { ss[b.ri] = code[i]; }
    ss
}

/// Three-state reading of a DSSP code: 'H' helix (H G I), 'E' sheet (E B), 'C' coil (everything else).
pub fn three_state(c: char) -> char { match c { 'H' | 'G' | 'I' => 'H', 'E' | 'B' => 'E', _ => 'C' } }

/// Secondary structure as the file states it (HELIX and SHEET records), per residue: 'H', 'E' or 'C'. Parallel to `residues(atoms)`.
pub fn from_records(s: &Structure, atoms: &[Atom]) -> Vec<char> {
    let res = residues(atoms);
    let mut out = vec!['C'; res.len()];
    let in_range = |r: &Residue, chain: &str, a: (i32, char), b: (i32, char)| r.chain == chain && (r.seq, r.icode) >= a && (r.seq, r.icode) <= b;
    for (i, r) in res.iter().enumerate() {
        if r.hetero && !is_amino(&r.name) { continue }
        if s.helices.iter().any(|h| in_range(r, &h.chain, h.start, h.end)) { out[i] = 'H' }
        else if s.sheets.iter().any(|h| in_range(r, &h.chain, h.start, h.end)) { out[i] = 'E' }
    }
    out
}

/// The file's records when it has them, DSSP otherwise: three-state letters per residue.
pub fn secondary_structure(s: &Structure, atoms: &[Atom]) -> Vec<char> {
    if s.helices.is_empty() && s.sheets.is_empty() { assign(atoms).into_iter().map(three_state).collect() } else { from_records(s, atoms) }
}
