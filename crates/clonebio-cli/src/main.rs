//! The clonebio command line: a port of main:bin/clonebio.js. Every run prints exactly one JSON document on standard output:
//!   { "ok": true,  "command": "...", "result": { ... }, "warnings": [ { "code", "message" } ] }
//!   { "ok": false, "command": "...", "error": { "code", "message" }, "warnings": [] }
//! Exit codes: 0 done, 1 the input could not be used, 2 the command line itself is wrong.
//! Positions in the output are 1-based and inclusive.
mod mcp;
use clonebio_core::{coords, digest as digestmod, dna, enzymelists, formats, location as loc, scripting, so, thermo};
// The crispr-* commands are not listed in `help`: the golden test compares that text with the JavaScript CLI, which has no such commands.
// Likewise qpcr, lamp and rna-fold (assay design, see assay_cmd.rs).
mod crispr_cmd;
mod assay_cmd;
// gateway-sites and gateway-react are not listed in `help` either, for the same reason.
mod gateway_cmd;
mod snapgene_cmd;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct CliError { code: &'static str, message: String, exit: i32 }
fn fail(code: &'static str, message: impl Into<String>) -> CliError { CliError { code, message: message.into(), exit: 1 } }
fn usage(code: &'static str, message: impl Into<String>) -> CliError { CliError { code, message: message.into(), exit: 2 } }

// plasmid-check and mcp are not listed here: the help text is held identical to main:bin/clonebio.js (cli_golden); see docs/AGENT.md
const HELP: [&str; 12] = [
    "clonebio <command> [arguments]",
    "  info <file>                            name, topology, length, GC, feature counts, header summary (every record)",
    "  features <file>                        every feature with type, location, 1-based span, Sequence Ontology term, qualifiers",
    "  digest <file> --enzymes A,B [--partial]  fragments and cut positions of a virtual digest",
    "  tm <seq> [--preset id] [--primer-nm n] [--mono-mm n] [--mg-mm n] [--dntp-mm n]   melting temperature with its assumptions",
    "  translate <seq-or-file> [--frame 0|1|2] [--strand + | -]",
    "  convert <in> <out> [--format id]       write the file in another format; warnings say what could not be kept",
    "  formats                                the formats convert can write",
    "  api                                    the names and arities of the scripting object (docs/SCRIPTING.md)",
    "  version",
    "  (info, features, digest, translate, convert) --molecule dna|protein   settles a sequence too short to tell; the command line never asks",
    "Output is one JSON document. Exit code 0 done, 1 input unusable, 2 usage error.",
];

fn allowed(command: &str) -> &'static [&'static str] {
    match command {
        "info" | "features" => &["record", "molecule"],
        "digest" => &["enzymes", "partial", "record", "molecule"],
        "tm" => &["preset", "primer-nm", "mono-mm", "mg-mm", "dntp-mm"],
        "translate" => &["frame", "strand", "record", "molecule"],
        "convert" => &["format", "record", "molecule", "namespace"],
        "formats" => &["all"],
        "crispr-guides" => &["nuclease", "pam", "pam-side", "spacer", "vector", "all", "min-gc", "max-gc", "max-stem", "allow-poly-t", "record", "molecule"],
        "crispr-offtargets" => &["guide", "max-mm", "pam", "record", "molecule"],
        "crispr-genome" => &["guide", "max-mm", "dna-bulges", "rna-bulges", "circular", "nuclease", "pam", "pam-side", "spacer"],
        "crispr-cas13" => &["enzyme", "spacer", "require-pfs", "min-gc", "max-gc", "max-mm", "top", "dr", "overhang-top", "overhang-bottom", "others", "record", "molecule"],
        "crispr-prime" => &["pos", "ref-len", "new", "pam", "pbs", "rtt-homology", "max-designs", "max-nick-distance", "motif", "vector", "record", "molecule"],
        "crispr-ice" => &["guide", "donor", "max-del", "max-ins", "window", "cut-from-pam"],
        "crispr-amplicon" => &["ref", "guide", "cut-site", "donor", "window", "min-q", "max-reads", "out", "record", "molecule"],
        "qpcr" => assay_cmd::QPCR_OPTS,
        "lamp" => assay_cmd::LAMP_OPTS,
        "rna-fold" => assay_cmd::FOLD_OPTS,
        "snapgene-history" => snapgene_cmd::OPTS,
        "gateway-sites" => &["record", "molecule"],
        "gateway-react" => &["record", "molecule", "name", "out"],
        "plasmid-check" => &["record", "molecule", "linear", "min-depth", "min-fraction", "min-identity", "max-reads"],
        _ => &[],
    }
}

struct Args { pos: Vec<String>, opt: Vec<(String, String)> }
impl Args {
    fn get(&self, k: &str) -> Option<&str> { self.opt.iter().rev().find(|(x, _)| x == k).map(|(_, v)| v.as_str()) }
    /// JS truthiness of an option value (absent and empty are false).
    fn truthy(&self, k: &str) -> bool { self.get(k).is_some_and(|v| !v.is_empty()) }
}

fn parse_args(command: &str, argv: &[String]) -> Result<Args, CliError> {
    let ok = allowed(command);
    let (mut pos, mut opt) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a == "--" { pos.extend(argv[i + 1..].iter().cloned()); break }
        let b = a.as_bytes();
        if b.len() >= 3 && &b[..2] == b"--" && b[2] != b'-' {
            let (key, val) = match a.find('=') { Some(e) => (&a[2..e], Some(a[e + 1..].to_string())), None => (&a[2..], None) };
            if !ok.contains(&key) { return Err(usage("USAGE_OPTION", format!("The option --{key} is not used by \"{command}\"."))) }
            if matches!(key, "partial" | "all" | "allow-poly-t" | "circular" | "linear") { opt.push((key.to_string(), "true".to_string())) }
            else if let Some(v) = val { opt.push((key.to_string(), v)) }
            else if i + 1 < argv.len() { i += 1; opt.push((key.to_string(), argv[i].clone())) }
            else { return Err(usage("USAGE_VALUE", format!("The option --{key} needs a value."))) }
        } else { pos.push(a.clone()) }
        i += 1;
    }
    Ok(Args { pos, opt })
}

fn molecule_opt(v: &str) -> Result<&'static str, CliError> {
    match v.to_lowercase().as_str() {
        "dna" => Ok("DNA"),
        "protein" => Ok("protein"),
        _ => Err(usage("USAGE_VALUE", format!("The option --molecule needs dna or protein, not \"{v}\"."))),
    }
}
fn need(pos: &[String], n: usize, what: &str) -> Result<(), CliError> {
    if pos.len() < n { return Err(usage("USAGE_ARGUMENT", format!("Missing {what}."))) }
    if pos.len() > n { return Err(usage("USAGE_ARGUMENT", format!("Unexpected extra argument \"{}\".", pos[n]))) }
    Ok(())
}
fn number_opt(a: &Args, key: &str) -> Result<Option<f64>, CliError> {
    let Some(s) = a.get(key) else { return Ok(None) };
    let v = thermo::js_string_to_number(s);
    if !v.is_finite() || v < 0.0 { return Err(usage("USAGE_VALUE", format!("The option --{key} needs a number, not \"{s}\"."))) }
    Ok(Some(v))
}

/// A JS number: whole values print without a decimal point.
fn num(x: f64) -> Value {
    if !x.is_finite() { return Value::Null }
    if x.fract() == 0.0 && x.abs() < 9e15 { return json!(x as i64) }
    json!(x)
}
fn round(x: f64, d: i32) -> Value {
    if !x.is_finite() { return Value::Null }
    let p = 10f64.powi(d);
    num(thermo::js_round(x * p) / p)
}
fn opt_s(s: Option<&str>) -> Value { s.map_or(Value::Null, |s| json!(s)) }

type Warns = Vec<(String, String)>;
fn warns_json(w: &Warns) -> Value { Value::Array(w.iter().map(|(c, m)| json!({"code": c, "message": m})).collect()) }
struct Out { result: Value, warnings: Warns }

fn base_name(p: &str) -> String {
    Path::new(p).file_name().map_or_else(|| p.to_string(), |s| s.to_string_lossy().into_owned())
}
fn is_file(f: &str) -> bool { std::fs::metadata(f).is_ok_and(|m| m.is_file()) }

fn read_docs(file: &str, a: &Args) -> Result<formats::Parsed, CliError> {
    let bytes = std::fs::read(file).map_err(|e| fail("READ_FAILED", format!("Could not read {file}: {}", if e.kind() == std::io::ErrorKind::NotFound { "no such file.".to_string() } else { e.to_string() })))?;
    let molecule = match a.get("molecule") { Some(m) => Some(molecule_opt(m)?), None => None };
    let r = formats::parse(&base_name(file), &bytes, molecule).map_err(|m| fail("PARSE_FAILED", m))?;
    if r.docs.is_empty() {
        return Err(fail("NO_RECORDS", format!("No sequence records were found in {file}{}", if r.format == "trace" { " (a trace file; the command line reads sequence files)." } else { "." })));
    }
    Ok(r)
}
fn pick_record<'a>(docs: &'a [formats::Doc], a: &Args) -> Result<&'a formats::Doc, CliError> {
    let i = match a.get("record") { None => 1.0, Some(s) => thermo::js_string_to_number(s) };
    if !(i.is_finite() && i.fract() == 0.0 && i >= 1.0 && i <= docs.len() as f64) {
        return Err(usage("USAGE_VALUE", format!("--record must be a whole number from 1 to {}.", docs.len())));
    }
    Ok(&docs[i as usize - 1])
}
fn doc_warnings<'a>(docs: impl IntoIterator<Item = &'a formats::Doc>) -> Warns {
    let docs: Vec<&formats::Doc> = docs.into_iter().collect();
    let many = docs.len() > 1;
    let mut out = Vec::new();
    for d in &docs {
        for w in d.meta.warnings.iter().flatten() {
            out.push((w.code.clone(), if many { format!("{}: {}", d.name, w.message) } else { w.message.clone() }));
        }
    }
    out
}

fn span(f: &formats::Feature, n: i64) -> (Value, Value, i64) {
    let parts: Vec<loc::Part> = loc::physical_parts(&f.locations, n).into_iter().filter(|p| !loc::is_site(p)).collect();
    if parts.is_empty() {
        return match f.locations.first() { Some(p) => (json!(p.from), json!(p.from), 0), None => (Value::Null, Value::Null, 0) };
    }
    let lo = parts.iter().map(|p| p.from).min().unwrap();
    let hi = parts.iter().map(|p| p.to).fold(0, i64::max);
    let first = coords::to_gff(coords::Range { from: lo, to: hi }).unwrap_or(coords::OneBased { start: lo + 1, end: hi });
    (json!(first.start), json!(first.end), parts.iter().map(|p| p.to - p.from).sum())
}

fn info(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file")?;
    let r = read_docs(&a.pos[0], a)?;
    let mut items = Vec::new();
    for d in &r.docs {
        let mut counts: std::collections::BTreeMap<&str, i64> = Default::default();
        for f in &d.features { *counts.entry(f.r#type.as_str()).or_insert(0) += 1 }
        let types: Map<String, Value> = counts.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        let m = &d.meta;
        let dot = |s: &Option<String>| s.as_deref().filter(|s| !s.is_empty() && *s != ".").map(String::from);
        items.push(json!({
            "name": d.name, "molecule": d.molecule, "topology": if d.circular { "circular" } else { "linear" },
            "length": d.seq.encode_utf16().count(),
            "gc": if d.molecule == "protein" { Value::Null } else { round(dna::gc_fraction(&d.seq), 4) },
            "features": d.features.len(), "featureTypes": types,
            "definition": opt_s(dot(&m.definition).as_deref()), "accession": opt_s(dot(&m.accession).as_deref()),
            "version": opt_s(m.version.as_deref().filter(|s| !s.is_empty())),
        }));
    }
    Ok(Out { result: json!({"format": r.format, "records": items.len(), "items": items}), warnings: doc_warnings(&r.docs) })
}

fn features(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file")?;
    let r = read_docs(&a.pos[0], a)?;
    let docs: Vec<&formats::Doc> = if a.get("record").is_none() { r.docs.iter().collect() } else { vec![pick_record(&r.docs, a)?] };
    let mut items = Vec::new();
    for d in &docs {
        let n = d.seq.encode_utf16().count() as i64;
        let fs: Vec<Value> = d.features.iter().map(|f| {
            let (s, e, l) = span(f, n);
            json!({
                "type": f.r#type, "name": f.name, "strand": f.strand,
                "location": loc::format_insdc(&f.locations, f.loc_op.as_deref(), f.remote.as_deref(), n, d.circular, None),
                "start": s, "end": e, "length": l,
                "soTerm": opt_s(so::term_for_key(&f.r#type)), "soAccession": opt_s(so::accession_for_key(&f.r#type)),
                "qualifiers": serde_json::to_value(&f.qualifiers).unwrap_or(Value::Null),
            })
        }).collect();
        items.push(json!({"name": d.name, "features": fs}));
    }
    Ok(Out { result: json!({"format": r.format, "records": items.len(), "items": items}), warnings: doc_warnings(docs.iter().copied()) })
}

fn digest(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file")?;
    if !a.truthy("enzymes") { return Err(usage("USAGE_ARGUMENT", "digest needs --enzymes, for example --enzymes EcoRI,HindIII.")) }
    let r = read_docs(&a.pos[0], a)?;
    let d = pick_record(&r.docs, a)?;
    digest_doc(d, doc_warnings(&r.docs), a)
}

/// The digest of a record already read (the command line and the MCP server share it).
fn digest_doc(d: &formats::Doc, mut warnings: Warns, a: &Args) -> Result<Out, CliError> {
    if d.molecule == "protein" { return Err(fail("NOT_DNA", "A protein cannot be digested.")) }
    let want = enzymelists::parse(a.get("enzymes"));
    if want.names.is_empty() { return Err(fail("NO_ENZYMES", format!("None of the enzyme names is known: {}.", want.unknown.join(", ")))) }
    // --blocked-by-methylation skip leaves the Dam/Dcm-blocked sites uncut; --no-dam / --no-dcm treat DNA from a dam- / dcm- strain
    let skip_blocked = match a.get("blocked-by-methylation") { None | Some("flag") => false, Some("skip") => true, Some(o) => return Err(fail("BAD_ARGUMENT", format!("--blocked-by-methylation is flag or skip, not \"{o}\"."))) };
    let opts = digestmod::DigestOpts { partial: a.get("partial").is_some(), skip_blocked, dam: a.get("no-dam").is_none(), dcm: a.get("no-dcm").is_none() };
    let res = digestmod::digest(&d.seq, d.circular, &want.names, opts);
    let n = d.seq.encode_utf16().count() as i64;
    let end = |e: &Option<digestmod::End>| e.as_ref().map_or(Value::Null, |e| json!({"kind": e.kind, "nt": e.nt, "bases": e.bases}));
    let mut unknown = want.unknown.clone();
    for u in &res.unknown { if !want.unknown.contains(u) { unknown.push(u.clone()) } }
    let frags: Vec<Value> = res.fragments.iter().map(|f| json!({
        "start": f.from + 1, "end": if f.to == 0 { n } else { f.to }, "length": f.length,
        "wraps": f.from >= f.to && !f.uncut.unwrap_or(false),
        "leftEnzyme": f.left_enzyme, "rightEnzyme": f.right_enzyme, "leftEnd": end(&f.left_end), "rightEnd": end(&f.right_end),
    })).collect();
    warnings.extend(res.notes.iter().map(|m| ("DIGEST_NOTE".to_string(), m.clone())));
    Ok(Out {
        result: json!({
            "record": d.name, "length": n, "topology": if d.circular { "circular" } else { "linear" }, "enzymes": want.names, "unknownEnzymes": unknown,
            "perEnzyme": res.per_enzyme.iter().map(|p| match p.blocked { Some(b) => json!({"name": p.name, "sites": p.sites, "blockedByMethylation": b}), None => json!({"name": p.name, "sites": p.sites}) }).collect::<Vec<_>>(),
            "cuts": res.cuts.iter().map(|c| json!({"after": c.pos, "enzymes": c.enzymes, "flags": c.flags})).collect::<Vec<_>>(),
            "fragments": frags, "notes": res.notes,
        }),
        warnings,
    })
}

fn tm(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a sequence")?;
    let mut cond = Map::new();
    if let Some(name) = a.get("preset") {
        let p = if name == "custom" { None } else { thermo::presets().get(name) };
        let Some(p) = p else {
            let ids = ["generic-taq", "generic-taq-highmg", "generic-proofreading", "reference-1M"];
            return Err(usage("USAGE_VALUE", format!("Unknown preset \"{name}\". Presets: {}.", ids.join(", "))));
        };
        cond.insert("preset".into(), json!(p.id));
        for (k, v) in [("mono_mM", p.mono_mm), ("mg_mM", p.mg_mm), ("dntp_mM", p.dntp_mm), ("primer_nM", p.primer_nm)] {
            if let Some(v) = v { cond.insert(k.into(), json!(v)); }
        }
    }
    for (o, k) in [("primer-nm", "primer_nM"), ("mono-mm", "mono_mM"), ("mg-mm", "mg_mM"), ("dntp-mm", "dntp_mM")] {
        if let Some(v) = number_opt(a, o)? { cond.insert(k.into(), json!(v)); }
    }
    let r = thermo::tm(&a.pos[0], &Value::Object(cond), &thermo::TmOpts::default());
    if !r.tm.is_finite() {
        let w = r.warnings.join(" ");
        return Err(fail("TM_UNAVAILABLE", if w.is_empty() { "No melting temperature could be calculated.".to_string() } else { w }));
    }
    let words = thermo::describe_conditions(&serde_json::to_value(&r.conditions).unwrap(), Some(&r), None);
    let c = &r.conditions;
    Ok(Out {
        result: json!({
            "sequence": r.parts.seq, "length": r.parts.seq.encode_utf16().count(), "tm": round(r.tm, 2), "unit": "degC", "model": r.model, "preset": c.preset,
            "conditions": {"mono_mM": num(c.mono_mm), "mg_mM": num(c.mg_mm), "dntp_mM": num(c.dntp_mm), "primer_nM": num(c.primer_nm)},
            "energies": {"dH_kcal_per_mol": round(r.energies.dh, 2), "dS_cal_per_K_mol": round(r.energies.ds, 2), "dG37_kcal_per_mol": round(r.energies.dg37, 2)},
            "footer": words.footer, "assumptions": r.assumptions,
        }),
        warnings: r.warnings.iter().map(|m| ("TM_WARNING".to_string(), m.clone())).collect(),
    })
}

fn translate(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a sequence or a file")?;
    let frame = match a.get("frame") { None => 0.0, Some(s) => thermo::js_string_to_number(s) };
    if !(frame == 0.0 || frame == 1.0 || frame == 2.0) { return Err(usage("USAGE_VALUE", "--frame must be 0, 1 or 2.")) }
    let frame = frame as usize;
    if let Some(s) = a.get("strand") { if s != "+" && s != "-" { return Err(usage("USAGE_VALUE", "--strand must be + or -.")) } }
    let (letters, mut warnings, molecule) = if is_file(&a.pos[0]) {
        let r = read_docs(&a.pos[0], a)?;
        (r.docs[0].seq.clone(), doc_warnings(&r.docs), Some(r.docs[0].molecule.clone()))
    } else { (a.pos[0].clone(), Vec::new(), None) };
    if molecule.as_deref() == Some("protein") { return Err(fail("NOT_DNA", "That record is a protein; there is nothing to translate.")) }
    let c = dna::clean_dna_with(&letters, dna::CleanOpts { gaps_as_n: true, rna: true });
    if c.seq.is_empty() { return Err(fail("EMPTY", "There are no nucleotide letters to translate.")) }
    if c.invalid > 0 {
        warnings.push(("SEQ_INVALID".into(), format!("{} letter{} that are not nucleotide codes were read as N.", c.invalid, if c.invalid == 1 { "" } else { "s" })));
    }
    if c.mixed_ut == Some(true) { warnings.push(("SEQ_RNA_MIX".into(), "The sequence has both T and U; U was read as T.".into())) }
    let minus = a.get("strand") == Some("-");
    let template = if minus { dna::reverse_complement(&c.seq) } else { c.seq.clone() };
    let protein = dna::translate(&template, frame);
    Ok(Out { result: json!({"strand": if minus { "-" } else { "+" }, "frame": frame, "nucleotides": c.seq.len(), "residues": protein.chars().count(), "protein": protein, "geneticCode": "standard (table 1)"}), warnings })
}

/// path.resolve: absolute and lexically normalised.
fn resolve(p: &str) -> PathBuf {
    let abs = if Path::new(p).is_absolute() { PathBuf::from(p) } else { std::env::current_dir().unwrap_or_default().join(p) };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::ParentDir => { out.pop(); }
            std::path::Component::CurDir => {}
            c => out.push(c.as_os_str()),
        }
    }
    out
}
fn ext_of(p: &str) -> String {
    let b = base_name(p);
    match b.rfind('.') { Some(i) if i > 0 => b[i + 1..].to_lowercase(), _ => String::new() }
}

fn convert(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 2, "an input file and an output file")?;
    let (in_file, out_file) = (&a.pos[0], &a.pos[1]);
    if resolve(in_file) == resolve(out_file) { return Err(fail("SAME_FILE", "The output file is the input file; convert never overwrites its input.")) }
    let r = read_docs(in_file, a)?;
    let ext = ext_of(out_file);
    // The formats of `interchange::EXPORT_FORMATS` (BED, SBOL 2 and 3, ApE, xdna, GTF, CSV, FASTQ, GCG, alignments) are written from here;
    // the formats of SAVE_FORMATS go through `write_as`. A format named with --format wins; otherwise a SAVE_FORMATS extension does.
    let want = if a.truthy("format") { a.get("format").unwrap().to_string() } else { ext.clone() };
    let export_id = if a.truthy("format") { clonebio_core::interchange::export_format(&want).map(|f| f.id) }
        else if formats::SAVE_FORMATS.iter().any(|f| f.exts.contains(&ext.as_str())) { None }
        else { clonebio_core::interchange::export_format_for_ext(&ext).map(|f| f.id) };
    if let Some(id) = export_id {
        let f = clonebio_core::interchange::export_format(id).unwrap();
        let picked = if f.multi && a.get("record").is_none() { r.docs.clone() } else { vec![pick_record(&r.docs, a)?.clone()] };
        let x = clonebio_core::interchange::export(id, &picked, a.get("namespace")).map_err(|m| fail("WRITE_FAILED", m))?;
        let bytes = x.bytes();
        let tmp = format!("{out_file}.tmp-{}", std::process::id());
        if let Err(e) = std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(&tmp, out_file)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(fail("WRITE_FAILED", format!("Could not write {out_file}: {e}")));
        }
        let mut warnings = doc_warnings(&r.docs);
        for n in &x.notes { warnings.push(("EXPORT_NOTE".into(), n.clone())) }
        if !f.multi && r.docs.len() > 1 && a.get("record").is_none() { warnings.push(("RECORDS_SKIPPED".into(), format!("The file has {} records; only the first was converted (use --record n for another).", r.docs.len()))) }
        let d = &picked[0];
        return Ok(Out { result: json!({"input": base_name(in_file), "inputFormat": r.format, "output": base_name(out_file), "outputFormat": id, "record": d.name, "records": picked.len(), "bytes": bytes.len(), "features": d.features.len()}), warnings });
    }
    let ids = || formats::SAVE_FORMATS.iter().map(|f| f.id).collect::<Vec<_>>().join(", ");
    let fmt = if a.truthy("format") {
        let id = a.get("format").unwrap();
        formats::SAVE_FORMATS.iter().find(|f| f.id == id)
    } else { formats::SAVE_FORMATS.iter().find(|f| f.exts.contains(&ext.as_str())) };
    let Some(fmt) = fmt else {
        return Err(fail("FORMAT_UNKNOWN", if a.truthy("format") { format!("Unknown format \"{}\". Formats: {}.", a.get("format").unwrap(), ids()) }
            else { format!("The extension \".{ext}\" is not a format convert can write; give --format ({}).", ids()) }));
    };
    let d = pick_record(&r.docs, a)?;
    let mut warnings = doc_warnings(&r.docs);
    if r.docs.len() > 1 && a.get("record").is_none() {
        warnings.push(("RECORDS_SKIPPED".into(), format!("The file has {} records; only the first was converted (use --record n for another).", r.docs.len())));
    }
    let mut wo = formats::WriteOpts { warnings: Some(Vec::new()), ..Default::default() };
    let text = formats::write_bytes_as(fmt.id, d, &mut wo).map_err(|m| fail("WRITE_FAILED", m))?;
    for w in wo.warnings.unwrap_or_default() { warnings.push((w.code, w.message)) }
    let tmp = format!("{out_file}.tmp-{}", std::process::id());
    let written = std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, out_file));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("WRITE_FAILED", format!("Could not write {out_file}: {e}")));
    }
    Ok(Out { result: json!({"input": base_name(in_file), "inputFormat": r.format, "output": base_name(out_file), "outputFormat": fmt.id, "record": d.name, "bytes": text.len(), "features": d.features.len()}), warnings })
}

/// Whole-plasmid check of FASTQ text against a record (the command line and the MCP server share it).
fn plasmid_check_doc(d: &formats::Doc, fastq: &str, a: &Args) -> Result<Out, CliError> {
    use clonebio_core::plasmidcheck as pc;
    if d.molecule == "protein" { return Err(fail("NOT_DNA", "A protein cannot be checked against reads.")) }
    let mut o = pc::CheckOpts { circular: d.circular && a.get("linear").is_none(), ..Default::default() };
    if let Some(v) = number_opt(a, "min-depth")? { o.min_depth = v as usize }
    if let Some(v) = number_opt(a, "min-fraction")? { if !(v > 0.5 && v <= 1.0) { return Err(usage("USAGE_VALUE", "--min-fraction must be above 0.5 and at most 1.")) } o.min_fraction = v }
    if let Some(v) = number_opt(a, "min-identity")? { if v > 1.0 { return Err(usage("USAGE_VALUE", "--min-identity is a fraction from 0 to 1.")) } o.min_identity = v }
    if let Some(v) = number_opt(a, "max-reads")? { o.max_reads = (v as usize).max(1) }
    let reads = pc::reads_from_fastq(fastq, 5_000_000).map_err(|m| fail("PARSE_FAILED", m))?;
    if reads.is_empty() { return Err(fail("NO_RECORDS", "No reads were found in the read file.")) }
    let rep = pc::check(&d.seq, &reads, &o);
    let mut v = serde_json::to_value(&rep).unwrap();
    if let Some(m) = v.as_object_mut() { m.remove("depth"); m.insert("record".into(), json!(d.name)); }
    Ok(Out { result: v, warnings: Vec::new() })
}

fn plasmid_check(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 2, "a reference file and a FASTQ read file")?;
    let r = read_docs(&a.pos[0], a)?;
    let d = pick_record(&r.docs, a)?;
    let text = std::fs::read(&a.pos[1]).map_err(|e| fail("READ_FAILED", format!("Could not read {}: {e}", a.pos[1])))?;
    let text = String::from_utf8_lossy(&text);
    let mut out = plasmid_check_doc(d, &text, a)?;
    out.warnings = doc_warnings(&r.docs);
    Ok(out)
}

/// `formats` lists what Save writes (pinned by the golden files); `formats --all` adds the Export formats `convert` also writes.
fn formats_cmd(a: &Args) -> Out {
    let mut list: Vec<Value> = formats::SAVE_FORMATS.iter().map(|f| json!({"id": f.id, "label": f.label, "extensions": f.exts, "nucleotideOnly": f.dna_only, "proteinOnly": f.protein_only})).collect();
    if a.get("all").is_some() { list.extend(clonebio_core::interchange::EXPORT_FORMATS.iter().map(|f| json!({"id": f.id, "label": f.label, "extensions": f.exts, "nucleotideOnly": f.nucleotide_only, "proteinOnly": false}))) }
    Out { result: json!({"formats": list}), warnings: vec![] }
}

fn run(argv: &[String]) -> (i32, String) {
    let command = match argv.first().map(String::as_str) {
        None | Some("--help") | Some("-h") => "help",
        Some("--version") | Some("-v") => "version",
        Some(c) => c,
    }.to_string();
    let done = |obj: Value, code: i32| (code, serde_json::to_string(&obj).unwrap() + "\n");
    let outcome = std::panic::catch_unwind(|| -> Result<Out, CliError> {
        let rest = if argv.is_empty() { &[][..] } else { &argv[1..] };
        match command.as_str() {
            "info" | "features" | "digest" | "tm" | "translate" | "convert" | "plasmid-check" | "crispr-guides" | "crispr-offtargets" | "crispr-genome" | "crispr-cas13" | "crispr-prime" | "crispr-ice" | "crispr-amplicon" | "qpcr" | "lamp" | "rna-fold" | "gateway-sites" | "gateway-react" | "snapgene-history" | "formats" | "api" | "help" | "version" => {}
            _ => return Err(usage("USAGE_COMMAND", format!("Unknown command \"{command}\". Run \"clonebio help\"."))),
        }
        let a = parse_args(&command, rest)?;
        match command.as_str() {
            "info" => info(&a),
            "features" => features(&a),
            "digest" => digest(&a),
            "tm" => tm(&a),
            "translate" => translate(&a),
            "convert" => convert(&a),
            "crispr-guides" => crispr_cmd::guides(&a),
            "crispr-offtargets" => crispr_cmd::offtargets(&a),
            "crispr-genome" => crispr_cmd::genome_scan(&a),
            "crispr-cas13" => crispr_cmd::cas13_cmd(&a),
            "crispr-prime" => crispr_cmd::prime_cmd(&a),
            "crispr-ice" => crispr_cmd::ice_cmd(&a),
            "crispr-amplicon" => crispr_cmd::amplicon_cmd(&a),
            "qpcr" => assay_cmd::qpcr_cmd(&a),
            "lamp" => assay_cmd::lamp_cmd(&a),
            "rna-fold" => assay_cmd::rna_fold_cmd(&a),
            "snapgene-history" => snapgene_cmd::history_cmd(&a),
            "gateway-sites" => gateway_cmd::sites(&a),
            "gateway-react" => gateway_cmd::react(&a),
            "plasmid-check" => plasmid_check(&a),
            "formats" => Ok(formats_cmd(&a)),
            "api" => Ok(Out { result: scripting::describe(), warnings: vec![] }),
            "help" => Ok(Out { result: json!({"usage": &HELP[..]}), warnings: vec![] }),
            _ => Ok(Out { result: json!({"version": VERSION}), warnings: vec![] }),
        }
    });
    match outcome {
        Ok(Ok(o)) => done(json!({"ok": true, "command": command, "result": o.result, "warnings": warns_json(&o.warnings)}), 0),
        Ok(Err(e)) => done(json!({"ok": false, "command": command, "error": {"code": e.code, "message": e.message}, "warnings": []}), e.exit),
        Err(p) => {
            let m = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            done(json!({"ok": false, "command": command, "error": {"code": "INTERNAL", "message": m}, "warnings": []}), 1)
        }
    }
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if argv.first().map(String::as_str) == Some("mcp") { std::process::exit(mcp::main(&argv[1..])) }
    let (code, out) = run(&argv);
    use std::io::Write;
    let _ = std::io::stdout().write_all(out.as_bytes());
    let _ = std::io::stdout().flush();
    std::process::exit(code);
}
