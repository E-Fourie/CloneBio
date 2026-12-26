//! File types CloneBio opens. One list, used by the open dialog, by launches from the operating system, and (checked by a test)
//! by the installer's file associations. Port of `main:electron/extensions.js`.

pub const PRIMARY: [&str; 18] = ["gb", "gbk", "gbff", "genbank", "gp", "fa", "fas", "fasta", "fna", "faa", "prot", "protein", "embl", "ddbj", "gff3", "gff", "dna", "rna"];
/// Plain text is opened from the Open dialog but not registered with the system, which would take every .txt file.
pub const PLAIN: [&str; 5] = ["txt", "seq", "sbol", "rdf", "xml"];
/// Tables (a list of sequences), archives, compressed files and UniProt `.dat` files open from the Open dialog, but a folder holding
/// only these has nothing to show in the folder pane: any spreadsheet or zip would otherwise make every folder look full of sequences.
pub const TABLES: [&str; 6] = ["csv", "tsv", "zip", "bgz", "bgzf", "dat"];
/// Gel photographs, opened in the Gel Image Editor. Not registered with the system either.
pub const IMAGE: [&str; 7] = ["tif", "tiff", "png", "jpg", "jpeg", "bmp", "webp"];
/// 3D structures (PDB and mmCIF, `.gz` for the compressed ones), opened in the Structure Viewer. Not registered with the system.
pub const STRUCTURE: [&str; 6] = ["pdb", "ent", "cif", "mmcif", "pdbx", "gz"];
/// Read-only formats: opened and viewed, never written. A .dna file and a .protein file are other software's own formats, so Save
/// asks where to put a GenBank or GenPept copy instead of writing over them.
/// Alignments (Clustal, Stockholm, PHYLIP), FASTQ reads, GCG, ApE and Geneious files are read too and written by File > Export.
pub const READ_ONLY: [&str; 18] = ["ab1", "scf", "ztr", "ftrs", "xdna", "xprt", "ape", "geneious", "aln", "clustal", "sto", "sth", "phy", "phylip", "fastq", "fq", "gcg", "sp"];

pub fn all() -> Vec<&'static str> { PRIMARY.iter().chain(READ_ONLY.iter()).copied().collect() }
pub fn dialog() -> Vec<&'static str> { all().into_iter().chain(PLAIN).chain(TABLES).chain(IMAGE).chain(STRUCTURE).collect() }
pub fn is_allowed(ext: &str) -> bool { dialog().contains(&ext) }
/// Whether the folder pane lists a file of this extension. Everything the app opens except plain `.txt`, which is rarely a sequence in a
/// project folder (notes, READMEs, logs); a `.txt` still opens from the Open dialog and by direct open.
/// Shown in the folder pane: what opens, except the tables and archives of `TABLES`.
pub fn is_listed(ext: &str) -> bool { is_allowed(ext) && !TABLES.contains(&ext) }
/// (and not `.txt`, see below)
pub fn is_listed_in_folder(ext: &str) -> bool { ext != "txt" && is_listed(ext) }
