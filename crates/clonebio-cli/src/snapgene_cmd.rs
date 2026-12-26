//! `snapgene-history <file> [--history-dir dir]`: the history stored in a SnapGene file as JSON, and (with --history-dir) each earlier
//! version that stores a sequence written there as a GenBank file. Left out of `help` on purpose, like the other recent commands.
use super::{fail, need, Args, CliError, Out};
use clonebio_core::{formats, snapgene};
use serde_json::json;

pub const OPTS: &[&str] = &["history-dir"];

pub fn history_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a SnapGene file")?;
    let path = &a.pos[0];
    let bytes = std::fs::read(path).map_err(|e| fail("READ_FAILED", format!("Could not read {path}: {e}")))?;
    let nodes = snapgene::history(&bytes).map_err(|m| fail("NOT_SNAPGENE", m))?;
    let mut warnings = vec![];
    let mut written = vec![];
    if let Some(dir) = a.get("history-dir").filter(|d| !d.is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| fail("WRITE_FAILED", format!("Could not create {dir}: {e}")))?;
        let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("history").to_string();
        for n in &nodes {
            let Some(d) = &n.doc else { warnings.push(("NO_SEQUENCE".into(), format!("History node {} stores no sequence, so no file was written for it.", n.id))); continue };
            let mut d = d.clone();
            d.name = format!("{stem} (history {})", n.id);
            let out = std::path::Path::new(dir).join(format!("{stem}-history-{}.gb", n.id));
            if out.exists() { return Err(fail("WOULD_OVERWRITE", format!("{} exists; snapgene-history never overwrites a file.", out.display()))) }
            let mut wo = formats::WriteOpts { warnings: Some(Vec::new()), ..Default::default() };
            let text = formats::write_as("gbk", &d, &mut wo).map_err(|m| fail("WRITE_FAILED", m))?;
            std::fs::write(&out, text).map_err(|e| fail("WRITE_FAILED", format!("Could not write {}: {e}", out.display())))?;
            written.push(out.display().to_string());
        }
    }
    Ok(Out { result: json!({"file": path, "nodes": nodes.iter().map(|n| n.summary()).collect::<Vec<_>>(), "written": written}), warnings })
}
