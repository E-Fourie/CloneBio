//! The tool table. Each module of tools is a `static` slice of `ToolDef`; `ALL` lists the slices. To add a module (CRISPR, codon
//! optimisation, domestication ...) write its slice in a file of its own, add `mod <name>;` in mod.rs and ONE line to `ALL`.
use super::sandbox::{Sandbox, ToolErr};
use serde_json::Value;
use std::sync::atomic::AtomicBool;

pub struct Limits { pub max_file_bytes: u64, pub max_output_bytes: usize }

/// What a tool may use: the path policy, the limits and the cancel flag (set when the client cancels or the time limit passes;
/// a tool that loops should look at it).
pub struct Ctx { pub sandbox: Sandbox, pub limits: Limits, pub cancel: AtomicBool }

pub struct ToolDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// The JSON Schema of the arguments (built on demand).
    pub schema: fn() -> Value,
    /// True when the tool can create a file (it is then refused unless the server was started with --allow-write).
    pub writes: bool,
    pub run: fn(&Ctx, &Value) -> Result<Value, ToolErr>,
}

/// ───────────────────────── THE EXTENSION POINT ─────────────────────────
/// One line per module of tools. To register a module (one small edit each):
///   1. write `pub static TOOLS: &[ToolDef] = &[ ... ];` in `mcp/<name>.rs` (copy the shape of `mcp/cloning.rs`; helpers in `mcp/tools.rs`);
///   2. add `mod <name>;` beside the others in `mcp/mod.rs`;
///   3. add `super::<name>::TOOLS,` to the list below at its marked slot.
/// `tests::registry_is_valid` and the schema/golden tests in tests/mcp.rs then cover the new tools automatically (unique snake_case
/// names, an object schema with additionalProperties:false, every `required` key declared, a description, writers flagged `writes`).
/// A module that writes a file must set `writes: true` and write only through `Sandbox::write_new`. No network, ever.
pub static ALL: &[&[ToolDef]] = &[
    super::tools::TOOLS,
    super::design::TOOLS,
    super::cloning::TOOLS,
    super::analysis::TOOLS,
    super::outputs::TOOLS,
    super::crispr_extra::TOOLS, // Cas13, prime editing, ICE, amplicon NGS
    super::qpcr::TOOLS,         // qPCR design
    super::lamp::TOOLS,         // LAMP primer design
    super::rna_fold::TOOLS,     // RNA folding
    super::gateway::TOOLS,      // Gateway att sites, BP / LR
    super::snapgene::TOOLS,     // SnapGene file history
    super::motif::TOOLS,        // motif / regex / PROSITE search
    super::docops::TOOLS,       // diff, edit by position, TA / blunt cloning
];

/// Why a set of modules is not acceptable, or None. The server's tests run this on `ALL`.
#[allow(dead_code)] // used by the tests
pub fn problems(modules: &[&[ToolDef]]) -> Vec<String> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for t in modules.iter().flat_map(|m| m.iter()) {
        let n = t.name;
        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') || n.starts_with(|c: char| c.is_ascii_digit()) { out.push(format!("{n}: the name must be snake_case")) }
        if !seen.insert(n) { out.push(format!("{n}: duplicate name")) }
        if t.title.is_empty() || t.description.len() < 20 { out.push(format!("{n}: needs a title and a real description")) }
        let s = (t.schema)();
        if s["type"] != "object" || s["additionalProperties"] != false || !s["properties"].is_object() { out.push(format!("{n}: schema must be an object with additionalProperties:false and properties")) }
        for r in s["required"].as_array().into_iter().flatten().filter_map(|r| r.as_str()) { if s["properties"].get(r).is_none() { out.push(format!("{n}: required key {r} is not a property")) } }
        if t.writes && !(t.description.contains("--allow-write") || t.description.contains("NEW file")) { out.push(format!("{n}: a writing tool must say it needs --allow-write or makes a NEW file")) }
    }
    out
}

pub fn find(name: &str) -> Option<&'static ToolDef> { ALL.iter().flat_map(|m| m.iter()).find(|t| t.name == name) }
pub fn all() -> impl Iterator<Item = &'static ToolDef> { ALL.iter().flat_map(|m| m.iter()) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn noop(_: &Ctx, _: &Value) -> Result<Value, ToolErr> { Ok(json!({})) }
    fn good_schema() -> Value { json!({"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x"], "additionalProperties": false}) }

    #[test]
    fn registry_is_valid() {
        let p = problems(ALL);
        assert!(p.is_empty(), "{p:?}");
    }

    /// The extension point: a module that lands later is one slice and one line in `ALL`. A well-formed one passes, a malformed one is caught.
    #[test]
    fn a_new_module_registers_with_one_slice() {
        static GOOD: &[ToolDef] = &[ToolDef { name: "example_new_tool", title: "Example", description: "An example tool for the extension test.", schema: good_schema, writes: false, run: noop }];
        static BAD: &[ToolDef] = &[
            ToolDef { name: "Bad-Name", title: "", description: "x", schema: || json!({"type": "object", "properties": {}, "required": ["y"]}), writes: false, run: noop },
            ToolDef { name: "write_without_saying", title: "W", description: "Does something with a file, quietly, somewhere.", schema: good_schema, writes: true, run: noop },
        ];
        let mut with_good: Vec<&[ToolDef]> = ALL.to_vec();
        with_good.push(GOOD);
        assert!(problems(&with_good).is_empty());
        let mut with_bad: Vec<&[ToolDef]> = ALL.to_vec();
        with_bad.push(BAD);
        let p = problems(&with_bad);
        assert!(p.iter().any(|m| m.contains("snake_case")) && p.iter().any(|m| m.contains("additionalProperties")) && p.iter().any(|m| m.contains("required key y")) && p.iter().any(|m| m.contains("must say")), "{p:?}");
        // a duplicate of an existing name is caught
        let mut dup: Vec<&[ToolDef]> = ALL.to_vec();
        static DUP: &[ToolDef] = &[ToolDef { name: "translate", title: "T", description: "A duplicate of an existing tool name.", schema: good_schema, writes: false, run: noop }];
        dup.push(DUP);
        assert!(problems(&dup).iter().any(|m| m.contains("duplicate")));
    }
}
