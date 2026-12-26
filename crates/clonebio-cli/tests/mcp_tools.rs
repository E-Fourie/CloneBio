//! The MCP tool surface as a whole: every tool has a valid JSON Schema and annotations, every tool has a golden request/response
//! (tests/mcp_golden.json), bounded output and truncation flags, the read-only/writing split and the path policy hold for the newer
//! tools too, and the stdio protocol works end to end from a cold start (both the stateless and the `initialize` handshake).
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

/// The number of tools the server offers. Changing it is deliberate: update this, tests/mcp_golden.json and docs/AGENT.md together.
const TOOL_COUNT: usize = 61;
/// Tools whose golden case lives elsewhere (they need a FASTQ file; see tests/mcp.rs `plasmid_check_*`).
const GOLDEN_ELSEWHERE: [&str; 1] = ["plasmid_check"];

fn repo() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap() }
fn bin() -> &'static str { env!("CARGO_BIN_EXE_clonebio") }

fn lcg_genome(n: usize) -> String {
    let mut x: u64 = 12345;
    let mut s = String::new();
    for _ in 0..n { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); s.push(b"ACGT"[(x >> 33) as usize % 4] as char) }
    s
}

/// A folder holding the fixtures the golden cases use.
fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clonebio-mcptools-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let d = d.canonicalize().unwrap();
    std::fs::copy(repo().join("crates/clonebio-core/tests/corpus/golden/seq/small-circular.gb"), d.join("small-circular.gb")).unwrap();
    std::fs::copy(repo().join("crates/clonebio-core/tests/fixtures/structure/1CRN.pdb"), d.join("1CRN.pdb")).unwrap();
    let g = lcg_genome(6000);
    std::fs::write(d.join("genome.fa"), format!(">chr1\n{}GATTACAGATTACAGATTACAGG{}\n", &g[..3000], &g[3000..])).unwrap();
    let cds = format!("ATG{}TAA", "GGTCTCAAGCTTGAAGAACTGGCGAAAGGCCAGCTGAATCTG".repeat(3));
    std::fs::write(d.join("gene.fa"), format!(">gene\nGCGCGC{cds}TTTTGAGAGAC\n")).unwrap();
    new_fixtures(&d);
    d
}

// ── fixtures of the tools added later (all synthetic: made by this file, no real data) ──

/// A made-up SnapGene-style .ab1: one Gaussian peak per called base (spacing 10), channel order GATC; `mix(i)` lists the letters and
/// weights at base i (weights sum to 1). The same layout as the app's synthetic trace.
fn synth_ab1(bases: &str, mix: &dyn Fn(usize) -> Vec<(char, f64)>) -> Vec<u8> {
    let n = bases.len();
    let length = (n + 2) * 10;
    let mut ch: Vec<Vec<f64>> = vec![vec![0.0; length]; 4];
    let mut peaks = vec![];
    for i in 0..n {
        let c = (i as f64 + 1.0) * 10.0;
        peaks.push(c as i16);
        for (b, w) in mix(i) { let k = "GATC".find(b).unwrap(); for (x, v) in ch[k].iter_mut().enumerate() { *v += 1000.0 * w * (-((x as f64 - c).powi(2)) / 8.0).exp() } }
    }
    let mut data: Vec<u8> = vec![];
    let mut dir: Vec<(&str, i32, i16, i32, usize, usize)> = vec![];
    let base = 128usize;
    let mut add = |name: &'static str, number: i32, typ: i16, count: i32, bytes: Vec<u8>| { let off = base + data.len(); let size = bytes.len(); data.extend(&bytes); dir.push((name, number, typ, count, size, off)); };
    add("PBAS", 2, 2, n as i32, bases.as_bytes().to_vec());
    add("PCON", 2, 1, n as i32, vec![40; n]);
    add("PLOC", 2, 4, n as i32, peaks.iter().flat_map(|p| p.to_be_bytes()).collect());
    add("FWO_", 1, 2, 4, b"GATC".to_vec());
    for i in 0..4 { add("DATA", 9 + i as i32, 4, length as i32, ch[i].iter().flat_map(|v| (v.round() as i16).to_be_bytes()).collect()); }
    add("SMPL", 1, 19, 10, b"synthetic\0".to_vec());
    let dir_off = base + data.len();
    let mut f: Vec<u8> = b"ABIF".to_vec();
    f.extend(101i16.to_be_bytes());
    f.extend(b"tdir"); f.extend(1i32.to_be_bytes()); f.extend(1023i16.to_be_bytes()); f.extend(28i16.to_be_bytes());
    f.extend((dir.len() as i32).to_be_bytes()); f.extend(((dir.len() * 28) as i32).to_be_bytes()); f.extend((dir_off as i32).to_be_bytes()); f.extend(0i32.to_be_bytes());
    f.resize(base, 0);
    f.extend(&data);
    for (name, number, typ, count, size, off) in &dir {
        f.extend(name.as_bytes()); f.extend(number.to_be_bytes()); f.extend(typ.to_be_bytes()); f.extend(1i16.to_be_bytes()); f.extend(count.to_be_bytes()); f.extend((*size as i32).to_be_bytes());
        if *size <= 4 { let mut inl = data[off - base..off - base + size].to_vec(); inl.resize(4, 0); f.extend(inl) } else { f.extend((*off as i32).to_be_bytes()) }
        f.extend(0i32.to_be_bytes());
    }
    f
}

/// The 120-base amplicon the editing fixtures share: the guide is bases 51-70 and bases 71-73 are the PAM (TGG).
fn edit_amplicon() -> String {
    let mut a: Vec<u8> = lcg_genome(400)[200..320].bytes().collect();
    a[70..73].copy_from_slice(b"TGG");
    String::from_utf8(a).unwrap()
}

fn gb_text(name: &str, seq: &str, circular: bool) -> String {
    let doc = clonebio_core::formats::make_doc(clonebio_core::formats::DocParts { name: Some(name.into()), molecule: Some("DNA".into()), seq: Some(seq.into()), circular, ..Default::default() });
    clonebio_core::formats::write_as("gbk", &doc, &mut clonebio_core::formats::WriteOpts::default()).unwrap()
}

fn new_fixtures(d: &Path) {
    use clonebio_core::{dna, gateway};
    let amp = edit_amplicon();
    // ICE: the control reads the amplicon; the edited sample is half wild type, half a one-base deletion at the cut (3 bases from the PAM)
    let cut = 67usize;
    std::fs::write(d.join("control.ab1"), synth_ab1(&amp, &|i| vec![(amp.as_bytes()[i] as char, 1.0)])).unwrap();
    std::fs::write(d.join("edited.ab1"), synth_ab1(&amp, &|i| if i < cut || i + 1 >= amp.len() { vec![(amp.as_bytes()[i] as char, 1.0)] } else if amp.as_bytes()[i] == amp.as_bytes()[i + 1] { vec![(amp.as_bytes()[i] as char, 1.0)] } else { vec![(amp.as_bytes()[i] as char, 0.5), (amp.as_bytes()[i + 1] as char, 0.5)] })).unwrap();
    // amplicon NGS: 70 wild-type reads and 30 with a 2-base deletion over the cut
    std::fs::write(d.join("amplicon.fa"), format!(">amplicon\n{amp}\n")).unwrap();
    let del = format!("{}{}", &amp[..cut - 1], &amp[cut + 1..]);
    let mut fq = String::new();
    for i in 0..100 { let s = if i < 70 { &amp } else { &del }; fq.push_str(&format!("@r{i}\n{s}\n+\n{}\n", "I".repeat(s.len()))); }
    std::fs::write(d.join("reads.fastq"), fq).unwrap();
    // a SnapGene file with a two-step history (hand made by CloneBio's own test helper)
    std::fs::write(d.join("history.dna"), clonebio_core::snapgene::hand_made_history_file()).unwrap();
    // Gateway BP: a donor (attP1, a stuffer, attP2 reversed) and an attB-flanked PCR product
    let refs = gateway::references();
    let site = |n: &str| refs.iter().find(|r| r.name == n).unwrap().seq.clone();
    let stuffer = lcg_genome(300)[100..300].to_string();
    let donor = format!("{}{}{stuffer}{}{}", "GATCGATCGGCTAGCTAGCTAGGATCC".repeat(3), site("attP1"), dna::reverse_complement(&site("attP2")), "TTGACCGATGCATCGATCGGATCGATG".repeat(3));
    std::fs::write(d.join("donor.gb"), gb_text("donor", &donor, true)).unwrap();
    std::fs::write(d.join("attb-product.gb"), gb_text("attb_product", &format!("GGGG{}ATGGCTAGCGGATCCTAA{}CCCC", site("attB1"), dna::reverse_complement(&site("attB2"))), false)).unwrap();
}

/// Not a test: prints a folder holding the fixtures, for working out golden values by hand (`cargo test dump_fixtures -- --ignored --nocapture`).
#[test]
#[ignore]
fn dump_fixtures() { println!("FIXTURES {}", folder("dump").display()); }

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
    fn recv(&self) -> Value { self.rx.recv_timeout(Duration::from_secs(120)).expect("a reply") }
    fn req(&mut self, method: &str, params: Value) -> Value {
        let id = self.next; self.next += 1;
        let mut p = params; p["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28"});
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": p}));
        let r = self.recv();
        assert_eq!(r["id"], json!(id));
        r
    }
    fn call(&mut self, tool: &str, args: Value) -> Value { self.req("tools/call", json!({"name": tool, "arguments": args})) }
    fn tools(&mut self) -> Vec<Value> { self.req("tools/list", json!({}))["result"]["tools"].as_array().unwrap().clone() }
}
impl Drop for Server { fn drop(&mut self) { let _ = self.child.kill(); } }

fn err_code(r: &Value) -> String { assert_eq!(r["result"]["isError"], json!(true), "{r}"); r["result"]["structuredContent"]["error"]["code"].as_str().unwrap().to_string() }

// ── schemas ──

#[test]
fn every_tool_has_a_valid_schema_and_honest_annotations() {
    let mut s = Server::start(&[]);
    let tools = s.tools();
    assert_eq!(tools.len(), TOOL_COUNT, "tool count changed: update TOOL_COUNT, the golden file and docs/AGENT.md");
    let mut names = std::collections::HashSet::new();
    for t in &tools {
        let n = t["name"].as_str().unwrap();
        assert!(names.insert(n), "duplicate tool {n}");
        assert!(n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'), "{n} is not snake_case");
        assert!(t["description"].as_str().unwrap().len() >= 20, "{n}: description");
        let sc = &t["inputSchema"];
        assert_eq!(sc["type"], "object", "{n}");
        assert_eq!(sc["additionalProperties"], json!(false), "{n}");
        let props = sc["properties"].as_object().unwrap_or_else(|| panic!("{n}: properties"));
        for r in sc["required"].as_array().unwrap() { assert!(props.contains_key(r.as_str().unwrap()), "{n}: required {r} is not a property") }
        for (k, p) in props {
            assert!(p.get("type").is_some() || p.get("anyOf").is_some(), "{n}.{k} has no type");
            if p["type"] == "array" { assert!(p.get("items").is_some(), "{n}.{k}: an array needs items") }
        }
        let a = &t["annotations"];
        assert_eq!(a["destructiveHint"], json!(false), "{n}");
        assert_eq!(a["openWorldHint"], json!(false), "{n}: no tool reaches outside");
        // a tool that writes says so in words an agent reads
        if a["readOnlyHint"] == json!(false) { assert!(t["description"].as_str().unwrap().contains("--allow-write"), "{n}: a writing tool must mention --allow-write") }
    }
    let writers: Vec<&str> = tools.iter().filter(|t| t["annotations"]["readOnlyHint"] == json!(false)).map(|t| t["name"].as_str().unwrap()).collect();
    let mut w = writers.clone(); w.sort();
    assert_eq!(w, ["construct_edit_sequence", "convert_file", "export_sbol3", "write_amplicon_tables", "write_order_sheet", "write_sequence_file"], "the set of file-writing tools");
}

// ── golden request/response ──

fn at<'a>(v: &'a Value, ptr: &str) -> Option<&'a Value> { v.pointer(ptr) }
fn check(tool: &str, v: &Value, ptr: &str, want: &Value) {
    let got = at(v, ptr).unwrap_or_else(|| panic!("{tool}: {ptr} is missing in {v}"));
    match want.as_object().filter(|o| o.len() == 1 && o.keys().next().unwrap().starts_with('$')) {
        None => assert_eq!(got, want, "{tool}: {ptr}"),
        Some(o) => { let (k, w) = o.iter().next().unwrap(); match k.as_str() {
            "$len" => assert_eq!(got.as_array().map(Vec::len), w.as_u64().map(|x| x as usize), "{tool}: {ptr} length"),
            "$gt" => assert!(got.as_f64().unwrap() > w.as_f64().unwrap(), "{tool}: {ptr} = {got}, want > {w}"),
            "$contains" => assert!(got.as_str().unwrap().contains(w.as_str().unwrap()), "{tool}: {ptr} = {got}"),
            "$approx" => assert!((got.as_f64().unwrap() - w[0].as_f64().unwrap()).abs() <= w[1].as_f64().unwrap(), "{tool}: {ptr} = {got}, want {}", w[0]),
            other => panic!("unknown matcher {other}"),
        } }
    }
}

#[test]
fn golden_requests_and_responses_for_every_tool() {
    let dir = folder("golden");
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--allow-write"]);
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mcp_golden.json")).unwrap()).unwrap();
    let listed: Vec<String> = s.tools().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    let covered: std::collections::HashSet<&str> = cases.iter().map(|c| c["tool"].as_str().unwrap()).collect();
    for t in &listed { assert!(covered.contains(t.as_str()) || GOLDEN_ELSEWHERE.contains(&t.as_str()), "tool {t} has no golden case") }
    for c in &cases {
        let tool = c["tool"].as_str().unwrap();
        assert!(listed.iter().any(|t| t == tool), "golden case for unknown tool {tool}");
        let r = s.call(tool, c["args"].clone());
        assert!(r.get("error").is_none(), "{tool}: {r}");
        assert_eq!(r["result"]["isError"], json!(false), "{tool}: {r}");
        let out = &r["result"]["structuredContent"];
        // the text content is the same object as the structured content
        assert_eq!(serde_json::from_str::<Value>(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap(), *out, "{tool}: text vs structured");
        for (ptr, want) in c["expect"].as_object().unwrap() { check(tool, out, ptr, want) }
    }
    // the writers really wrote, and the file reads back
    for f in ["golden-convert.fa", "golden-order.csv", "golden.sbol.xml", "golden-write.gb", "golden-amplicon-alleles.csv", "golden-edit.gb"] { assert!(dir.join(f).metadata().unwrap().len() > 0, "{f}") }
    let back = s.call("sequence_info", json!({"file": "golden-write.gb"}));
    assert_eq!(back["result"]["structuredContent"]["items"][0]["features"], json!(1));
}

// ── bounded output, truncation flags, clear errors ──

#[test]
fn lists_are_capped_and_say_so() {
    let dir = folder("cap");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let r = s.call("crispr_guides", json!({"file": "small-circular.gb", "include_failing": true, "limit": 5}));
    let v = &r["result"]["structuredContent"];
    assert_eq!(v["guides"].as_array().unwrap().len(), 5);
    assert_eq!(v["truncated"], json!(true));
    assert!(v["guidesTotal"].as_u64().unwrap() >= 347);
    let r = s.call("list_reference", json!({"kind": "enzymes", "limit": 3}));
    let v = &r["result"]["structuredContent"];
    assert_eq!((v["returned"].as_u64(), v["truncated"].clone()), (Some(3), json!(true)));
    assert!(v["total"].as_u64().unwrap() > 100);
    assert_eq!(err_code(&s.call("list_reference", json!({"kind": "enzymes", "limit": 0}))), "BAD_ARGUMENT");
    // a tight output limit refuses with advice rather than returning a huge answer
    let mut t = Server::start(&["--root", dir.to_str().unwrap(), "--max-output-kb", "1"]);
    assert_eq!(err_code(&t.call("crispr_guides", json!({"file": "small-circular.gb", "limit": 500}))), "OUTPUT_TOO_LARGE");
}

#[test]
fn errors_name_the_problem() {
    let dir = folder("errs");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    assert_eq!(err_code(&s.call("codon_optimize", json!({"protein": "MK", "host": "no_such_host"}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("codon_optimize", json!({}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("synthesis_screen", json!({"file": "gene.fa", "vendor": "nobody"}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("design_restriction_clone", json!({"docs": [{"file": "gene.fa"}], "vector": {"doc": 9, "enzymes": ["EcoRI"]}, "insert": {"doc": 1, "enzymes": ["EcoRI"]}}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("structure_summary", json!({"file": "gene.fa"}))), "PARSE_FAILED");
    assert_eq!(err_code(&s.call("sanger_verify", json!({"reference_file": "gene.fa"}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("crispr_guides", json!({"file": "nothing.gb"}))), "NOT_FOUND");
    assert_eq!(err_code(&s.call("domesticate_sequence", json!({"file": "gene.fa", "enzymes": []}))), "BAD_ARGUMENT");
}

// ── safety: read-only by default, confined, never overwriting ──

#[test]
fn writers_refuse_without_allow_write_and_never_replace() {
    let dir = folder("write");
    let writes = [
        ("write_order_sheet", json!({"oligos": [{"name": "p", "sequence": "ACGTACGTACGT"}], "output_path": "x.tsv"})),
        ("export_sbol3", json!({"file": "small-circular.gb", "output_path": "x.xml"})),
        ("write_sequence_file", json!({"sequence": "ACGTACGTACGT", "output_path": "x.gb"})),
    ];
    let mut ro = Server::start(&["--root", dir.to_str().unwrap()]);
    for (t, a) in &writes { assert_eq!(err_code(&ro.call(t, a.clone())), "WRITE_DISABLED", "{t}"); assert!(!dir.join(a["output_path"].as_str().unwrap()).exists(), "{t} wrote anyway") }
    let mut rw = Server::start(&["--root", dir.to_str().unwrap(), "--allow-write"]);
    for (t, a) in &writes { assert_eq!(rw.call(t, a.clone())["result"]["isError"], json!(false), "{t}"); assert_eq!(err_code(&rw.call(t, a.clone())), "EXISTS", "{t} must not replace") }
    // an input is never overwritten, even by asking for its own name
    let before = std::fs::read(dir.join("small-circular.gb")).unwrap();
    assert_eq!(err_code(&rw.call("export_sbol3", json!({"file": "small-circular.gb", "output_path": "small-circular.gb"}))), "EXISTS");
    assert_eq!(before, std::fs::read(dir.join("small-circular.gb")).unwrap());
    // outside the folder, and through ..
    let outside = std::env::temp_dir().join(format!("clonebio-outside-{}.gb", std::process::id()));
    assert_eq!(err_code(&rw.call("write_sequence_file", json!({"sequence": "ACGTACGTACGT", "output_path": outside.to_str().unwrap()}))), "PATH_REFUSED");
    assert_eq!(err_code(&rw.call("write_sequence_file", json!({"sequence": "ACGTACGTACGT", "output_path": "../escape.gb"}))), "PATH_REFUSED");
    assert!(!outside.exists());
    // reads are confined too, for the tools that take paths in unusual places
    assert_eq!(err_code(&rw.call("structure_summary", json!({"file": "../etc/passwd"}))), "PATH_REFUSED");
    assert_eq!(err_code(&rw.call("sanger_verify", json!({"reference_sequence": "ACGTACGTAC", "trace_files": ["/etc/hosts"]}))), "PATH_REFUSED");
    assert_eq!(err_code(&rw.call("design_golden_gate_assembly", json!({"docs": [{"file": "/etc/hosts"}], "enzyme": "BsaI", "parts": [{"doc": 1}, {"doc": 1}]}))), "PATH_REFUSED");
    assert_eq!(err_code(&rw.call("crispr_genome_offtargets", json!({"file": "/etc/hosts", "guide": "GATTACAGATTACAGATTAC"}))), "PATH_REFUSED");
}

// ── the stdio protocol, from a cold start ──

#[test]
fn stdio_end_to_end_with_the_initialize_handshake() {
    let dir = folder("stdio");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    s.send(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}));
    let r = s.recv();
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r["result"]["serverInfo"]["name"], "clonebio");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    s.send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    let l = s.recv();
    assert_eq!(l["id"], 2);
    assert_eq!(l["result"]["tools"].as_array().unwrap().len(), TOOL_COUNT);
    s.send(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "reverse_complement", "arguments": {"sequence": "GGATCC"}}}));
    let c = s.recv();
    assert_eq!(c["id"], 3);
    assert_eq!(c["result"]["structuredContent"]["reverseComplement"], "GGATCC");
    assert_eq!(c["result"]["isError"], json!(false));
    // an unknown tool is a protocol error, a bad argument a tool error
    s.send(json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "no_such_tool", "arguments": {}}}));
    assert_eq!(s.recv()["error"]["code"], -32602);
    // closing stdin ends the server cleanly
    drop(s.stdin.take());
    let status = s.child.wait().unwrap();
    assert!(status.success(), "{status:?}");
}

// ── the tools added to match pStash and to register the later modules ──

#[test]
fn methylation_filters_on_digest_and_sites() {
    let dir = folder("meth");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    // small-circular.gb has three ClaI sites; two overlap a GATC (Dam) and are blocked
    let all = s.call("digest", json!({"file": "small-circular.gb", "enzymes": "ClaI"}));
    assert_eq!(all["result"]["structuredContent"]["cuts"].as_array().unwrap().len(), 3);
    let skip = s.call("digest", json!({"file": "small-circular.gb", "enzymes": "ClaI", "blocked_by_methylation": "skip"}));
    let v = &skip["result"]["structuredContent"];
    assert_eq!(v["cuts"].as_array().unwrap().len(), 1);
    assert_eq!(v["perEnzyme"][0]["blockedByMethylation"], json!(2));
    // a dam- strain (dam:false) blocks nothing
    let dam = s.call("digest", json!({"file": "small-circular.gb", "enzymes": "ClaI", "blocked_by_methylation": "skip", "dam": false}));
    assert_eq!(dam["result"]["structuredContent"]["cuts"].as_array().unwrap().len(), 3);
    let only = s.call("find_enzyme_sites", json!({"file": "small-circular.gb", "enzymes": "ClaI,EcoRI", "blocked_by_methylation": "only"}));
    let e = &only["result"]["structuredContent"]["enzymes"];
    assert_eq!((e[0]["count"].clone(), e[0]["sitesInSequence"].clone(), e[1]["count"].clone()), (json!(2), json!(3), json!(0)));
    let excl = s.call("find_enzyme_sites", json!({"file": "small-circular.gb", "enzymes": "ClaI", "blocked_by_methylation": "exclude"}));
    assert_eq!(excl["result"]["structuredContent"]["enzymes"][0]["count"], json!(1));
    assert_eq!(err_code(&s.call("digest", json!({"file": "small-circular.gb", "enzymes": "ClaI", "blocked_by_methylation": "maybe"}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("find_enzyme_sites", json!({"file": "small-circular.gb", "enzymes": "ClaI", "blocked_by_methylation": "maybe"}))), "BAD_ARGUMENT");
}

#[test]
fn convert_file_writes_the_new_formats_and_they_read_back() {
    let dir = folder("formats");
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--allow-write"]);
    let listed = s.tools();
    let conv = listed.iter().find(|t| t["name"] == "convert_file").unwrap();
    let ids: Vec<&str> = conv["inputSchema"]["properties"]["format"]["enum"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for id in ["dna", "rna", "prot", "xdna", "sbol2", "sbol3", "ape", "gcg", "fastq", "clustal", "stockholm", "phylip", "gbk", "embl", "gff3"] { assert!(ids.contains(&id), "convert_file does not list {id}") }
    // the formats a record can be read back from
    for (id, out) in [("dna", "out.dna"), ("xdna", "out.xdna"), ("ape", "out.ape"), ("sbol2", "out.sbol"), ("gcg", "out.gcg"), ("fastq", "out.fq")] {
        let r = s.call("convert_file", json!({"file": "small-circular.gb", "output_path": out, "format": id}));
        assert_eq!(r["result"]["isError"], json!(false), "{id}: {r}");
        assert!(dir.join(out).metadata().unwrap().len() > 0, "{id}");
        let back = s.call("sequence_info", json!({"file": out}));
        assert_eq!(back["result"]["structuredContent"]["items"][0]["length"], json!(2657), "{id} reads back with the same length");
    }
    // SnapGene keeps the annotations
    let back = s.call("sequence_info", json!({"file": "out.dna"}));
    assert_eq!(back["result"]["structuredContent"]["items"][0]["features"], json!(4));
    // a protein goes to .prot, not to a nucleotide format
    let r = s.call("write_sequence_file", json!({"sequence": "ACGTACGTACGTAAA", "output_path": "w.dna"}));
    assert_eq!(r["result"]["isError"], json!(false), "{r}");
    assert_eq!(s.call("sequence_info", json!({"file": "w.dna"}))["result"]["structuredContent"]["items"][0]["length"], json!(15));
    // an alignment takes every record
    std::fs::write(dir.join("two.fa"), ">a\nACGTACGTAC\n>b\nACGTACGAAC\n").unwrap();
    let r = s.call("convert_file", json!({"file": "two.fa", "output_path": "two.aln", "format": "clustal", "all_records": true}));
    assert_eq!(r["result"]["isError"], json!(false), "{r}");
    assert!(std::fs::read_to_string(dir.join("two.aln")).unwrap().contains("CLUSTAL"));
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "two.fa", "output_path": "x.zzz"}))), "FORMAT_UNKNOWN");
    assert_eq!(err_code(&s.call("convert_file", json!({"file": "two.fa", "output_path": "y.fa", "surprise": 1}))), "BAD_ARGUMENT");
}

#[test]
fn new_tools_are_strict_bounded_and_say_what_is_wrong() {
    let dir = folder("strict");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    // unknown arguments are refused by name
    for (t, a) in [("qpcr_design", json!({"file": "genome.fa", "nonsense": 1})), ("lamp_design", json!({"file": "genome.fa", "nonsense": 1})), ("cas13_design", json!({"file": "gene.fa", "nonsense": 1})),
                   ("construct_search_motif", json!({"file": "gene.fa", "query": "A", "nonsense": 1})), ("fold_rna", json!({"sequence": "GGGAAACCC", "nonsense": 1})), ("gateway_detect_sites", json!({"file": "donor.gb", "nonsense": 1}))] {
        assert_eq!(err_code(&s.call(t, a)), "BAD_ARGUMENT", "{t}");
    }
    // design failures are reported, not hidden
    assert_eq!(err_code(&s.call("cas13_design", json!({"file": "gene.fa", "enzyme": "cas13z"}))), "DESIGN_FAILED");
    assert_eq!(err_code(&s.call("prime_edit_design", json!({"file": "amplicon.fa", "edit_start": 9999, "new_seq": "A"}))), "DESIGN_FAILED");
    assert_eq!(err_code(&s.call("prime_edit_design", json!({"file": "amplicon.fa"}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("qpcr_design", json!({"file": "genome.fa", "chemistry": "fret", "region": {"start": 1000, "end": 1400}}))), "DESIGN_FAILED");
    assert_eq!(err_code(&s.call("qpcr_design", json!({"file": "genome.fa", "region": {"start": 20, "end": 10}}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("qpcr_design", json!({"file": "genome.fa", "max_results": 99}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("fold_rna", json!({"sequence": "ACGU".repeat(400)}))), "TOO_LARGE");
    assert_eq!(err_code(&s.call("fold_rna", json!({"sequence": "GGGXAAACCC"}))), "FOLD_FAILED");
    assert_eq!(err_code(&s.call("eval_rna_structure", json!({"sequence": "GGGAAACCC", "structure": "((...))"}))), "FOLD_FAILED");
    assert_eq!(err_code(&s.call("snapgene_history", json!({"file": "gene.fa"}))), "NOT_SNAPGENE");
    assert_eq!(err_code(&s.call("gateway_reaction", json!({"reaction": "XX", "vector": {"file": "donor.gb"}, "insert": {"file": "attb-product.gb"}}))), "BAD_ARGUMENT");
    // a reaction with the wrong molecules is a result with errors, not a crash
    let r = s.call("gateway_reaction", json!({"reaction": "LR", "vector": {"file": "donor.gb"}, "insert": {"file": "attb-product.gb"}}));
    assert_eq!(r["result"]["structuredContent"]["ok"], json!(false));
    assert!(!r["result"]["structuredContent"]["errors"].as_array().unwrap().is_empty());
    // search: bounded hits, a bad pattern named, a hostile pattern stopped by its step budget
    let r = s.call("construct_search_motif", json!({"file": "genome.fa", "query": "A", "mode": "regex", "limit": 5}));
    let v = &r["result"]["structuredContent"];
    assert_eq!((v["hits"].as_array().unwrap().len(), v["truncated"].clone()), (5, json!(true)));
    assert!(v["hitsTotal"].as_u64().unwrap() > 1000);
    assert_eq!(err_code(&s.call("construct_search_motif", json!({"file": "gene.fa", "query": "A(", "mode": "regex"}))), "BAD_PATTERN");
    assert_eq!(err_code(&s.call("construct_search_motif", json!({"file": "gene.fa", "query": "G--G", "mode": "prosite"}))), "BAD_PATTERN");
    assert_eq!(err_code(&s.call("construct_search_motif", json!({"file": "genome.fa", "query": "(A*)*C", "mode": "regex"}))), "PATTERN_TOO_COMPLEX");
    // regex and PROSITE agree with a hand count: the Golden Gate site GGTCTC is at 10, 52, 94 of gene.fa, and AAGCTT follows it
    let r = s.call("construct_search_motif", json!({"file": "gene.fa", "query": "GGTCTC", "mode": "regex", "strand": "forward"}));
    let starts: Vec<i64> = r["result"]["structuredContent"]["hits"].as_array().unwrap().iter().map(|h| h["start"].as_i64().unwrap()).collect();
    assert_eq!(starts, [10, 52, 94]);
    let r = s.call("construct_search_motif", json!({"file": "gene.fa", "query": "M-x-L", "mode": "prosite", "strand": "forward"}));
    assert_eq!(r["result"]["structuredContent"]["hits"][0]["protein"], json!("MGL"), "{r}");
    // editing: bad ranges and letters are refused; a preview writes nothing and works read-only
    assert_eq!(err_code(&s.call("construct_edit_sequence", json!({"file": "small-circular.gb", "operation": "delete", "start": 10, "end": 99999}))), "BAD_ARGUMENT");
    assert_eq!(err_code(&s.call("construct_edit_sequence", json!({"file": "small-circular.gb", "operation": "insert", "position": 5, "new_sequence": "GGZZ"}))), "BAD_SEQUENCE");
    let r = s.call("construct_edit_sequence", json!({"file": "small-circular.gb", "operation": "replace", "start": 1, "end": 3, "new_sequence": "TTT"}));
    assert_eq!(r["result"]["isError"], json!(false), "{r}");
    assert_eq!(r["result"]["structuredContent"]["written"], Value::Null);
    assert_eq!(err_code(&s.call("construct_edit_sequence", json!({"file": "small-circular.gb", "operation": "delete", "start": 1, "end": 3, "output_path": "d.gb"}))), "WRITE_DISABLED");
    assert!(!dir.join("d.gb").exists());
    // diff: features follow the bases
    let ins = s.call("construct_edit_sequence", json!({"file": "small-circular.gb", "operation": "insert", "position": 50, "new_sequence": "GGATCCGGATCC"}));
    let new_seq = ins["result"]["structuredContent"]["after"]["sequence"].as_str().unwrap().to_string();
    std::fs::write(dir.join("edited.fa"), format!(">edited\n{new_seq}\n")).unwrap();
    let r = s.call("construct_diff", json!({"a": {"file": "small-circular.gb"}, "b": {"file": "edited.fa"}}));
    assert_eq!(r["result"]["structuredContent"]["sequence"]["edits"][0]["ins"], json!("GGATCCGGATCC"));
    // TA cloning needs a circular vector
    assert_eq!(err_code(&s.call("design_ta_blunt_clone", json!({"vector": {"file": "gene.fa"}, "insert": {"file": "gene.fa"}, "site": {"after": 5}}))), "BAD_ARGUMENT");
    // amplicon: the per-position table is off unless asked for, and capped
    let g = "CAAACGTACCGAACCGAAAT";
    let r = s.call("amplicon_analyze", json!({"reference_file": "amplicon.fa", "fastq1": "reads.fastq", "guide": g}));
    assert!(r["result"]["structuredContent"].get("positions").is_none());
    assert_eq!(r["result"]["structuredContent"]["positionsOmitted"], json!(120));
    let r = s.call("amplicon_analyze", json!({"reference_file": "amplicon.fa", "fastq1": "reads.fastq", "guide": g, "include_positions": true}));
    assert_eq!(r["result"]["structuredContent"]["positions"].as_array().unwrap().len(), 120);
    assert_eq!(err_code(&s.call("amplicon_analyze", json!({"reference_file": "amplicon.fa", "fastq1": "gene.fa", "guide": g}))), "ANALYSIS_FAILED");
}

#[test]
fn new_tools_stay_inside_the_allowed_folder_and_the_writers_refuse_without_allow_write() {
    let dir = folder("confine");
    let mut ro = Server::start(&["--root", dir.to_str().unwrap()]);
    let g = "CAAACGTACCGAACCGAAAT";
    for (t, a) in [("ice_analyze", json!({"control_file": "/etc/hosts", "edited_file": "edited.ab1", "guide": g})), ("ice_analyze", json!({"control_file": "control.ab1", "edited_file": "../edited.ab1", "guide": g})),
                   ("amplicon_analyze", json!({"reference_file": "amplicon.fa", "fastq1": "/etc/hosts"})), ("amplicon_analyze", json!({"reference_file": "amplicon.fa", "fastq1": "reads.fastq", "fastq2": "../reads.fastq"})),
                   ("snapgene_history", json!({"file": "/etc/hosts"})), ("gateway_detect_sites", json!({"file": "../etc/hosts"})), ("qpcr_design", json!({"file": "/etc/hosts"})),
                   ("qpcr_design", json!({"file": "genome.fa", "others": [{"name": "x", "file": "/etc/hosts"}]})), ("cas13_design", json!({"file": "/etc/hosts"})), ("construct_diff", json!({"a": {"file": "/etc/hosts"}, "b": {"file": "gene.fa"}})),
                   ("construct_search_motif", json!({"file": "/etc/hosts", "query": "A"})), ("gateway_reaction", json!({"reaction": "BP", "vector": {"file": "/etc/hosts"}, "insert": {"file": "attb-product.gb"}}))] {
        assert_eq!(err_code(&ro.call(t, a.clone())), "PATH_REFUSED", "{t} {a}");
    }
    let writes = [
        ("write_amplicon_tables", json!({"reference_file": "amplicon.fa", "fastq1": "reads.fastq", "guide": g, "table": "summary", "output_path": "t.txt"})),
        ("construct_edit_sequence", json!({"file": "small-circular.gb", "operation": "delete", "start": 1, "end": 3, "output_path": "t.gb"})),
    ];
    for (t, a) in &writes { assert_eq!(err_code(&ro.call(t, a.clone())), "WRITE_DISABLED", "{t}"); assert!(!dir.join(a["output_path"].as_str().unwrap()).exists()) }
    let mut rw = Server::start(&["--root", dir.to_str().unwrap(), "--allow-write"]);
    for (t, a) in &writes { assert_eq!(rw.call(t, a.clone())["result"]["isError"], json!(false), "{t}"); assert_eq!(err_code(&rw.call(t, a.clone())), "EXISTS", "{t} must not replace") }
    let mut bad = writes[0].1.clone(); bad["output_path"] = json!("../escape.txt");
    assert_eq!(err_code(&rw.call("write_amplicon_tables", bad)), "PATH_REFUSED");
    let mut bad = writes[1].1.clone(); bad["output_path"] = json!("small-circular.gb");
    assert_eq!(err_code(&rw.call("construct_edit_sequence", bad)), "EXISTS");
}

#[test]
fn gateway_bp_through_the_server() {
    let dir = folder("gw");
    let mut s = Server::start(&["--root", dir.to_str().unwrap(), "--allow-write"]);
    let refs = s.call("gateway_references", json!({}));
    assert_eq!(refs["result"]["structuredContent"]["references"].as_array().unwrap().len(), 8);
    let bp = s.call("gateway_reaction", json!({"reaction": "bp", "vector": {"file": "donor.gb"}, "insert": {"file": "attb-product.gb"}}));
    let v = &bp["result"]["structuredContent"];
    assert_eq!(v["ok"], json!(true), "{bp}");
    assert_eq!(v["productSites"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect::<Vec<_>>(), ["attL1", "attL2"]);
    // positions are 1-based and inclusive: the site read back from the product's own sequence is exactly the reference
    let prod = v["product"]["sequence"].as_str().unwrap().to_string();
    let s1 = &v["productSites"][0];
    let (st, en) = (s1["start"].as_u64().unwrap() as usize, s1["end"].as_u64().unwrap() as usize);
    let attl1 = &prod[st - 1..en];
    assert_eq!(attl1.len(), 100, "attL1 is 100 bases");
    // save the entry clone and read its att sites back from the file
    let w = s.call("write_sequence_file", json!({"sequence": prod, "name": "entry", "circular": true, "output_path": "entry.gb", "features": []}));
    assert_eq!(w["result"]["isError"], json!(false), "{w}");
    let d = s.call("gateway_detect_sites", json!({"file": "entry.gb"}));
    assert_eq!(d["result"]["structuredContent"]["sites"].as_array().unwrap().len(), 2);
}

#[test]
fn snapgene_history_reads_the_nodes_and_one_earlier_sequence() {
    let dir = folder("hist");
    let mut s = Server::start(&["--root", dir.to_str().unwrap()]);
    let r = s.call("snapgene_history", json!({"file": "history.dna", "node_id": 0}));
    let v = &r["result"]["structuredContent"];
    assert_eq!(v["nodesTotal"], json!(3));
    assert_eq!(v["nodes"][0]["comment"], json!("pUC-like backbone, before the fragment was added"));
    assert_eq!(v["node"]["length"], json!(69));
    assert_eq!(v["node"]["sequence"].as_str().unwrap().len(), 69);
    let r = s.call("snapgene_history", json!({"file": "history.dna", "limit": 1}));
    assert_eq!((r["result"]["structuredContent"]["nodes"].as_array().unwrap().len(), r["result"]["structuredContent"]["truncated"].clone()), (1, json!(true)));
    assert_eq!(err_code(&s.call("snapgene_history", json!({"file": "history.dna", "node_id": 99}))), "BAD_ARGUMENT");
}
