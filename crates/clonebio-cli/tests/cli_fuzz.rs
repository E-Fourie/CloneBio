//! Hostile command lines: every command, with missing arguments, garbage values, huge and negative numbers, non-ASCII, empty and
//! mangled files. The program must exit 0, 1 or 2 with one JSON document on stdout, never crash (a panic exits 101 / a signal).
use std::process::Command;

fn run(args: &[&str]) -> (Option<i32>, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_clonebio")).args(args).output().unwrap();
    (o.status.code(), String::from_utf8_lossy(&o.stdout).to_string())
}

#[test]
fn no_command_crashes_on_hostile_arguments() {
    let dir = std::env::temp_dir().join(format!("clonebio-clifuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let empty = dir.join("empty.gb"); std::fs::write(&empty, b"").unwrap();
    let junk = dir.join("junk.gb"); std::fs::write(&junk, b"LOCUS       x   99999999999 bp DNA circular\nFEATURES\n     gene  join(1..2,\nORIGIN\n 1 acgu\n//\n\xff\xfe\x00").unwrap();
    let uni = dir.join("日本語🧬.fa"); std::fs::write(&uni, ">é\nACGT\n").unwrap();
    let big = dir.join("big.fa"); std::fs::write(&big, format!(">a\n{}\n", "ACGT".repeat(200_000))).unwrap();
    let (e, j, u, b) = (empty.to_str().unwrap(), junk.to_str().unwrap(), uni.to_str().unwrap(), big.to_str().unwrap());
    let out = dir.join("out.gb"); let out = out.to_str().unwrap();
    let nasty: Vec<&str> = vec!["", " ", "-1", "99999999999999999999", "NaN", "inf", "1e999", "é🧬", "../../etc/passwd", "--", "-", "--frame", "--enzymes", ",,,", "a,b,,c"];
    let cmds = ["info", "features", "digest", "tm", "translate", "convert", "formats", "api", "version", "help", "assay", "crispr", "gateway", "snapgene", "mcp-nope", "nonsense"];
    let mut bad = vec![];
    let mut run_case = |args: Vec<&str>| {
        let (code, stdout) = run(&args);
        let ok_code = matches!(code, Some(0) | Some(1) | Some(2));
        let json_ok = stdout.trim().is_empty() && code != Some(0) || serde_json::from_str::<serde_json::Value>(stdout.trim()).is_ok();
        if !ok_code || !json_ok { bad.push(format!("{args:?} -> exit {code:?}, stdout {:?}", stdout.chars().take(100).collect::<String>())); }
    };
    for c in cmds {
        run_case(vec![c]);
        for n in &nasty { run_case(vec![c, n]); run_case(vec![c, n, n]); }
        for f in [e, j, u, b] { run_case(vec![c, f]); run_case(vec![c, f, "--enzymes", "EcoRI,Nope,"]); run_case(vec![c, f, "--frame", "99"]); run_case(vec![c, f, "--frame", "-1"]); run_case(vec![c, f, "--molecule", "protein"]); run_case(vec![c, f, "--partial"]); run_case(vec![c, f, "--strand", "?"]); }
        run_case(vec![c, "ACGTACGTAC", "--preset", "zzz", "--primer-nm", "-5", "--mono-mm", "1e999", "--mg-mm", "NaN", "--dntp-mm", "-1"]);
        run_case(vec![c, "convert", j, out, "--format", "nope"]);
        run_case(vec![c, j, out]); run_case(vec![c, e, out, "--format", "gff3"]);
    }
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
