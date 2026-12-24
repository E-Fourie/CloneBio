//! `gateway-sites` and `gateway-react`: Gateway att sites and BP / LR reactions on the command line (see clonebio_core::gateway).
use super::{fail, need, pick_record, read_docs, usage, Args, CliError, Out};
use clonebio_core::{formats, gateway};
use serde_json::{json, Value};

fn site_json(s: &gateway::AttSite) -> Value {
    json!({"name": s.name, "class": s.class.to_string(), "number": s.number, "strand": s.strand, "start": s.start + 1, "end": s.end,
        "coreStart": s.core_start + 1, "coreEnd": s.core_end, "edits": s.edits, "partial": s.partial, "note": s.note})
}

pub fn sites(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file")?;
    let r = read_docs(&a.pos[0], a)?;
    let d = pick_record(&r.docs, a)?;
    let det = gateway::detect(&gateway::DetectRequest { doc: d.clone() });
    Ok(Out { result: json!({"name": det.name, "length": det.length, "topology": if det.circular { "circular" } else { "linear" },
        "sites": det.sites.iter().map(site_json).collect::<Vec<_>>(),
        "looseCores": det.loose_cores.iter().map(|c| json!({"number": c.number, "strand": c.strand, "coreStart": c.core_start + 1, "coreEnd": c.core_end, "why": c.why})).collect::<Vec<_>>(),
        "notes": det.notes}), warnings: vec![] })
}

fn write_doc(d: &formats::Doc, path: &str) -> Result<(), CliError> {
    let mut wo = formats::WriteOpts { warnings: Some(Vec::new()), ..Default::default() };
    let text = formats::write_as("gbk", d, &mut wo).map_err(|m| fail("WRITE_FAILED", m))?;
    if std::path::Path::new(path).exists() { return Err(fail("WOULD_OVERWRITE", format!("{path} exists; gateway-react never overwrites a file."))) }
    std::fs::write(path, text).map_err(|e| fail("WRITE_FAILED", format!("Could not write {path}: {e}")))
}

/// `gateway-react BP|LR <vector> <insert> [--name n] [--out prefix]`
pub fn react(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 3, "a reaction (BP or LR), a vector file and an insert file")?;
    let rx = a.pos[0].to_uppercase();
    if rx != "BP" && rx != "LR" { return Err(usage("USAGE_VALUE", "The reaction is BP or LR.")) }
    let v = read_docs(&a.pos[1], a)?;
    let i = read_docs(&a.pos[2], a)?;
    let vd = pick_record(&v.docs, a)?.clone();
    let id = pick_record(&i.docs, a)?.clone();
    let res = gateway::react(&gateway::GwRequest { reaction: rx, vector: vd, insert: id, name: a.get("name").map(String::from) });
    if !res.ok { return Err(fail("GATEWAY_FAILED", res.errors.join(" "))) }
    let mut written = vec![];
    if let Some(prefix) = a.get("out") {
        for (d, tag) in [(res.product.as_ref(), "product"), (res.byproduct.as_ref(), "byproduct")] {
            if let Some(d) = d { let p = format!("{prefix}-{tag}.gb"); write_doc(d, &p)?; written.push(p) }
        }
    }
    let warnings = res.warnings.iter().map(|w| ("GATEWAY".to_string(), w.clone())).collect();
    let seqs = |d: &Option<formats::Doc>| d.as_ref().map(|d| json!({"name": d.name, "length": d.seq.len(), "topology": if d.circular { "circular" } else { "linear" }}));
    Ok(Out { result: json!({"reaction": res.reaction, "product": seqs(&res.product), "byproduct": seqs(&res.byproduct),
        "vectorSites": res.vector_sites.iter().map(site_json).collect::<Vec<_>>(), "insertSites": res.insert_sites.iter().map(site_json).collect::<Vec<_>>(),
        "productSites": res.product_sites.iter().map(site_json).collect::<Vec<_>>(), "byproductSites": res.byproduct_sites.iter().map(site_json).collect::<Vec<_>>(),
        "checks": res.checks, "selection": res.selection, "insertLength": res.insert_length, "notes": res.notes, "written": written,
        "productSequence": if a.get("out").is_none() { res.product.as_ref().map(|d| d.seq.clone()) } else { None }}), warnings })
}
