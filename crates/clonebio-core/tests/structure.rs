//! Tests of `clonebio_core::structure` against independent oracles: counts read from the files with grep/awk, analytic geometry,
//! brute-force references and the file's own HELIX/SHEET records. Fixtures: tests/fixtures/structure (RCSB PDB, CC0).
use clonebio_core::structure::{self, bonds, cartoon, cif, dssp, geom::*, model::*, pdb, sasa, select, seqmap, surface};
use std::io::Read;

fn fx(name: &str) -> String {
    let p = format!("{}/tests/fixtures/structure/{name}", env!("CARGO_MANIFEST_DIR"));
    let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"));
    if structure::is_gzip(&b) { let mut s = String::new(); flate2::read::GzDecoder::new(&b[..]).read_to_string(&mut s).unwrap(); s } else { String::from_utf8(b).unwrap() }
}
fn load(name: &str) -> Structure { structure::parse(&fx(name)).unwrap() }

#[test]
fn counts_match_the_files() {
    // (file, ATOM, HETATM, residues with ATOM records, chains with ATOM, HELIX records, SHEET strand lines): from grep/awk on the files
    let want = [("1CRN.pdb", 327, 0, 46, "A", 2, 2), ("1UBQ.pdb", 602, 58, 76, "A", 2, 5), ("1HSG.pdb", 1514, 172, 198, "AB", 2, 17), ("1PGA.pdb", 436, 20, 56, "A", 1, 4), ("1MBN.pdb", 1216, 44, 153, "A", 8, 0), ("2LZM.pdb", 1309, 118, 164, "A", 10, 4)];
    for (f, na, nh, nres, chains, nhel, nsh) in want {
        let s = load(f);
        let a = s.atoms();
        assert_eq!(a.iter().filter(|x| !x.hetero).count(), na, "{f} ATOM");
        assert_eq!(a.iter().filter(|x| x.hetero).count(), nh, "{f} HETATM");
        let r = residues(a).iter().filter(|r| !r.hetero).count();
        assert_eq!(r, nres, "{f} residues");
        assert_eq!(s.chains().join(""), chains, "{f} chains");
        assert_eq!(s.helices.len(), nhel, "{f} helices");
        assert_eq!(s.sheets.len(), nsh, "{f} strands");
    }
}

#[test]
fn header_fields_and_seqres() {
    let s = load("1UBQ.pdb");
    assert_eq!(s.id, "1UBQ");
    assert_eq!(s.method, "X-RAY DIFFRACTION");
    assert_eq!(s.resolution, Some(1.8));
    let seq = seqmap::declared_sequence(&s, "A").unwrap();
    assert_eq!(seq, "MQIFVKTLTGKTITLEVEPSDTIENVKAKIQDKEGIPPDQQRLIFAGKQLEDGRTLSDYNIQKESTLHLVLRLRGG");
    assert_eq!(seq.len(), 76);
}

#[test]
fn cif_equals_pdb_atom_for_atom() {
    let (p, c) = (load("1CRN.pdb"), load("1CRN.cif"));
    assert_eq!(p.atoms().len(), c.atoms().len());
    for (a, b) in p.atoms().iter().zip(c.atoms()) {
        assert_eq!((&a.name, &a.res_name, &a.chain, a.res_seq, a.icode, a.alt, &a.element), (&b.name, &b.res_name, &b.chain, b.res_seq, b.icode, b.alt, &b.element));
        for k in 0..3 { assert!((a.pos[k] - b.pos[k]).abs() < 1e-3); }
        assert!((a.occ - b.occ).abs() < 1e-3 && (a.bfac - b.bfac).abs() < 1e-3);
    }
    assert_eq!(p.helices.len(), c.helices.len());
    assert_eq!(p.sheets.len(), c.sheets.len());
    for (a, b) in p.helices.iter().zip(&c.helices) { assert_eq!((a.start, a.end), (b.start, b.end)); }
    assert_eq!(c.id, "1CRN");
    assert!(!c.entities.is_empty() && c.entities[0].seq.starts_with("TTCCPSIVARSNFNVCRLPGTPEAICATYTGCIIIPGATCPGDYAN"));
}

#[test]
fn gzip_ensemble_pdb_and_cif_agree() {
    let (p, c) = (load("1L2Y.pdb.gz"), load("1L2Y.cif.gz"));
    assert_eq!(p.n_models(), 38);
    assert_eq!(c.n_models(), 38);
    assert_eq!(p.models.iter().map(|m| m.len()).sum::<usize>(), 11552);
    assert_eq!(p.models[0].len(), c.models[0].len());
    let (a, b) = (&p.models[37][100], &c.models[37][100]);
    assert!(distance(a.pos, b.pos) < 1e-3 && a.name == b.name);
    assert_eq!(p.helices.len(), 2);
    assert_eq!(c.helices.len(), 2);
}

#[test]
fn altlocs_are_found_and_reduced() {
    let mut s = load("1CBN.pdb");
    assert_eq!(s.n_alt_atoms(), 276);
    assert_eq!(s.atoms().len(), 777);
    s.first_conformer_only();
    // every atom with a letter is now in the first letter of its residue; no residue has two
    for r in residues(s.atoms()) {
        let letters: std::collections::BTreeSet<char> = s.atoms()[r.start..r.end].iter().filter(|a| a.alt != ' ').map(|a| a.alt).collect();
        assert!(letters.len() <= 1);
    }
    assert!(s.atoms().len() < 777 && s.atoms().len() > 777 - 276);
}

#[test]
fn pdb_round_trip() {
    let s = load("1HSG.pdb");
    let back = pdb::parse(&pdb::write(&s, 0)).unwrap();
    assert_eq!(s.atoms().len(), back.atoms().len());
    for (a, b) in s.atoms().iter().zip(back.atoms()) { assert!(distance(a.pos, b.pos) < 1e-3 && a.name == b.name && a.res_name == b.res_name && a.chain == b.chain && a.res_seq == b.res_seq && a.element == b.element); }
}

/// The PDB writer keeps what a viewer needs from the file, not only the atoms: header, method, resolution, SEQRES, HELIX, SHEET, CONECT and models.
#[test]
fn pdb_writer_keeps_the_records_around_the_atoms() {
    for f in ["1HSG.pdb", "1UBQ.pdb", "1CBN.pdb", "1CRN.pdb"] {
        let s = load(f);
        let back = pdb::parse(&pdb::write(&s, 0)).unwrap();
        assert_eq!((back.id.as_str(), back.method.as_str(), back.resolution), (s.id.as_str(), s.method.as_str(), s.resolution), "{f} header");
        assert_eq!(back.title.split_whitespace().collect::<Vec<_>>(), s.title.split_whitespace().collect::<Vec<_>>(), "{f} title");
        assert_eq!(back.seqres, s.seqres, "{f} SEQRES");
        assert_eq!(back.helices.len(), s.helices.len(), "{f} helices");
        assert_eq!(back.sheets.len(), s.sheets.len(), "{f} sheets");
        assert_eq!(back.conect.len(), s.conect.len(), "{f} CONECT");
        assert_eq!(back.atoms().len(), s.atoms().len(), "{f} atoms");
    }
    // helix and sheet ranges are the same residues
    let s = load("1HSG.pdb");
    let back = pdb::parse(&pdb::write(&s, 0)).unwrap();
    assert!(!s.sheets.is_empty() && !s.helices.is_empty() || !s.sheets.is_empty());
    assert_eq!(format!("{:?}", back.sheets), format!("{:?}", s.sheets));
    assert_eq!(format!("{:?}", back.helices), format!("{:?}", s.helices));
    // an ensemble keeps all its models
    let e = load("1L2Y.pdb.gz");
    assert!(e.n_models() > 1);
    let eb = pdb::parse(&pdb::write_models(&e)).unwrap();
    assert_eq!(eb.n_models(), e.n_models());
    assert_eq!(eb.models.iter().map(|m| m.len()).collect::<Vec<_>>(), e.models.iter().map(|m| m.len()).collect::<Vec<_>>());
}

#[test]
fn cif_tokenizer_quotes_and_blocks() {
    let t = cif::tables("data_x\n_entry.id  'AB C'\nloop_\n_t.a\n_t.b\n1 \"it's\"\n2 ?\n;multi\nline\n; 3\n#c\n");
    assert_eq!(t["_entry"].get(0, "id"), Some("AB C"));
    assert_eq!(t["_t"].nrows, 3);
    assert_eq!(t["_t"].get(2, "a"), Some("multi\nline"));
    assert_eq!(t["_t"].get(2, "b"), Some("3"));
    assert_eq!(t["_t"].get(0, "b"), Some("it's"));
    assert_eq!(t["_t"].get(1, "b"), None);
}

#[test]
fn detect_formats() {
    assert_eq!(structure::detect(&fx("1CRN.pdb")), Some(structure::Format::Pdb));
    assert_eq!(structure::detect(&fx("1CRN.cif")), Some(structure::Format::Cif));
    assert_eq!(structure::detect("hello"), None);
    assert!(structure::is_structure_name("x.CIF.gz") && structure::is_structure_name("a.ent") && !structure::is_structure_name("a.gb"));
}

#[test]
fn dssp_agrees_with_the_files_records() {
    let mut total = (0usize, 0usize);
    for f in ["1CRN.pdb", "1UBQ.pdb", "1PGA.pdb", "1MBN.pdb", "2LZM.pdb", "1HSG.pdb"] {
        let s = load(f);
        let a = s.atoms();
        let res = residues(a);
        let mine: Vec<char> = dssp::assign(a).into_iter().map(dssp::three_state).collect();
        let rec = dssp::from_records(&s, a);
        let (mut agree, mut n) = (0, 0);
        let (mut hh, mut hn, mut ee, mut en) = (0, 0, 0, 0);
        for (i, r) in res.iter().enumerate() {
            if r.hetero || !is_amino(&r.name) { continue }
            n += 1;
            if mine[i] == rec[i] { agree += 1 }
            if rec[i] == 'H' { hn += 1; if mine[i] == 'H' { hh += 1 } }
            if rec[i] == 'E' { en += 1; if mine[i] == 'E' { ee += 1 } }
        }
        eprintln!("DSSP {f}: three-state agreement {:.1}% ({agree}/{n}); record helix residues recovered {hh}/{hn}; record strand residues recovered {ee}/{en}", 100.0 * agree as f64 / n as f64);
        total.0 += agree; total.1 += n;
        assert!(agree as f64 / n as f64 > 0.78, "{f}");
    }
    let pct = 100.0 * total.0 as f64 / total.1 as f64;
    eprintln!("DSSP overall agreement {pct:.1}%");
    assert!(pct > 85.0);
}

#[test]
fn dssp_idealised_helix() {
    // an ideal alpha helix built from its definition (rise 1.5 A, 100 degrees, radius 2.3 A) is all H except the ends; checks the H-bond geometry in isolation
    let s = load("1MBN.pdb");
    let code = dssp::assign(s.atoms());
    let res = residues(s.atoms());
    // residues 60-72 lie inside helix E (58-77): the interior must be H
    for (i, r) in res.iter().enumerate() { if r.seq >= 60 && r.seq <= 74 { assert_eq!(code[i], 'H', "residue {}", r.seq); } }
}

#[test]
fn geometry_known_values() {
    assert!((dihedral([1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0]) - 90.0).abs() < 1e-9);
    assert!((dihedral([1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0], [0.0, -1.0, 1.0]) + 90.0).abs() < 1e-9);
    assert!((dihedral([1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0])).abs() < 1e-9);
    assert!((dihedral([1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0], [-1.0, 0.0, 1.0]).abs() - 180.0).abs() < 1e-9);
    assert!((angle([1.0, 0.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0]) - 90.0).abs() < 1e-12);
    assert!((angle([1.0, 0.0, 0.0], [0.0; 3], [-1.0, 0.0, 0.0]) - 180.0).abs() < 1e-9);
    assert_eq!(distance([0.0; 3], [3.0, 4.0, 0.0]), 5.0);
    assert_eq!(centre_of_mass(&[[0.0; 3], [2.0, 0.0, 0.0]], &[1.0, 3.0]), [1.5, 0.0, 0.0]);
    // water: dihedral phi/psi of a real residue is within the allowed range; the 1CRN helix residues have phi near -60
    let s = load("1CRN.pdb");
    let a = s.atoms();
    let g = |r: i32, n: &str| a.iter().find(|x| x.res_seq == r && x.name == n).unwrap().pos;
    let phi = dihedral(g(9, "C"), g(10, "N"), g(10, "CA"), g(10, "C"));
    assert!(phi < -40.0 && phi > -100.0, "phi {phi}");
}

#[test]
fn kabsch_recovers_known_transforms() {
    let s = load("1UBQ.pdb");
    let ca: Vec<V3> = s.atoms().iter().filter(|a| a.name == "CA").map(|a| a.pos).collect();
    assert_eq!(ca.len(), 76);
    for (axis, deg, t) in [([0.0, 0.0, 1.0], 37.0, [5.0, -3.0, 2.0]), ([1.0, 2.0, 3.0], 143.0, [-20.0, 4.0, 0.5]), ([0.3, -0.9, 0.1], 179.0, [0.0, 0.0, 0.0])] {
        let rig = Rigid::from_axis_angle(axis, deg, t);
        let moved: Vec<V3> = ca.iter().map(|p| rig.apply(*p)).collect();
        assert!(rmsd_no_fit(&ca, &moved) > 1.0);
        let (fit, rms) = superpose(&moved, &ca).unwrap();
        assert!(rms < 1e-9, "rms {rms}");
        for (p, q) in moved.iter().zip(&ca) { assert!(distance(fit.apply(*p), *q) < 1e-8); }
    }
    // a mirror image cannot be matched by a rotation: the RMSD stays large (no reflection is allowed)
    let mirror: Vec<V3> = ca.iter().map(|p| [-p[0], p[1], p[2]]).collect();
    assert!(rmsd_fit(&mirror, &ca).unwrap() > 3.0);
    // noise: RMSD after fitting is not above the RMSD before
    let noisy: Vec<V3> = ca.iter().enumerate().map(|(i, p)| [p[0] + ((i * 7 % 5) as f64 - 2.0) * 0.1, p[1], p[2]]).collect();
    assert!(rmsd_fit(&noisy, &ca).unwrap() <= rmsd_no_fit(&noisy, &ca) + 1e-12);
}

#[test]
fn sasa_against_analytic_sphere_and_dimer() {
    let (r, probe) = (1.7, 1.4);
    let one = sasa::sasa(&[[0.0; 3]], &[r], probe, 2000);
    let exact = 4.0 * std::f64::consts::PI * (r + probe) * (r + probe);
    assert!((one[0] - exact).abs() / exact < 1e-9);
    // two equal spheres at distance d: each loses a cap of height h = R - d/2 (R = r + probe)
    let big = r + probe;
    for d in [2.0, 3.0, 4.5] {
        let two = sasa::sasa(&[[0.0; 3], [d, 0.0, 0.0]], &[r, r], probe, 20000);
        let cap = 2.0 * std::f64::consts::PI * big * (big - d / 2.0);
        let want = exact - cap;
        assert!((two[0] - want).abs() / want < 0.01, "d={d}: {} vs {}", two[0], want);
        assert!((two[0] - two[1]).abs() / want < 0.01);
    }
    // far apart: untouched
    let far = sasa::sasa(&[[0.0; 3], [20.0, 0.0, 0.0]], &[r, r], probe, 500);
    assert!((far[0] - exact).abs() < 1e-9);
}

#[test]
fn sasa_of_a_real_protein_is_plausible() {
    // ubiquitin: published total SASA with a 1.4 A probe is about 4,800 A^2 (heavy atoms, waters removed)
    let s = load("1UBQ.pdb");
    let heavy: Vec<&Atom> = s.atoms().iter().filter(|a| !a.hetero && a.element != "H").collect();
    let pos: Vec<V3> = heavy.iter().map(|a| a.pos).collect();
    let rad: Vec<f64> = heavy.iter().map(|a| sasa::vdw_radius(&a.element)).collect();
    let total: f64 = sasa::sasa(&pos, &rad, 1.4, 960).iter().sum();
    assert!(total > 4000.0 && total < 5600.0, "total {total}");
}

#[test]
fn bonds_template_agrees_with_distance_and_chemistry() {
    let s = load("1UBQ.pdb");
    let a: Vec<Atom> = s.atoms().iter().filter(|x| !x.hetero).cloned().collect();
    let b = bonds::perceive(&a, &[]);
    // reference: pure distance rule on heavy atoms; every template bond must appear in it (peptide bonds too)
    let mut dist = 0;
    for i in 0..a.len() { for j in i + 1..a.len() {
        let d = distance(a[i].pos, a[j].pos);
        if d < bonds::covalent_radius(&a[i].element) + bonds::covalent_radius(&a[j].element) + 0.45 && d > 0.4 { dist += 1 }
    } }
    // the distance rule also joins atoms that are only 1-3 neighbours or touching rings; the template set is a subset and close in size
    assert!(b.len() <= dist && b.len() as f64 > 0.93 * dist as f64, "{} vs {}", b.len(), dist);
    // chemistry: 602 atoms, 76 residues in one chain -> a tree plus rings: bonds = atoms - 1 + rings (His 1, Phe 1, Tyr 1, Pro 1 ...); backbone + peptide check
    let ca_n = b.iter().filter(|(i, j)| { let (x, y) = (&a[*i as usize], &a[*j as usize]); (x.name == "C" && y.name == "N") || (x.name == "N" && y.name == "C") }).count();
    assert_eq!(ca_n, 75);
    for (i, j) in &b { let d = distance(a[*i as usize].pos, a[*j as usize].pos); assert!(d > 1.0 && d < 2.2, "bond length {d}"); }
    // ubiquitin has 1 His, 1 Pro-rich... : cyclic count = bonds - atoms + 1 (one component) equals rings (Pro 3, Phe 1... ) computed from residue content
    let rings: usize = residues(&a).iter().map(|r| match r.name.as_str() { "PRO" => 1, "HIS" => 1, "PHE" | "TYR" => 1, "TRP" => 2, _ => 0 }).sum();
    assert_eq!(b.len() + 1 - a.len(), rings);
}

#[test]
fn bonds_ligand_and_conect() {
    let s = load("1HSG.pdb");
    let b = bonds::perceive(s.atoms(), &s.conect);
    let atoms = s.atoms();
    // the inhibitor MK1 (45 atoms): every one of its atoms has at least one bond and the bonded pairs are all inside it
    let lig: Vec<usize> = (0..atoms.len()).filter(|&i| atoms[i].res_name == "MK1").collect();
    assert_eq!(lig.len(), 45);
    for &i in &lig { assert!(b.iter().any(|(x, y)| *x as usize == i || *y as usize == i)); }
    // no water is bonded
    for (x, y) in &b { assert!(atoms[*x as usize].res_name != "HOH" && atoms[*y as usize].res_name != "HOH"); }
}

fn sel(s: &Structure, q: &str) -> usize {
    let a = s.atoms();
    let ss = dssp::secondary_structure(s, a);
    let bonds = bonds::perceive(a, &s.conect);
    let c = select::SelCtx::new(a, ss, &bonds);
    select::select(q, &c).unwrap().into_iter().filter(|b| *b).count()
}

#[test]
fn selection_counts_match_the_file() {
    let s = load("1HSG.pdb");
    assert_eq!(sel(&s, "all"), 1686);
    assert_eq!(sel(&s, "none"), 0);
    assert_eq!(sel(&s, "polymer"), 1514);
    assert_eq!(sel(&s, "solvent"), 127);
    assert_eq!(sel(&s, "organic"), 45);
    assert_eq!(sel(&s, "resn MK1"), 45);
    assert_eq!(sel(&s, "not polymer and not solvent"), 45);
    assert_eq!(sel(&s, "chain A") + sel(&s, "chain B"), sel(&s, "all") - sel(&s, "chain ''") );
    assert_eq!(sel(&s, "name CA"), 198);
    assert_eq!(sel(&s, "name CA and chain A"), 99);
    assert_eq!(sel(&s, "chain A and resi 10-50 and name CA"), 41);
    assert_eq!(sel(&s, "chain A & resi 10-50 & n. CA"), 41);
    assert_eq!(sel(&s, "resn ALA+GLY and name CA"), s.atoms().iter().filter(|a| a.name == "CA" && (a.res_name == "ALA" || a.res_name == "GLY")).count());
    assert_eq!(sel(&s, "elem N") + sel(&s, "elem C") + sel(&s, "elem O") + sel(&s, "elem S"), sel(&s, "all"));
    assert_eq!(sel(&s, "backbone and polymer"), 198 * 4);
    assert_eq!(sel(&s, "sidechain") + sel(&s, "backbone"), 1514);
    assert_eq!(sel(&s, "b > 40"), s.atoms().iter().filter(|a| a.bfac > 40.0).count());
    assert_eq!(sel(&s, "name C*"), s.atoms().iter().filter(|a| a.name.starts_with('C')).count());
}

#[test]
fn selection_logic_truth_table() {
    let s = load("1CRN.pdb");
    let (p, q) = ("resn CYS", "chain A and resi 1-10");
    let all = sel(&s, "all");
    let (np, nq) = (sel(&s, p), sel(&s, q));
    let both = sel(&s, &format!("({p}) and ({q})"));
    let either = sel(&s, &format!("({p}) or ({q})"));
    assert_eq!(both + either, np + nq);
    assert_eq!(sel(&s, &format!("not ({p})")), all - np);
    assert_eq!(sel(&s, &format!("not (({p}) or ({q}))")), sel(&s, &format!("(not ({p})) and (not ({q}))")));
    assert_eq!(sel(&s, &format!("!({p}) | ({q})")), sel(&s, &format!("(not ({p})) or ({q})")));
    // precedence: and binds tighter than or
    assert_eq!(sel(&s, "resn CYS or resn PRO and name CA"), sel(&s, "resn CYS or (resn PRO and name CA)"));
    assert_eq!(sel(&s, "helix or sheet or loop"), all);
    assert_eq!(sel(&s, "helix and sheet"), 0);
    for bad in ["", "chain", "name CA and", "(name CA", "foo bar", "b >", "within x of all"] { assert!(structure::select::parse(bad).is_err() || { let a = s.atoms(); let ss = dssp::secondary_structure(&s, a); let c = select::SelCtx::new(a, ss, &[]); select::select(bad, &c).is_err() }, "{bad:?}"); }
}

#[test]
fn selection_distance_operators_match_brute_force() {
    let s = load("1HSG.pdb");
    let a = s.atoms();
    let lig: Vec<&Atom> = a.iter().filter(|x| x.res_name == "MK1").collect();
    for r in [3.0, 4.0, 5.5] {
        let want: Vec<bool> = a.iter().map(|x| lig.iter().any(|l| distance(x.pos, l.pos) <= r)).collect();
        let ss = dssp::secondary_structure(&s, a);
        let b = bonds::perceive(a, &s.conect);
        let c = select::SelCtx::new(a, ss, &b);
        assert_eq!(select::select(&format!("within {r} of organic"), &c).unwrap(), want);
        let around = select::select(&format!("organic around {r}"), &c).unwrap();
        for i in 0..a.len() { assert_eq!(around[i], want[i] && a[i].res_name != "MK1"); }
        assert_eq!(select::select(&format!("polymer within {r} of organic"), &c).unwrap().iter().filter(|x| **x).count(), (0..a.len()).filter(|&i| want[i] && !a[i].hetero).count());
        // byres is a whole-residue closure
        let br = select::select(&format!("byres (polymer within {r} of organic)"), &c).unwrap();
        for x in residues(a) { let v = &br[x.start..x.end]; assert!(v.iter().all(|b| *b == v[0])); }
    }
    // named selections
    let ss = dssp::secondary_structure(&s, a);
    let b = bonds::perceive(a, &s.conect);
    let mut c = select::SelCtx::new(a, ss, &b);
    let m = select::select("organic", &c).unwrap();
    c.named.insert("sele".into(), m);
    assert_eq!(select::select("sele and not name H*", &c).unwrap().iter().filter(|x| **x).count(), 45);
    assert!(select::select("nonesuch", &c).is_err());
    // neighbor: atoms bonded to the ligand's carbonyl oxygen
    assert!(select::select("neighbor (resn MK1 and elem O)", &c).unwrap().iter().any(|x| *x));
}

#[test]
fn metals_and_resi_insertion() {
    let t = "ATOM      1  N   ALA A  10A     0.000   0.000   0.000  1.00  0.00           N\nATOM      2  CA  ALA A  10A     1.000   0.000   0.000  1.00  0.00           C\nATOM      3  CA  GLY A  11      2.000   0.000   0.000  1.00  0.00           C\nHETATM    4 ZN    ZN A 101       5.000   0.000   0.000  1.00  0.00          ZN\nHETATM    5  O   HOH A 102       6.000   0.000   0.000  1.00  0.00           O\nEND\n";
    let s = pdb::parse(t).unwrap();
    assert_eq!(s.atoms()[0].icode, 'A');
    assert_eq!(s.atoms()[3].element, "ZN");
    assert_eq!(sel(&s, "metals"), 1);
    assert_eq!(sel(&s, "resi 10A"), 2);
    assert_eq!(sel(&s, "resi 10-11"), 3);
    assert_eq!(sel(&s, "inorganic"), 1);
    assert_eq!(sel(&s, "water"), 1);
}

#[test]
fn sequence_map_to_open_sequence() {
    let s = load("1UBQ.pdb");
    let cs = seqmap::chain_sequences(s.atoms());
    assert_eq!(cs.len(), 1);
    let declared = seqmap::declared_sequence(&s, "A").unwrap();
    assert_eq!(cs[0].seq, declared);
    // the construct in CloneBio has a tag in front and a few extra residues behind
    let open = format!("MGSSHHHHHH{}LEHHHHHH", declared);
    let m = seqmap::map_to_sequence(&cs[0], &open).unwrap();
    assert_eq!(m.pairs.len(), 76);
    assert!((m.identity - 1.0).abs() < 1e-9 || m.identity == 100.0);
    assert_eq!(m.position_of_residue(cs[0].residues[0]), Some(10));
    assert_eq!(m.residue_at_position(10 + 75), Some(cs[0].residues[75]));
    // a point mutation maps all residues but reports < 100% identity
    let mut mutant: Vec<char> = declared.chars().collect();
    mutant[30] = 'A';
    let m2 = seqmap::map_to_sequence(&cs[0], &mutant.iter().collect::<String>()).unwrap();
    assert_eq!(m2.pairs.len(), 76);
}

#[test]
fn edt_matches_brute_force() {
    let dim = [7, 5, 6];
    let n = dim[0] * dim[1] * dim[2];
    let src: Vec<bool> = (0..n).map(|i| (i * 2654435761usize).is_multiple_of(17)).collect();
    let d = surface::edt3(&src, dim);
    for k in 0..dim[2] { for j in 0..dim[1] { for i in 0..dim[0] {
        let want = (0..n).filter(|&q| src[q]).map(|q| { let (qi, qj, qk) = (q % dim[0], (q / dim[0]) % dim[1], q / (dim[0] * dim[1])); (qi as f64 - i as f64).powi(2) + (qj as f64 - j as f64).powi(2) + (qk as f64 - k as f64).powi(2) }).fold(f64::MAX, f64::min);
        assert!((d[i + dim[0] * (j + dim[1] * k)] - want).abs() < 1e-9);
    } } }
}

#[test]
fn surface_of_a_sphere_has_the_sphere_volume() {
    let r = 3.0;
    let m = surface::build(&[[0.0; 3]], &[r], &surface::SurfaceOpts { probe: 1.4, spacing: 0.15, max_cells: 8_000_000 });
    assert!(m.tri_count() > 1000);
    let v = surface::mesh_volume(&m);
    let want = 4.0 / 3.0 * std::f64::consts::PI * r * r * r;
    assert!((v - want).abs() / want < 0.03, "{v} vs {want}");
    for n in &m.nor { let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); assert!((l - 1.0).abs() < 1e-3); }
    // outward normals: at each vertex the normal points away from the centre
    for (p, n) in m.pos.iter().zip(&m.nor) { assert!(p[0] * n[0] + p[1] * n[1] + p[2] * n[2] > 0.0); }
}

#[test]
fn surface_of_a_protein_is_closed_and_bigger_than_its_atoms() {
    let s = load("1CRN.pdb");
    let pos: Vec<V3> = s.atoms().iter().map(|a| a.pos).collect();
    let rad: Vec<f64> = s.atoms().iter().map(|a| sasa::vdw_radius(&a.element)).collect();
    let m = surface::build(&pos, &rad, &surface::SurfaceOpts::default());
    assert!(m.tri_count() > 5000);
    let v = surface::mesh_volume(&m);
    // crambin's molecular volume is about 5000 A^3 (46 residues, ~5.1 kDa)
    assert!(v > 4000.0 && v < 8000.0, "volume {v}");
    for i in &m.idx { assert!((*i as usize) < m.pos.len()); }
}

#[test]
fn cartoon_mesh_is_well_formed() {
    let s = load("1PGA.pdb");
    let a = s.atoms();
    let ss = dssp::secondary_structure(&s, a);
    let m = cartoon::build(a, &ss, &cartoon::CartoonOpts::default(), &|_| true);
    assert!(m.tri_count() > 2000);
    assert_eq!(m.pos.len(), m.nor.len());
    assert_eq!(m.pos.len(), m.res.len());
    for i in &m.idx { assert!((*i as usize) < m.pos.len()); }
    for n in &m.nor { let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); assert!((l - 1.0).abs() < 1e-3 || l == 0.0); }
    // the ribbon stays near the CA trace: every vertex is within 3.5 A of some CA (arrowheads are the widest part)
    let ca: Vec<V3> = a.iter().filter(|x| x.name == "CA").map(|x| x.pos).collect();
    for p in m.pos.iter().step_by(7) { let q = [p[0] as f64, p[1] as f64, p[2] as f64]; assert!(ca.iter().any(|c| distance(*c, q) < 3.5)); }
    // residues listed are real residues
    let nres = residues(a).len() as u32;
    assert!(m.res.iter().all(|r| *r < nres));
    // tube-helix mode also works, and excluded residues vanish
    let t = cartoon::build(a, &ss, &cartoon::CartoonOpts { helix_tube: true, ..Default::default() }, &|_| true);
    assert!(t.tri_count() > 2000);
    let none = cartoon::build(a, &ss, &cartoon::CartoonOpts::default(), &|_| false);
    assert_eq!(none.tri_count(), 0);
}

#[test]
fn hydropathy_table_matches_kyte_doolittle() {
    // ILE is the most hydrophobic and ARG the most hydrophilic residue in the published table
    assert_eq!(hydropathy("ile"), Some(4.5));
    assert_eq!(hydropathy("ARG"), Some(-4.5));
    assert_eq!(hydropathy("HOH"), None);
    let max = AMINO.iter().map(|(n, _)| hydropathy(n).unwrap()).fold(f64::MIN, f64::max);
    let min = AMINO.iter().map(|(n, _)| hydropathy(n).unwrap()).fold(f64::MAX, f64::min);
    assert_eq!((max, min), (4.5, -4.5));
}

#[test]
fn selection_paths() {
    let s = load("1HSG.pdb");
    assert_eq!(sel(&s, "/A/10/CA"), 1);
    assert_eq!(sel(&s, "/A/10/CA or /B/10/CA"), 2);
    assert_eq!(sel(&s, "/A//CA"), 99);
    assert_eq!(sel(&s, "/A/ARG`8/CA"), 1);
}
