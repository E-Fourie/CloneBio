//! Hostile arguments for every MCP tool: garbage JSON of the wrong type, huge / negative / NaN-like numbers, empty and non-ASCII strings,
//! empty and enormous arrays. A tool may refuse an input, but it must answer with an error that says why: never `INTERNAL` (a panic caught
//! by the server), never a hang past the time limit, and the server must still answer afterwards.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

struct Server { child: Child, stdin: Option<ChildStdin>, rx: Receiver<Value>, next: i64 }
impl Server {
    fn start() -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_clonebio")).args(["mcp", "--timeout-s", "8"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || { for l in BufReader::new(out).lines() { let Ok(l) = l else { break }; if let Ok(v) = serde_json::from_str::<Value>(&l) { tx.send(v).ok(); } } });
        Server { child, stdin: Some(stdin), rx, next: 1 }
    }
    fn req(&mut self, method: &str, params: Value) -> Option<Value> {
        let id = self.next; self.next += 1;
        let mut p = params; p["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28"});
        let i = self.stdin.as_mut().unwrap();
        writeln!(i, "{}", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": p})).ok()?; i.flush().ok()?;
        self.rx.recv_timeout(Duration::from_secs(30)).ok()
    }
}
impl Drop for Server { fn drop(&mut self) { let _ = self.child.kill(); } }

fn hostile(ty: &str) -> Vec<Value> {
    let mut v = vec![Value::Null, json!(true), json!({}), json!([]), json!("")];
    match ty {
        "string" => v.extend([json!("héllo wörld 日本語 🧬"), json!("A".repeat(200_000)), json!("ACGT\u{0}ACGT"), json!("   "), json!("\n\n>x\n"), json!("N".repeat(50)), json!("-1")]),
        "integer" | "number" => v.extend([json!(0), json!(-1), json!(-9007199254740993i64), json!(9007199254740993i64), json!(1.0e308), json!(-1.0e308), json!(1.5), json!(u64::MAX), json!(1e-300)]),
        "boolean" => v.extend([json!("true"), json!(1)]),
        "array" => v.extend([json!([null]), json!([[]]), json!(["", ""]), json!([-1, 1e308]), json!(vec!["ACGT"; 3000])]),
        _ => v.extend([json!([1, 2, 3]), json!("x"), json!({"a": {"b": [null]}})]),
    }
    v
}

#[test]
fn no_tool_panics_hangs_or_kills_the_server_on_hostile_arguments() {
    let mut s = Server::start();
    let tools = s.req("tools/list", json!({})).unwrap()["result"]["tools"].as_array().unwrap().clone();
    let mut bad: Vec<String> = vec![];
    let mut calls = 0usize;
    for t in &tools {
        let name = t["name"].as_str().unwrap().to_string();
        let props = t["inputSchema"]["properties"].as_object().cloned().unwrap_or_default();
        // one case per (property, hostile value) with the other required properties left out, plus whole-argument garbage
        let mut cases: Vec<Value> = vec![json!(null), json!([]), json!("x"), json!(42), json!({}), json!({"": 1}), json!({"sequence": null, "x": {"y": [1e308]}})];
        for (k, d) in &props {
            let ty = d["type"].as_str().unwrap_or("object");
            for h in hostile(ty) {
                let mut a = serde_json::Map::new();
                // fill the other properties with plain sensible text so the one under test is reached
                for (k2, d2) in &props { if k2 != k { match d2["type"].as_str() { Some("string") => { a.insert(k2.clone(), json!("ATGGCTAGCGGATCCGAATTC")); } Some("integer") | Some("number") => { a.insert(k2.clone(), json!(10)); } _ => {} } } }
                a.insert(k.clone(), h);
                cases.push(Value::Object(a));
            }
        }
        for args in cases {
            calls += 1;
            let shown = { let t = args.to_string(); if t.len() > 160 { format!("{}…", t.chars().take(160).collect::<String>()) } else { t } };
            let Some(r) = s.req("tools/call", json!({"name": name, "arguments": args})) else { bad.push(format!("{name}: no answer (server died or hung) for {shown}")); s = Server::start(); continue };
            let code = r["result"]["structuredContent"]["error"]["code"].as_str().unwrap_or("").to_string();
            if code == "INTERNAL" { bad.push(format!("{name}: panicked on {shown}")); }
            if code == "TIMEOUT" { bad.push(format!("{name}: ran past the time limit on {shown}")); s = Server::start(); }
            if code == "BUSY" { s = Server::start(); }
        }
    }
    bad.sort(); bad.dedup();
    eprintln!("{calls} hostile calls over {} tools", tools.len());
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}
