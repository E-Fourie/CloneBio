//! The data model: atoms, residues, a structure with its models and its secondary-structure records.

/// One atom record. Coordinates are in angstrom.
#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub serial: i32,
    pub name: String,
    /// Alternate location letter, `' '` when there is none.
    pub alt: char,
    pub res_name: String,
    pub chain: String,
    pub res_seq: i32,
    /// Insertion code, `' '` when there is none.
    pub icode: char,
    pub pos: [f64; 3],
    pub occ: f32,
    pub bfac: f32,
    /// Upper-case element symbol ("C", "FE").
    pub element: String,
    /// HETATM (true) or ATOM (false).
    pub hetero: bool,
}

/// A run of atoms of one residue (same chain, number, insertion code and name), as indices into an atom list.
#[derive(Clone, Debug, PartialEq)]
pub struct Residue {
    pub start: usize,
    pub end: usize,
    pub chain: String,
    pub name: String,
    pub seq: i32,
    pub icode: char,
    pub hetero: bool,
}

/// A helix record (PDB HELIX, mmCIF struct_conf).
#[derive(Clone, Debug, PartialEq)]
pub struct HelixRec { pub id: String, pub chain: String, pub start: (i32, char), pub end_chain: String, pub end: (i32, char), pub class: i32 }

/// One strand of a sheet (PDB SHEET, mmCIF struct_sheet_range). `sense` is 0 for the first strand, 1 parallel, -1 antiparallel to the previous one.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetRec { pub sheet: String, pub strand: i32, pub chain: String, pub start: (i32, char), pub end_chain: String, pub end: (i32, char), pub sense: i32 }

/// A polymer entity as the header lists it: its sequence in one-letter code and the chains that carry it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entity { pub id: String, pub kind: String, pub seq: String, pub chains: Vec<String> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Structure {
    /// The PDB id of the header, or the file name stem.
    pub id: String,
    pub title: String,
    pub method: String,
    pub resolution: Option<f32>,
    /// One atom list per model (NMR ensembles and trajectories have several). Model 0 always exists when there are atoms.
    pub models: Vec<Vec<Atom>>,
    pub helices: Vec<HelixRec>,
    pub sheets: Vec<SheetRec>,
    /// CONECT records as pairs of atom serial numbers.
    pub conect: Vec<(i32, i32)>,
    /// SEQRES: chain id, residue names in order.
    pub seqres: Vec<(String, Vec<String>)>,
    pub entities: Vec<Entity>,
    /// Where it came from, for the attribution line ("RCSB PDB", "AlphaFold DB").
    pub source: String,
}

impl Structure {
    pub fn atoms(&self) -> &[Atom] { self.models.first().map(|m| m.as_slice()).unwrap_or(&[]) }
    pub fn n_models(&self) -> usize { self.models.len() }
    pub fn chains(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for a in self.atoms() { if !out.contains(&a.chain) { out.push(a.chain.clone()) } }
        out
    }
    /// Keeps one alternate location per residue (the first letter seen in the residue; atoms with no letter always stay).
    pub fn first_conformer_only(&mut self) {
        for m in self.models.iter_mut() {
            let mut keep = Vec::with_capacity(m.len());
            let mut cur: Option<(String, i32, char)> = None;
            let mut chosen = ' ';
            for a in m.drain(..) {
                let key = (a.chain.clone(), a.res_seq, a.icode);
                if cur.as_ref() != Some(&key) { cur = Some(key); chosen = ' '; }
                if a.alt != ' ' { if chosen == ' ' { chosen = a.alt } if a.alt != chosen { continue } }
                keep.push(a);
            }
            *m = keep;
        }
    }
    pub fn n_alt_atoms(&self) -> usize { self.atoms().iter().filter(|a| a.alt != ' ').count() }
}

/// Groups an atom list into residues.
pub fn residues(atoms: &[Atom]) -> Vec<Residue> {
    let mut out: Vec<Residue> = vec![];
    for (i, a) in atoms.iter().enumerate() {
        if let Some(r) = out.last_mut() {
            if r.chain == a.chain && r.seq == a.res_seq && r.icode == a.icode && r.name == a.res_name { r.end = i + 1; continue }
        }
        out.push(Residue { start: i, end: i + 1, chain: a.chain.clone(), name: a.res_name.clone(), seq: a.res_seq, icode: a.icode, hetero: a.hetero });
    }
    out
}

pub const AMINO: [(&str, char); 20] = [
    ("ALA", 'A'), ("ARG", 'R'), ("ASN", 'N'), ("ASP", 'D'), ("CYS", 'C'), ("GLN", 'Q'), ("GLU", 'E'), ("GLY", 'G'), ("HIS", 'H'), ("ILE", 'I'),
    ("LEU", 'L'), ("LYS", 'K'), ("MET", 'M'), ("PHE", 'F'), ("PRO", 'P'), ("SER", 'S'), ("THR", 'T'), ("TRP", 'W'), ("TYR", 'Y'), ("VAL", 'V'),
];
/// Common modified residues and the standard residue each stands for (wwPDB chemical component parents).
pub const MODIFIED: [(&str, char); 14] = [
    ("MSE", 'M'), ("SEP", 'S'), ("TPO", 'T'), ("PTR", 'Y'), ("CSO", 'C'), ("HYP", 'P'), ("MLY", 'K'), ("SEC", 'U'), ("PYL", 'O'),
    ("CME", 'C'), ("CSD", 'C'), ("OCS", 'C'), ("KCX", 'K'), ("LLP", 'K'),
];
pub const NUCLEOTIDE: [&str; 12] = ["A", "C", "G", "U", "T", "DA", "DC", "DG", "DT", "DU", "I", "DI"];
pub const WATER: [&str; 6] = ["HOH", "WAT", "H2O", "DOD", "TIP", "SOL"];
pub const METALS: [&str; 33] = ["LI", "NA", "K", "RB", "CS", "BE", "MG", "CA", "SR", "BA", "AL", "TI", "V", "CR", "MN", "FE", "CO", "NI", "CU", "ZN", "GA", "CD", "HG", "PB", "AG", "AU", "PT", "PD", "RU", "MO", "W", "SN", "TL"];

pub fn one_letter(res_name: &str) -> Option<char> {
    let u = res_name.trim().to_ascii_uppercase();
    AMINO.iter().chain(MODIFIED.iter()).find(|(n, _)| *n == u).map(|(_, c)| *c)
}
pub fn is_amino(res_name: &str) -> bool { one_letter(res_name).is_some() }
pub fn is_nucleotide(res_name: &str) -> bool { NUCLEOTIDE.contains(&res_name.trim().to_ascii_uppercase().as_str()) }
pub fn is_water(res_name: &str) -> bool { WATER.contains(&res_name.trim().to_ascii_uppercase().as_str()) }
pub fn is_metal(element: &str) -> bool { METALS.contains(&element.to_ascii_uppercase().as_str()) }
/// The three-letter name for a one-letter amino acid (for display).
pub fn three_letter(c: char) -> &'static str { AMINO.iter().find(|(_, x)| *x == c).map(|(n, _)| *n).unwrap_or("UNK") }

/// The element of an atom from its name when the file does not say (PDB columns 13-16).
pub fn guess_element(name: &str, hetero: bool) -> String {
    let raw = name; // four columns, unstripped
    let t = raw.trim();
    let digits_lead = t.chars().next().is_some_and(|c| c.is_ascii_digit());
    let letters: String = t.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() { return String::new() }
    // columns 13-14 hold the element, right-justified: " CA " is carbon alpha, "CA  " (hetero) is calcium
    let c13 = raw.chars().next().unwrap_or(' ');
    if hetero && c13.is_ascii_alphabetic() && !digits_lead {
        let two: String = letters.chars().take(2).collect::<String>().to_ascii_uppercase();
        if two.len() == 2 && (is_metal(&two) || ["CL", "BR", "SE", "SI", "AS", "FE", "ZN"].contains(&two.as_str())) { return two }
    }
    letters.chars().next().unwrap().to_ascii_uppercase().to_string()
}

/// Kyte-Doolittle hydropathy of an amino acid (J. Kyte and R. F. Doolittle, J. Mol. Biol. 157, 105-132, 1982, table 1); `None` for a non-standard residue.
pub fn hydropathy(res_name: &str) -> Option<f64> {
    Some(match res_name.trim().to_ascii_uppercase().as_str() {
        "ILE" => 4.5, "VAL" => 4.2, "LEU" => 3.8, "PHE" => 2.8, "CYS" => 2.5, "MET" => 1.9, "ALA" => 1.8, "GLY" => -0.4, "THR" => -0.7, "SER" => -0.8,
        "TRP" => -0.9, "TYR" => -1.3, "PRO" => -1.6, "HIS" => -3.2, "GLU" => -3.5, "GLN" => -3.5, "ASP" => -3.5, "ASN" => -3.5, "LYS" => -3.9, "ARG" => -4.5,
        _ => return None,
    })
}
