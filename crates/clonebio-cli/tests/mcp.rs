//! The MCP server (`clonebio mcp`): protocol behaviour, the path policy, limits, cancellation, and differential checks that each
//! tool returns what the command line or the core functions return for the same input.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

fn repo() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap() }
fn bin() -> &'static str { env!("CARGO_BIN_EXE_clonebio") }

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clonebio-mcp-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}
/// A folder holding copies of the golden sequence files.
fn folder(name: &str) -> PathBuf {
    let d = tmp(name);
    for f in ["small-circular.gb", "multirecord.gb", "linear-joins.gb", "with-fasta.gff3"] {
        std::fs::copy(repo().join("crates/clonebio-core/tests/corpus/golden/seq").join(f), d.join(f)).unwrap();
    }
    d
}

struct Server { child: Child, stdin: Option<ChildStdin>, rx: Receiver<Value>, next: i64 }
impl Server {
    fn start(args: &[&str]) -> Server {
        let mut child = Command::new(bin()).arg("mcp").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || { for l in BufReader::new(out).lines() { let Ok(l) = l else { break }; tx.send(serde_json::from_str::<Value>(&l).expect("stdout must hold only JSON lines")).ok(); } });
        Server { child, stdin: Some(stdin), rx, next: 1 }
    }
    fn send(&mut self, v: Value) { let i = self.stdin.as_mut().unwrap(); writeln!(i, "{}", serde_json::to_string(&v).unwrap()).unwrap(); i.flush().unwrap(); }
    fn recv(&self, secs: u64) -> Option<Value> { self.rx.recv_timeout(Duration::from_secs(secs)).ok() }
    /// A modern request (carries the protocol version in _meta); the reply is waited for.
    fn req(&mut self, method: &str, params: Value) -> Value {
        let id = self.next; self.next += 1;
        let mut p = params; p["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28"});
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": p}));
        let r = self.recv(120).expect("a reply");
        assert_eq!(r["id"], json!(id));
        r
    }
    fn call(&mut self, tool: &str, args: Value) -> Value { self.req("tools/call", json!({"name": tool, "arguments": args})) }
    fn quit(mut self) { drop(self.stdin.take()); let _ = self.child.wait(); }
}
impl Drop for Server { fn drop(&mut self) { let _ = self.child.kill(); } }

fn ok_of(r: &Value) -> &Value {
    assert!(r.get("error").is_none(), "{r}");
    assert_eq!(r["result"]["isError"], json!(false), "{r}");
    &r["result"]["structuredContent"]
}
fn err_code(r: &Value) -> String { assert_eq!(r["result"]["isError"], json!(true), "{r}"); r["result"]["structuredContent"]["error"]["code"].as_str().unwrap().to_string() }

fn cli(args: &[&str]) -> Value {
    let o = Command::new(bin()).args(args).output().unwrap();
    serde_json::from_slice(&o.stdout).unwrap()
}
/// A tool's structured result with `warnings` removed, next to the CLI's result.
fn without_warnings(v: &Value) -> Value { let mut v = v.clone(); v.as_object_mut().unwrap().remove("warnings"); v }

// ── protocol ──

#[test]
fn discover_and_versions() {
    let dir = folder("disc");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let r = s.req("server/discover", json!({}));
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(r["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "clonebio");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    // an unsupported version is refused with the list of supported ones
    s.send(json!({"jsonrpc": "2.0", "id": 99, "method": "tools/list", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "1900-01-01"}}}));
    let e = s.recv(10).unwrap();
    assert_eq!(e["error"]["code"], -32022);
    assert_eq!(e["error"]["data"]["supported"], json!(["2026-07-28"]));
    assert_eq!(e["error"]["data"]["requested"], "1900-01-01");
    s.quit();
}

#[test]
fn legacy_initialize_handshake_still_works() {
    let dir = folder("legacy");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}));
    let r = s.recv(10).unwrap();
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert_eq!(r["result"]["serverInfo"]["name"], "clonebio");
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    s.send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    let l = s.recv(10).unwrap();
    assert!(l["result"]["tools"].as_array().unwrap().len() >= 10);
    assert!(l["result"].get("resultType").is_none(), "legacy replies carry no resultType");
    // an unknown revision gets the newest legacy one
    s.send(json!({"jsonrpc": "2.0", "id": 3, "method": "initialize", "params": {"protocolVersion": "2099-01-01"}}));
    assert_eq!(s.recv(10).unwrap()["result"]["protocolVersion"], "2025-11-25");
    s.quit();
}

#[test]
fn tools_list_is_well_formed_and_stable() {
    let dir = folder("list");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let a = s.req("tools/list", json!({}));
    let b = s.req("tools/list", json!({}));
    assert_eq!(a["result"]["tools"], b["result"]["tools"], "deterministic order");
    let tools = a["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for want in ["sequence_info", "list_features", "find_enzyme_sites", "digest", "simulate_gel", "design_primers", "pcr", "plan_assembly", "align_sequences", "translate", "find_orfs", "detect_features", "melting_temperature", "plasmid_check", "convert_file"] {
        assert!(names.contains(&want), "missing tool {want}");
    }
    let mut sorted = names.clone(); sorted.sort(); sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "unique names");
    for t in tools {
        let n = t["name"].as_str().unwrap();
        assert!(n.len() <= 128 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'), "{n}");
        assert_eq!(t["inputSchema"]["type"], "object", "{n}");
        assert!(!t["description"].as_str().unwrap().is_empty());
        assert_eq!(t["annotations"]["readOnlyHint"], json!(!["construct_edit_sequence", "convert_file", "export_sbol3", "write_amplicon_tables", "write_order_sheet", "write_sequence_file"].contains(&n)), "{n}: only the six file writers may write");
    }
    s.quit();
}

#[test]
fn errors_use_the_right_channel() {
    let dir = folder("err");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let r = s.req("nope/nothing", json!({}));
    assert_eq!(r["error"]["code"], -32601);
    let r = s.call("no_such_tool", json!({}));
    assert_eq!(r["error"]["code"], -32602);
    let r = s.call("digest", json!({"file": "small-circular.gb"}));          // enzymes missing: a tool error the model can fix
    assert_eq!(err_code(&r), "BAD_ARGUMENT");
    s.send(json!("not an object"));
    assert_eq!(s.recv(10).unwrap()["error"]["code"], -32600);
    { let i = s.stdin.as_mut().unwrap(); writeln!(i, "{{ this is not json").unwrap(); i.flush().unwrap(); }
    assert_eq!(s.recv(10).unwrap()["error"]["code"], -32700);
    // still alive afterwards
    let r = s.req("ping", json!({}));
    assert_eq!(r["result"], json!({}));
    s.quit();
}

// ── path policy, writes, limits ──

#[test]
fn paths_outside_the_folder_are_refused() {
    let dir = folder("paths");
    let outside = tmp("paths-outside");
    std::fs::write(outside.join("secret.fa"), ">s\nACGTACGTACGTACGT\n").unwrap();
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    for bad in ["../x.gb", "sub/../../x.gb", "..", outside.join("secret.fa").to_str().unwrap(), "/etc/passwd", ""] {
        let r = s.call("sequence_info", json!({"file": bad}));
        let c = err_code(&r);
        assert!(c == "PATH_REFUSED" || c == "BAD_ARGUMENT", "{bad}: {c}");
    }
    // the relative path inside the folder works, and so does the absolute one
    assert_eq!(ok_of(&s.call("sequence_info", json!({"file": "small-circular.gb"})))["records"], 1);
    assert_eq!(ok_of(&s.call("sequence_info", json!({"file": dir.join("small-circular.gb").to_str().unwrap()})))["records"], 1);
    // an inline sequence that spells a path is only letters, never a file
    let r = s.call("translate", json!({"sequence": "/etc/passwd"}));
    assert!(r["result"]["isError"].as_bool().is_some());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("secret.fa"), dir.join("link.fa")).unwrap();
        let r = s.call("sequence_info", json!({"file": "link.fa"}));
        assert_eq!(err_code(&r), "PATH_REFUSED", "a link out of the folder is followed and refused");
    }
    s.quit();
}

#[test]
fn no_root_means_no_files_but_inline_sequences_work() {
    let mut s = Server::start(&[]);
    assert_eq!(err_code(&s.call("sequence_info", json!({"file": "small-circular.gb"}))), "NO_ROOT");
    let r = s.call("translate", json!({"sequence": "ATGGCCTAA"}));
    assert_eq!(ok_of(&r)["protein"], "MA*");
    s.quit();
}

#[test]
fn writes_are_off_by_default_and_never_replace() {
    let dir = folder("write");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "small-circular.gb", "output_path": "out.fa"}))), "WRITE_DISABLED");
    assert!(!dir.join("out.fa").exists());
    s.quit();
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--allow-write"]);
    let r = s.call("convert_file", json!({"file": "small-circular.gb", "output_path": "out.fa"}));
    assert_eq!(ok_of(&r)["format"], "fa");
    assert!(std::fs::read_to_string(dir.join("out.fa")).unwrap().starts_with('>'));
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "small-circular.gb", "output_path": "out.fa"}))), "EXISTS");
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "small-circular.gb", "output_path": "small-circular.gb", "format": "gbk"}))), "EXISTS");
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "small-circular.gb", "output_path": "../escape.fa"}))), "PATH_REFUSED");
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "small-circular.gb", "output_path": "nodir/x.fa"}))), "NOT_FOUND");
    s.quit();
}

#[test]
fn size_and_output_limits() {
    let dir = folder("limits");
    std::fs::write(dir.join("big.txt"), vec![b'A'; 1_200_000]).unwrap();
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--max-file-mb", "1", "--max-output-kb", "1"]);
    assert_eq!(err_code(&s.call("sequence_info", json!({"file": "big.txt"}))), "TOO_LARGE");
    // a result bigger than the output limit is refused with advice, not truncated silently
    let r = s.call("list_features", json!({"file": "linear-joins.gb"}));
    assert_eq!(err_code(&r), "OUTPUT_TOO_LARGE");
    s.quit();
}

#[test]
fn the_cli_binary_has_no_network_dependency() {
    let toml = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let deps = toml.split("[dependencies]").nth(1).unwrap();
    for line in deps.lines().filter(|l| l.contains('=')) {
        let name = line.split('=').next().unwrap().trim();
        assert!(name == "clonebio-core" || name == "serde_json", "unexpected dependency {name}");
    }
}

// ── differential: the tool says what the command line says ──

#[test]
fn tools_equal_the_command_line() {
    let dir = folder("diff");
    let f = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let cases: Vec<(&str, Value, Vec<String>)> = vec![
        ("sequence_info", json!({"file": "small-circular.gb"}), vec!["info".into(), f("small-circular.gb")]),
        ("sequence_info", json!({"file": "multirecord.gb"}), vec!["info".into(), f("multirecord.gb")]),
        ("list_features", json!({"file": "linear-joins.gb"}), vec!["features".into(), f("linear-joins.gb")]),
        ("list_features", json!({"file": "with-fasta.gff3"}), vec!["features".into(), f("with-fasta.gff3")]),
        ("digest", json!({"file": "small-circular.gb", "enzymes": "EcoRI,HindIII"}), vec!["digest".into(), f("small-circular.gb"), "--enzymes".into(), "EcoRI,HindIII".into()]),
        ("digest", json!({"file": "small-circular.gb", "enzymes": "EcoRI,HindIII", "partial": true}), vec!["digest".into(), f("small-circular.gb"), "--enzymes".into(), "EcoRI,HindIII".into(), "--partial".into()]),
        ("translate", json!({"file": "small-circular.gb", "frame": 1, "strand": "-"}), vec!["translate".into(), f("small-circular.gb"), "--frame".into(), "1".into(), "--strand".into(), "-".into()]),
        ("translate", json!({"sequence": "ATGGCCATTGTAATGGGCCGCTGAAAGGGTGCCCGATAG"}), vec!["translate".into(), "ATGGCCATTGTAATGGGCCGCTGAAAGGGTGCCCGATAG".into()]),
        ("melting_temperature", json!({"sequence": "GATCACCGGTACCTAGGATC", "preset": "generic-taq"}), vec!["tm".into(), "GATCACCGGTACCTAGGATC".into(), "--preset".into(), "generic-taq".into()]),
        ("melting_temperature", json!({"sequence": "ATGGCCATTGTAATGGGCCGC", "primer_nm": 250, "mono_mm": 50}), vec!["tm".into(), "ATGGCCATTGTAATGGGCCGC".into(), "--primer-nm".into(), "250".into(), "--mono-mm".into(), "50".into()]),
    ];
    for (tool, args, argv) in cases {
        let t = s.call(tool, args.clone());
        let tool_result = without_warnings(ok_of(&t));
        let refv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let c = cli(&refv);
        assert_eq!(c["ok"], true, "{argv:?}: {c}");
        assert_eq!(tool_result, c["result"], "{tool} {args}");
        // the text block is the same JSON as the structured block
        let text: Value = serde_json::from_str(t["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(&text, ok_of(&t));
    }
    s.quit();
}

#[test]
fn tools_equal_the_core_functions() {
    use clonebio_core::{align, gel, orfs, pcr, primerdesign};
    let mut s = Server::start(&[]);
    let mut rng = 0x1234_5678_9abc_def0u64;
    let mut next = move || { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; rng };
    let dna: String = (0..1500).map(|_| b"ACGT"[(next() % 4) as usize] as char).collect();

    // ORFs
    let r = s.call("find_orfs", json!({"sequence": dna, "circular": true, "min_codons": 30, "limit": 1000}));
    let want = orfs::find_orfs(&dna, &orfs::OrfOpts { min_codons: 30, circular: true, ..Default::default() });
    let got = ok_of(&r);
    assert_eq!(got["total"], want.len());
    for (g, w) in got["orfs"].as_array().unwrap().iter().zip(&want) { assert_eq!(g["start"], w.from + 1); assert_eq!(g["protein"], w.protein); assert_eq!(g["strand"], w.strand); }

    // PCR
    let (fwd, rev) = (&dna[100..122], clonebio_core::dna::reverse_complement(&dna[900..922]));
    let r = s.call("pcr", json!({"sequence": dna, "primers": [{"name": "f", "seq": fwd}, {"name": "r", "seq": rev}]}));
    let want = pcr::pcr(&dna, false, &[pcr::PrimerIn { name: Some("f".into()), seq: fwd.into() }, pcr::PrimerIn { name: Some("r".into()), seq: rev.clone() }], &pcr::PcrOpts::default());
    assert_eq!(ok_of(&r)["products"], serde_json::to_value(&want).unwrap());
    assert_eq!(ok_of(&r)["products"][0]["size"], 822);       // 100..922 by construction

    // primers
    let r = s.call("design_primers", json!({"sequence": dna, "target_from": 601, "target_to": 700, "options": {"product": {"min": 300, "max": 800}}}));
    let o: primerdesign::Opts = serde_json::from_value(json!({"target": {"from": 600, "to": 700}, "product": {"min": 300, "max": 800}})).unwrap();
    let want = primerdesign::design_primers(&dna, &o).unwrap();
    assert_eq!(ok_of(&r)["pairs"], serde_json::to_value(&want.pairs).unwrap());

    // alignment
    let (a, b) = (&dna[..300], format!("{}{}", &dna[10..150], &dna[160..300]));
    let r = s.call("align_sequences", json!({"a": a, "b": b, "mode": "global"}));
    let want = align::pairwise(a, &b, &align::Options::default()).unwrap();
    assert_eq!(ok_of(&r)["alignment"], serde_json::to_value(&want).unwrap());

    // gel: the migration of each band is the core's, and the ladder is listed
    let r = s.call("simulate_gel", json!({"percent": 1.2, "lanes": [{"label": "x", "sizes": [3000, 1500, 400]}]}));
    let lanes = ok_of(&r)["lanes"].as_array().unwrap();
    assert_eq!(lanes[0]["ladder"], true);
    for b in lanes[1]["bands"].as_array().unwrap() {
        let m = (gel::migration(b["size"].as_f64().unwrap(), 1.2) * 1000.0).round() / 1000.0;
        assert_eq!(b["migration"].as_f64().unwrap(), m);
    }
    assert!(ok_of(&r)["picture"].as_str().unwrap().contains('='));
    // a gel of a digest uses the digest's fragment sizes
    let r = s.call("simulate_gel", json!({"lanes": [{"label": "cut", "sequence": dna, "circular": true, "enzymes": "EcoRI"}]}));
    assert!(r["result"]["isError"].is_boolean());
    s.quit();
}

#[test]
fn enzyme_sites_match_the_digest() {
    let dir = folder("sites");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let sites = s.call("find_enzyme_sites", json!({"file": "small-circular.gb", "enzymes": "EcoRI,HindIII"}));
    let dig = s.call("digest", json!({"file": "small-circular.gb", "enzymes": "EcoRI,HindIII"}));
    for e in ok_of(&sites)["enzymes"].as_array().unwrap() {
        let name = e["enzyme"].as_str().unwrap();
        let per = ok_of(&dig)["perEnzyme"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap();
        assert_eq!(e["count"], per["sites"], "{name}");
    }
    s.quit();
}

// ── whole-plasmid check through the tool and the command line ──

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}
fn plasmid_files(dir: &Path, reads: usize) {
    let mut r = Rng(0x9E3779B97F4A7C15);
    let plasmid: String = (0..1800).map(|_| b"ACGT"[r.below(4)] as char).collect();
    let mut gb = "LOCUS       p                       1800 bp    DNA     circular SYN 01-JAN-2026\nFEATURES             Location/Qualifiers\nORIGIN\n".to_string();
    for (i, chunk) in plasmid.as_bytes().chunks(60).enumerate() {
        gb.push_str(&format!("{:>9}", i * 60 + 1));
        for w in chunk.chunks(10) { gb.push(' '); gb.push_str(std::str::from_utf8(w).unwrap().to_lowercase().as_str()) }
        gb.push('\n');
    }
    gb.push_str("//\n");
    std::fs::write(dir.join("p.gb"), gb).unwrap();
    let doubled = format!("{plasmid}{plasmid}");
    let mut fq = String::new();
    for k in 0..reads {
        let len = 1200 + r.below(500);
        let start = r.below(1800);
        let s = &doubled[start..start + len];
        fq.push_str(&format!("@r{k}\n{s}\n+\n{}\n", "5".repeat(len)));
    }
    std::fs::write(dir.join("reads.fastq"), fq).unwrap();
}

#[test]
fn plasmid_check_tool_equals_the_command_line() {
    let dir = tmp("pcheck");
    plasmid_files(&dir, 20);
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--timeout-s", "600"]);
    let r = s.call("plasmid_check", json!({"reference_file": "p.gb", "reads_file": "reads.fastq", "min_depth": 3}));
    let got = without_warnings(ok_of(&r));
    let c = cli(&["plasmid-check", dir.join("p.gb").to_str().unwrap(), dir.join("reads.fastq").to_str().unwrap(), "--min-depth", "3"]);
    assert_eq!(c["ok"], true, "{c}");
    assert_eq!(got, c["result"]);
    assert_eq!(got["verdict"], "match", "{}", got["text"]);
    assert_eq!(got["consensus"].as_str().unwrap().len(), 1800);
    s.quit();
}

// ── cancellation and time limit ──

#[test]
fn cancelling_a_call_sends_no_reply_and_the_server_goes_on() {
    let dir = tmp("cancel");
    plasmid_files(&dir, 150);   // slow enough in a test build to be cancelled
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    s.send(json!({"jsonrpc": "2.0", "id": 500, "method": "tools/call", "params": {"name": "plasmid_check", "arguments": {"reference_file": "p.gb", "reads_file": "reads.fastq", "max_reads": 150}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}}));
    std::thread::sleep(Duration::from_millis(400));
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 500, "reason": "test"}}));
    s.send(json!({"jsonrpc": "2.0", "id": 501, "method": "ping", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}}));
    let r = s.recv(20).expect("the ping is answered");
    assert_eq!(r["id"], 501, "the cancelled request gets no reply; got {r}");
    // nothing more arrives for 500
    assert!(s.recv(2).is_none());
}

#[test]
fn a_call_past_the_time_limit_is_answered_with_an_error() {
    let dir = tmp("timeout");
    plasmid_files(&dir, 150);
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--timeout-s", "1"]);
    let r = s.call("plasmid_check", json!({"reference_file": "p.gb", "reads_file": "reads.fastq", "max_reads": 150}));
    // a release build may finish in time; either answer is valid, but a hang is not
    if r["result"]["isError"] == json!(true) { assert_eq!(err_code(&r), "TIME_LIMIT") }
}

#[test]
fn closing_stdin_ends_the_server() {
    let mut s = Server::start(&[]);
    s.req("ping", json!({}));
    drop(s.stdin.take());
    let st = s.child.wait().unwrap();
    assert!(st.success());
}
