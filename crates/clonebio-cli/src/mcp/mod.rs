//! `clonebio mcp`: a local Model Context Protocol server over standard input and output (newline-delimited JSON-RPC 2.0), so the
//! user's own AI client can call CloneBio's functions. No network, no telemetry, no keys; read-only unless `--allow-write`;
//! files only inside the `--root` folders (docs/AGENT.md).
//!
//! Protocol: the current revision, 2026-07-28 (stateless: every request carries `_meta."io.modelcontextprotocol/protocolVersion"`,
//! `server/discover` describes the server), and, for clients that still open with `initialize`, the earlier revisions
//! 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 (tools only, which all of them share).
/// `serde_json::to_value` with the server's error (a macro, so the crate needs no direct serde dependency).
macro_rules! to_json { ($v:expr) => { serde_json::to_value($v).map_err(|e| super::sandbox::err("INTERNAL", e.to_string())) }; }
pub mod registry;
pub mod sandbox;
pub mod tools;
mod analysis;
mod cloning;
mod crispr_extra;
mod design;
mod docops;
mod ext;
mod gateway;
mod lamp;
mod motif;
mod outputs;
mod qpcr;
mod rna_fold;
mod snapgene;

use registry::{Ctx, Limits};
use sandbox::Sandbox;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub const MODERN: &str = "2026-07-28";
pub const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
#[allow(dead_code)] // not called today; kept as part of the module's helper set
const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// One message may not be longer than this (bytes).
const MAX_MESSAGE: usize = 64 * 1024 * 1024;
/// Tool calls that the client abandoned but whose thread has not finished; at this many new calls are refused.
const MAX_ABANDONED: usize = 2;

pub struct Config { pub roots: Vec<String>, pub allow_write: bool, pub timeout: Duration, pub max_file_mb: u64, pub max_output_kb: usize }

const INSTRUCTIONS: &str = "CloneBio tools for molecular cloning, everything local: read sequence files and structures; restriction sites, digests, gels; primer design, Tm, PCR; Gibson, Golden Gate and restriction cloning design; CRISPR guides and off-targets, Cas13 and prime-editing design, Sanger (ICE) and amplicon-NGS editing analysis; qPCR and LAMP design; RNA folding; Gateway att sites and BP/LR; SnapGene file history; motif, regex and PROSITE search; record diff and edit by position; TA/blunt cloning; codon optimisation, Golden Gate domestication, synthesis screening; mutagenesis; alignment, trees, proteins; Sanger verification and whole-plasmid checks from reads; order sheets and protocol cards. Use list_reference for the ids other tools accept. Files can only be read from the folder(s) the user allowed (give paths inside them); tools that write a file are separate, say so, and need the user to have started the server with --allow-write; they never replace a file. Lists are capped: look at `truncated` and the `...Total` fields, and ask for less or raise `limit`. Positions are 1-based and inclusive unless a tool says otherwise. Results are calculations from the inputs given: say what was assumed.";

fn usage() -> &'static str {
    "clonebio mcp --root <folder> [--root <folder> ...] [--allow-write] [--timeout-s 60] [--max-file-mb 64] [--max-output-kb 1024]\n\
     Serves MCP over stdin/stdout. Files are read only inside the --root folders; nothing is written unless --allow-write is given."
}

pub fn parse_config(argv: &[String]) -> Result<Config, String> {
    let mut c = Config { roots: vec![], allow_write: false, timeout: Duration::from_secs(60), max_file_mb: 64, max_output_kb: 1024 };
    let mut i = 0;
    let num = |s: Option<&String>, k: &str| -> Result<u64, String> { s.and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0).ok_or_else(|| format!("{k} needs a whole number above 0.")) };
    while i < argv.len() {
        match argv[i].as_str() {
            "--root" => { i += 1; c.roots.push(argv.get(i).ok_or("--root needs a folder.")?.clone()) }
            "--allow-write" => c.allow_write = true,
            "--timeout-s" => { i += 1; c.timeout = Duration::from_secs(num(argv.get(i), "--timeout-s")?) }
            "--max-file-mb" => { i += 1; c.max_file_mb = num(argv.get(i), "--max-file-mb")? }
            "--max-output-kb" => { i += 1; c.max_output_kb = num(argv.get(i), "--max-output-kb")? as usize }
            "--help" | "-h" => return Err(usage().to_string()),
            o => return Err(format!("Unknown option {o}.\n{}", usage())),
        }
        i += 1;
    }
    Ok(c)
}

enum Event { Msg(Value), Bad(String), Eof, Done(Value, Result<Value, sandbox::ToolErr>) }

/// Reads one line of at most MAX_MESSAGE bytes; `Ok(None)` at the end of input.
fn read_line(r: &mut impl BufRead) -> std::io::Result<Option<Result<Vec<u8>, ()>>> {
    let mut buf = Vec::new();
    let mut too_long = false;
    loop {
        let chunk = r.fill_buf()?;
        if chunk.is_empty() { return Ok(if buf.is_empty() && !too_long { None } else { Some(if too_long { Err(()) } else { Ok(buf) }) }) }
        match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => {
                if !too_long { buf.extend_from_slice(&chunk[..i]) }
                r.consume(i + 1);
                if buf.len() > MAX_MESSAGE { too_long = true }
                return Ok(Some(if too_long { Err(()) } else { Ok(buf) }));
            }
            None => {
                let n = chunk.len();
                if !too_long { buf.extend_from_slice(chunk) }
                r.consume(n);
                if buf.len() > MAX_MESSAGE { too_long = true; buf = Vec::new() }
            }
        }
    }
}

fn send(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(serde_json::to_string(v).unwrap().as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}
fn reply(id: &Value, result: Value) -> Value { json!({"jsonrpc": "2.0", "id": id, "result": result}) }
fn rpc_error(id: &Value, code: i64, message: impl Into<String>, data: Option<Value>) -> Value {
    let mut e = json!({"code": code, "message": message.into()});
    if let Some(d) = data { e["data"] = d }
    json!({"jsonrpc": "2.0", "id": id, "error": e})
}

pub fn main(argv: &[String]) -> i32 {
    let cfg = match parse_config(argv) { Ok(c) => c, Err(m) => { eprintln!("{m}"); return 2 } };
    let sandbox = match Sandbox::new(&cfg.roots, cfg.allow_write, cfg.max_file_mb * 1024 * 1024) { Ok(s) => s, Err(m) => { eprintln!("{m}"); return 2 } };
    eprintln!("clonebio mcp: {} allowed folder(s), writing {}, time limit {} s. Waiting for the client on stdin.", sandbox.roots().len(), if cfg.allow_write { "ON" } else { "off" }, cfg.timeout.as_secs());
    let ctx = Arc::new(Ctx { sandbox, limits: Limits { max_file_bytes: cfg.max_file_mb * 1024 * 1024, max_output_bytes: cfg.max_output_kb * 1024 }, cancel: AtomicBool::new(false) });
    let (tx, rx) = mpsc::channel::<Event>();
    let reader_tx = tx.clone();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut lock = stdin.lock();
        loop {
            match read_line(&mut lock) {
                Ok(None) | Err(_) => { let _ = reader_tx.send(Event::Eof); return }
                Ok(Some(Err(()))) => { let _ = reader_tx.send(Event::Bad("The message is too long.".into())); }
                Ok(Some(Ok(bytes))) => {
                    if bytes.iter().all(|b| b.is_ascii_whitespace()) { continue }
                    match serde_json::from_slice::<Value>(&bytes) { Ok(v) => { let _ = reader_tx.send(Event::Msg(v)); } Err(e) => { let _ = reader_tx.send(Event::Bad(e.to_string())); } }
                }
            }
        }
    });
    let mut server = Server { ctx, tx, rx, pending: VecDeque::new(), timeout: cfg.timeout, legacy: false, running: Arc::new(AtomicUsize::new(0)) };
    server.run();
    0
}

struct Server {
    ctx: Arc<Ctx>,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    pending: VecDeque<Event>,
    timeout: Duration,
    /// The client opened with `initialize` (an earlier revision).
    legacy: bool,
    running: Arc<AtomicUsize>,
}

fn is_cancel(m: &Value) -> Option<Value> {
    if m.get("method").and_then(Value::as_str) == Some("notifications/cancelled") { m.pointer("/params/requestId").cloned() } else { None }
}

impl Server {
    fn run(&mut self) {
        loop {
            let ev = match self.pending.pop_front() { Some(e) => e, None => match self.rx.recv() { Ok(e) => e, Err(_) => return } };
            match ev {
                Event::Eof => return,
                Event::Done(..) => {}   // a late answer of an abandoned call
                Event::Bad(m) => send(&rpc_error(&Value::Null, -32700, format!("Parse error: {m}"), None)),
                Event::Msg(m) => self.handle(m),
            }
        }
    }

    fn handle(&mut self, m: Value) {
        let Some(obj) = m.as_object() else { return send(&rpc_error(&Value::Null, -32600, "A message must be a JSON object.", None)) };
        let method = obj.get("method").and_then(Value::as_str).map(String::from);
        let id = obj.get("id").cloned();
        let (Some(method), Some(id)) = (method, id) else {
            // a notification, or a response (the server sends no requests, so responses are ignored)
            if let Some(rid) = is_cancel(&m) { self.pending.retain(|e| !matches!(e, Event::Msg(q) if q.get("id") == Some(&rid))) }
            return;
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        let meta_ver = params.pointer("/_meta/io.modelcontextprotocol~1protocolVersion").and_then(Value::as_str).map(String::from);
        if method != "initialize" {
            if let Some(v) = &meta_ver {
                if v != MODERN { return send(&rpc_error(&id, -32022, "Unsupported protocol version", Some(json!({"supported": [MODERN], "requested": v})))) }
            }
        }
        let modern = meta_ver.is_some();
        let done = |result: Value| { let mut r = result; if modern { r["resultType"] = json!("complete") } send(&reply(&id, r)) };
        match method.as_str() {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
                let v = if LEGACY.contains(&asked) { asked } else { LEGACY[0] };
                self.legacy = true;
                send(&reply(&id, json!({"protocolVersion": v, "capabilities": {"tools": {"listChanged": false}}, "serverInfo": server_info(), "instructions": INSTRUCTIONS})));
            }
            "server/discover" => done(json!({"supportedVersions": [MODERN], "capabilities": {"tools": {"listChanged": false}}, "_meta": {"io.modelcontextprotocol/serverInfo": server_info()}, "instructions": INSTRUCTIONS})),
            "ping" => send(&reply(&id, json!({}))),
            "tools/list" => done(json!({"tools": tools_list(self.ctx.sandbox.allow_write)})),
            "tools/call" => self.call(&id, &params, modern),
            _ => send(&rpc_error(&id, -32601, format!("Method not found: {method}"), None)),
        }
    }

    fn call(&mut self, id: &Value, params: &Value, modern: bool) {
        let finish = |mut r: Value| { if modern { r["resultType"] = json!("complete") } send(&reply(id, r)) };
        let Some(name) = params.get("name").and_then(Value::as_str) else { return send(&rpc_error(id, -32602, "tools/call needs a tool name.", None)) };
        let Some(def) = registry::find(name) else { return send(&rpc_error(id, -32602, format!("Unknown tool: {name}"), None)) };
        let args = match params.get("arguments") { None | Some(Value::Null) => json!({}), Some(v) if v.is_object() => v.clone(), Some(_) => return send(&rpc_error(id, -32602, "arguments must be an object.", None)) };
        if self.running.load(Ordering::SeqCst) > MAX_ABANDONED {
            return finish(tool_error("BUSY", "Earlier calls that were cancelled or timed out are still running; restart the server (the client does this by relaunching it)."));
        }
        self.ctx.cancel.store(false, Ordering::SeqCst);
        let (ctx, tx, running) = (self.ctx.clone(), self.tx.clone(), self.running.clone());
        running.fetch_add(1, Ordering::SeqCst);
        let rid = id.clone();
        let run = def.run;
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&ctx, &args)))
                .unwrap_or_else(|_| Err(sandbox::err("INTERNAL", "The tool stopped unexpectedly on this input.")));
            running.fetch_sub(1, Ordering::SeqCst);
            let _ = tx.send(Event::Done(rid, r));
        });
        let deadline = Instant::now() + self.timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Event::Done(rid, r)) => {
                    if &rid != id { continue }
                    let max = self.ctx.limits.max_output_bytes;
                    return finish(match r {
                        Ok(v) => package(v, max),
                        Err(e) => tool_error(e.code, &e.message),
                    });
                }
                Ok(Event::Msg(m)) => {
                    if is_cancel(&m).as_ref() == Some(id) { self.ctx.cancel.store(true, Ordering::SeqCst); return }   // no reply for a cancelled request
                    self.pending.push_back(Event::Msg(m));
                }
                Ok(Event::Eof) => { self.pending.push_back(Event::Eof); self.ctx.cancel.store(true, Ordering::SeqCst); return }
                Ok(e @ Event::Bad(_)) => self.pending.push_back(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.ctx.cancel.store(true, Ordering::SeqCst);
                    return finish(tool_error("TIME_LIMIT", &format!("The tool did not finish within {} s (--timeout-s); it was abandoned. Try a smaller input.", self.timeout.as_secs())));
                }
                Err(_) => return,
            }
        }
    }
}

fn server_info() -> Value { json!({"name": "clonebio", "title": "CloneBio", "version": env!("CARGO_PKG_VERSION")}) }

fn tool_error(code: &str, message: &str) -> Value {
    let text = format!("{code}: {message}");
    json!({"content": [{"type": "text", "text": text}], "structuredContent": {"ok": false, "error": {"code": code, "message": message}}, "isError": true})
}

/// A tool's value as a result: the compact JSON as text and the same object as structured content; refused if over the output limit.
fn package(v: Value, max: usize) -> Value {
    let v = if v.is_object() { v } else { json!({"value": v}) };
    let text = serde_json::to_string(&v).unwrap_or_default();
    if text.len() > max {
        return tool_error("OUTPUT_TOO_LARGE", &format!("The result is {} bytes; the limit is {max} (--max-output-kb). Ask for less (a smaller region, fewer items, a limit argument).", text.len()));
    }
    json!({"content": [{"type": "text", "text": text}], "structuredContent": v, "isError": false})
}

fn tools_list(allow_write: bool) -> Vec<Value> {
    registry::all().map(|t| {
        let mut d = t.description.to_string();
        if t.writes && !allow_write { d.push_str(" (Writing is off in this session; this tool will refuse.)") }
        json!({
            "name": t.name, "title": t.title, "description": d, "inputSchema": (t.schema)(),
            "annotations": {"readOnlyHint": !t.writes, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false},
        })
    }).collect()
}

/// For tests: one request through the same dispatch, answered as JSON (no tool thread, no time limit).
#[allow(dead_code)]
pub fn describe_tools() -> Vec<Value> { tools_list(false) }
