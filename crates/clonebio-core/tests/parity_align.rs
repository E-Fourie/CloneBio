//! Parity tests for the `align` group: align, phylo, contig, variant, tracks, trace_qc, fastqreport, repstats, logo, compare.
//! The fixtures are written by `d415f88:scripts/parity/align.js` (run `node d415f88:scripts/rust-parity-gen.js`) from the JavaScript the Rust replaces.
//! Each case holds the JS result (`out`) or the JS error message (`err`); the Rust must give the same value, or the same message.
mod common;

use clonebio_core::align::{self, Mode, Molecule, Options};
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

/// Compares two JSON values. A number is a number whether the JS wrote `5` or the Rust wrote `5.0`. `tol` is the largest
/// allowed relative difference between two floating-point numbers (0 means they must be identical); it is only used where
/// the JS and Rust maths libraries (`exp`, `log`, `pow`) are allowed to differ in the last digits.
fn same(a: &Value, b: &Value, tol: f64, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if x == y { return Ok(()) }
            if tol > 0.0 && (x - y).abs() <= tol * x.abs().max(y.abs()).max(1e-300) + 1e-300 { return Ok(()) }
            Err(format!("{path}: {x} vs {y}"))
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() { return Err(format!("{path}: array length {} vs {}", x.len(), y.len())) }
            for (i, (p, q)) in x.iter().zip(y).enumerate() { same(p, q, tol, &format!("{path}[{i}]"))? }
            Ok(())
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys() { if !y.contains_key(k) { return Err(format!("{path}: key {k} only on the left")) } }
            for k in y.keys() { if !x.contains_key(k) { return Err(format!("{path}: key {k} only on the right")) } }
            for (k, v) in x { same(v, &y[k], tol, &format!("{path}.{k}"))? }
            Ok(())
        }
        _ => if a == b { Ok(()) } else { Err(format!("{path}: {a} vs {b}")) },
    }
}

/// Checks one case: `got` is the Rust result, the case holds the JS `out` or `err`.
fn check(case: &Value, got: Result<Value, String>, tol: f64, what: &str) {
    match (case.get("err"), got) {
        (Some(e), Err(g)) => assert_eq!(e.as_str().unwrap(), g, "{what}: error message"),
        (Some(e), Ok(g)) => panic!("{what}: JS threw {e}, Rust gave {g}"),
        (None, Err(g)) => panic!("{what}: Rust failed with {g:?}; JS gave {}", case["out"]),
        (None, Ok(g)) => if let Err(m) = same(&case["out"], &g, tol, "") { panic!("{what}: {m}\n  JS:   {}\n  Rust: {g}", case["out"]) },
    }
}

fn val<T: serde::Serialize>(r: Result<T, String>) -> Result<Value, String> { r.map(|x| serde_json::to_value(x).unwrap()) }
fn strs(v: &Value) -> Vec<String> { v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect() }

fn opts_from(v: Option<&Value>, default_mode: Mode) -> Options {
    let mut o = Options { mode: default_mode, ..Default::default() };
    let Some(Value::Object(m)) = v else { return o };
    if let Some(x) = m.get("mode") { o.mode = match x.as_str().unwrap() { "local" => Mode::Local, "overlap" => Mode::Overlap, _ => Mode::Global } }
    if m.get("molecule").and_then(|x| x.as_str()) == Some("protein") { o.molecule = Molecule::Protein }
    if let Some(x) = m.get("match") { o.match_score = x.as_f64().unwrap() }
    if let Some(x) = m.get("mismatch") { o.mismatch = x.as_f64().unwrap() }
    if let Some(x) = m.get("gapOpen") { o.gap_open = x.as_f64().unwrap() }
    if let Some(x) = m.get("gapExtend") { o.gap_extend = x.as_f64().unwrap() }
    if let Some(x) = m.get("exactCells") { o.exact_cells = Some(x.as_f64().unwrap()) }
    if m.get("band") == Some(&json!(false)) { o.band = false }
    if let Some(x) = m.get("center") { o.center = x.as_u64().map(|c| c as usize) }
    o
}

// ── align ──

#[test]
fn pairwise_matches_js() {
    let cases = fixture("parity-align-pairwise.json");
    let (mut banded, mut errors) = (0, 0);
    for (i, c) in cases.as_array().unwrap().iter().enumerate() {
        let o = opts_from(Some(&c["opts"]), Mode::Global);
        let (a, b) = (c["a"].as_str().unwrap(), c["b"].as_str().unwrap());
        let got = match c["fn"].as_str().unwrap() {
            "pairwise" => align::pairwise(a, b, &o),
            _ => align::pairwise_reference(a, b, &o),
        };
        if c.get("err").is_some() { errors += 1 }
        if c["out"].get("banded").is_some() { banded += 1 }
        check(c, val(got), 0.0, &format!("pairwise case {i} ({} {:?})", c["fn"], c["opts"]));
    }
    assert!(banded >= 5, "the banded path should be exercised ({banded})");
    assert!(errors >= 1);
}

#[test]
fn multiple_progressive_and_profiles_match_js() {
    for (i, c) in fixture("parity-align-multi.json").as_array().unwrap().iter().enumerate() {
        let args = c["args"].as_array().unwrap();
        let what = format!("multi case {i} ({})", c["fn"]);
        let got = match c["fn"].as_str().unwrap() {
            "multiple" => val(align::multiple(&strs(&args[0]), &opts_from(args.get(1), Mode::Global))),
            "progressive" => val(align::progressive(&strs(&args[0]), &opts_from(args.get(1), Mode::Global))),
            "alignProfiles" => val(align::align_profiles(&strs(&args[0]), &strs(&args[1]), &opts_from(args.get(2), Mode::Global))),
            "addToAlignment" => val(align::add_to_alignment(&strs(&args[0]), &strs(&args[1]), &opts_from(args.get(2), Mode::Global))),
            f => panic!("{f}"),
        };
        check(c, got, 0.0, &what);
    }
}

#[test]
fn variants_consensus_and_reads_match_js() {
    for (i, c) in fixture("parity-align-misc.json").as_array().unwrap().iter().enumerate() {
        let args = c["args"].as_array().unwrap();
        let what = format!("misc case {i} ({})", c["fn"]);
        let got = match c["fn"].as_str().unwrap() {
            "variants" => Ok(serde_json::to_value(align::variants(args[0].as_str().unwrap(), args[1].as_str().unwrap())).unwrap()),
            "consensus" => val(align::consensus(&args[0].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_string()).collect::<Vec<_>>())),
            "readAgainstReference" => val(align::read_against_reference(args[0].as_str().unwrap(), args[1].as_str().unwrap(), &opts_from(args.get(2), Mode::Overlap))),
            f => panic!("{f}"),
        };
        check(c, got, 0.0, &what);
    }
}

// ── tracks ──

#[test]
fn tracks_match_js() {
    for (i, c) in fixture("parity-align-tracks.json").as_array().unwrap().iter().enumerate() {
        let got = Ok(serde_json::to_value(clonebio_core::tracks::from_rows(c["ref"].as_str().unwrap(), c["read"].as_str().unwrap())).unwrap());
        check(c, got, 0.0, &format!("tracks case {i}"));
    }
}

// ── logo ──
// The logo's numbers go through log2, which the JS engine and the Rust maths library may round differently in the last
// digit, so floating-point values are compared to 1e-12 relative.

fn column_opts(o: &Value) -> clonebio_core::logo::ColumnOpts {
    let mut c = clonebio_core::logo::ColumnOpts::default();
    c.protein = o["molecule"] == "protein";
    if o["correction"] == json!(false) { c.correction = false }
    c.from = o.get("from").and_then(|x| x.as_f64());
    c.to = o.get("to").and_then(|x| x.as_f64());
    c
}

#[test]
fn logo_matches_js() {
    use clonebio_core::logo;
    for (i, c) in fixture("parity-align-logo.json").as_array().unwrap().iter().enumerate() {
        let rows = strs(&c["rows"]);
        let o = &c["opts"];
        let co = column_opts(o);
        let got = match c["fn"].as_str().unwrap() {
            "columns" => val(logo::columns(&rows, &co)),
            "conservation" => val(logo::conservation(&rows, &co)),
            _ => {
                let mut lo = logo::LogoOpts { columns: co, ..Default::default() };
                if let Some(x) = o.get("cw") { lo.cw = x.as_f64().unwrap() }
                if let Some(x) = o.get("bitHeight") { lo.bit_height = x.as_f64().unwrap() }
                if let Some(x) = o.get("margin") { lo.margin = x.as_f64().unwrap() }
                if let Some(x) = o.get("title") { lo.title = x.as_str().unwrap().to_string() }
                logo::logo_scene(&rows, &lo)
            }
        };
        check(c, got, 1e-12, &format!("logo case {i} ({})", c["fn"]));
    }
}

// ── trace_qc ──

fn trace_at(i: &Value) -> clonebio_core::trace_qc::Trace {
    let all = fixture("parity-align-trace-traces.json");
    serde_json::from_value(all[i.as_u64().unwrap() as usize].clone()).unwrap()
}

#[test]
fn trace_qc_trim_matches_js() {
    use clonebio_core::trace_qc::{self as q, TrimOpts};
    let all = fixture("parity-align-trace-traces.json");
    for (i, c) in fixture("parity-align-trace-trim.json").as_array().unwrap().iter().enumerate() {
        let t: q::Trace = serde_json::from_value(all[c["ti"].as_u64().unwrap() as usize].clone()).unwrap();
        if c.get("fn") == Some(&json!("apply")) {
            let tr: q::Trim = serde_json::from_value(c["trim"].clone()).unwrap();
            check(c, Ok(serde_json::to_value(q::apply_trim(&t, &tr)).unwrap()), 0.0, &format!("apply case {i}"));
            continue;
        }
        let o = c.get("opts").cloned().unwrap_or(Value::Null);
        let f = |k: &str| o.get(k).and_then(|x| x.as_f64());
        let opts = TrimOpts { min_q: f("minQ"), window: f("window"), from: f("from"), to: f("to"), mask_blobs: o["maskBlobs"] != json!(false), ..Default::default() };
        check(c, Ok(serde_json::to_value(q::trim(&t, &opts)).unwrap()), 0.0, &format!("trim case {i}"));
    }
}

#[test]
fn trace_qc_blobs_and_mixed_peaks_match_js() {
    use clonebio_core::trace_qc::{self as q, BlobOpts, MixedOpts};
    let all = fixture("parity-align-trace-traces.json");
    for (i, c) in fixture("parity-align-trace-blobs.json").as_array().unwrap().iter().enumerate() {
        let t: q::Trace = serde_json::from_value(all[c["ti"].as_u64().unwrap() as usize].clone()).unwrap();
        let o = match c.get("opts") { Some(o) => BlobOpts { wide: o["wide"].as_f64().unwrap(), max_q: o["maxQ"].as_f64().unwrap(), gap: o["gap"].as_f64().unwrap(), pad: o["pad"].as_f64().unwrap() }, None => BlobOpts::default() };
        check(c, Ok(serde_json::to_value(q::find_blobs(&t, &o)).unwrap()), 0.0, &format!("blobs case {i}"));
    }
    for (i, c) in fixture("parity-align-trace-mixed.json").as_array().unwrap().iter().enumerate() {
        if let Some("code") = c.get("fn").and_then(|f| f.as_str()) {
            let set: Vec<char> = c["set"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().chars().next().unwrap()).collect();
            assert_eq!(json!(q::code_for(&set).to_string()), c["out"], "code case {i}");
            continue;
        }
        let t: q::Trace = serde_json::from_value(all[c["ti"].as_u64().unwrap() as usize].clone()).unwrap();
        if c.get("fn") == Some(&json!("amb")) {
            let m: q::Mixed = serde_json::from_value(c["mixed"].clone()).unwrap();
            let r = c.get("range").filter(|r| r.is_object());
            let (from, to) = (r.and_then(|r| r["from"].as_u64()).map(|x| x as usize), r.and_then(|r| r["to"].as_u64()).map(|x| x as usize));
            assert_eq!(json!(q::with_ambiguity(&t, &m, from, to)), c["out"], "ambiguity case {i}");
            continue;
        }
        let o = match c.get("opts") { Some(o) => MixedOpts { ratio: o["ratio"].as_f64().unwrap(), min_height: o["minHeight"].as_f64().unwrap(), region_window: o["regionWindow"].as_u64().unwrap() as usize, region_count: o["regionCount"].as_u64().unwrap() as usize }, None => MixedOpts::default() };
        check(c, Ok(serde_json::to_value(q::mixed_peaks(&t, &o)).unwrap()), 0.0, &format!("mixed case {i}"));
    }
}

#[test]
fn trace_qc_editor_matches_js() {
    use clonebio_core::trace_qc::{self as q};
    for (i, c) in fixture("parity-align-trace-edit.json").as_array().unwrap().iter().enumerate() {
        if let Some(bad) = c.get("bad") {
            let t: q::Trace = serde_json::from_value(bad.clone()).unwrap();
            assert_eq!(q::Editor::new(&t).err().unwrap().message, c["err"].as_str().unwrap());
            continue;
        }
        let t = trace_at(&c["ti"]);
        let mut ed = q::Editor::new(&t).unwrap();
        for (s, st) in c["steps"].as_array().unwrap().iter().enumerate() {
            let a = st["args"].as_array().unwrap();
            let what = format!("editor case {i} step {s} ({} {:?})", st["op"], a);
            let strarg = |k: usize| a[k].as_str();
            let when = |k: usize| if a[k].is_null() { None } else { Some(&a[k]) };
            let idx = |k: usize| a[k].as_f64().unwrap();
            let res = match st["op"].as_str().unwrap() {
                "set" => ed.set(idx(0), strarg(1), strarg(2), when(3)),
                "remove" => ed.remove(idx(0), strarg(1), when(2)),
                "insert" => ed.insert(idx(0), strarg(1), strarg(2), when(3)),
                _ => ed.undo(when(0)),
            };
            match (st["res"].get("err"), res) {
                (Some(e), Err(g)) => { assert_eq!(e.as_str().unwrap(), g.message, "{what}"); assert_eq!(st["res"]["code"].as_str().unwrap(), g.code, "{what}") }
                (None, Ok(g)) => if let Err(m) = same(&st["res"]["out"], &serde_json::to_value(g).unwrap(), 0.0, "") { panic!("{what}: {m}") },
                (e, g) => panic!("{what}: JS {e:?}, Rust {g:?}"),
            }
            let mut cur = serde_json::to_value(ed.current()).unwrap();
            cur.as_object_mut().unwrap().remove("traces");
            if let Err(m) = same(&st["current"], &cur, 0.0, "") { panic!("{what} current: {m}") }
            assert_eq!(st["canUndo"].as_bool().unwrap(), ed.can_undo(), "{what}");
            if let Err(m) = same(&st["diff"], &serde_json::to_value(ed.diff()).unwrap(), 0.0, "") { panic!("{what} diff: {m}") }
        }
        assert!(same(&c["original"], &serde_json::to_value(ed.original()).unwrap(), 0.0, "").is_ok());
        assert!(same(&c["log"], &serde_json::to_value(ed.log()).unwrap(), 0.0, "").is_ok(), "log case {i}");
        assert_eq!(c["logText"].as_str().unwrap(), ed.log_text(), "log text case {i}");
        assert_eq!(serde_json::to_value(ed.current().traces).unwrap(), serde_json::to_value(&t.traces).unwrap());
    }
}

// ── fastqreport ──

/// A fastqreport case: the JS result, or its error message, code and line.
fn check_fastq<T: serde::Serialize>(c: &Value, got: Result<T, clonebio_core::fastqreport::FastqError>, what: &str) {
    match (c.get("err"), got) {
        (Some(e), Err(g)) => {
            assert_eq!(e.as_str().unwrap(), g.message, "{what}: message");
            assert_eq!(c["code"].as_str().unwrap_or(""), g.code, "{what}: code");
            assert_eq!(c["line"].as_u64().unwrap_or(0) as usize, g.line, "{what}: line");
        }
        (Some(e), Ok(_)) => panic!("{what}: JS threw {e}, Rust succeeded"),
        (None, Err(g)) => panic!("{what}: Rust failed with {:?}; JS gave {}", g, c["out"]),
        (None, Ok(g)) => if let Err(m) = same(&c["out"], &serde_json::to_value(g).unwrap(), 0.0, "") { panic!("{what}: {m}") },
    }
}

#[test]
fn fastq_summary_matches_js() {
    use clonebio_core::fastqreport;
    let (mut errs, mut ok) = (0, 0);
    for (i, c) in fixture("parity-align-fastq-summary.json").as_array().unwrap().iter().enumerate() {
        let max = c.get("max").and_then(|m| m.as_f64());
        let text = if c.get("big") == Some(&json!(true)) { format!("@r1\n{}\n+\n{}\n", "A".repeat(1_000_001), "I".repeat(1_000_001)) } else { c["text"].as_str().unwrap().to_string() };
        if c.get("err").is_some() { errs += 1 } else { ok += 1 }
        if c.get("big").is_some() {
            let e = fastqreport::summarise(&text, max).unwrap_err();
            assert_eq!((c["err"].as_str().unwrap(), c["code"].as_str().unwrap(), c["line"].as_u64().unwrap() as usize), (e.message.as_str(), e.code.as_str(), e.line));
            continue;
        }
        check_fastq(c, fastqreport::summarise(&text, max), &format!("summary case {i}: {:?}", &text[..text.len().min(60)]));
    }
    assert!(errs >= 10 && ok >= 30, "errors {errs}, ok {ok}");
}

#[test]
fn fastq_barcode_lists_match_js() {
    use clonebio_core::fastqreport;
    for (i, c) in fixture("parity-align-fastq-parse.json").as_array().unwrap().iter().enumerate() {
        check_fastq(c, fastqreport::parse_barcodes(c["text"].as_str().unwrap()), &format!("parse case {i}: {:?}", c["text"]));
    }
}

fn barcodes_of(v: &Value) -> Option<Vec<clonebio_core::fastqreport::Barcode>> {
    // a barcode with no name or no sequence cannot be written as a typed barcode; the worker handler covers those
    v.as_array().unwrap().iter().map(|b| Some(clonebio_core::fastqreport::Barcode { name: b.get("name")?.as_str()?.to_string(), seq: b.get("seq")?.as_str()?.to_string() })).collect()
}

#[test]
fn fastq_barcode_report_and_csv_match_js() {
    use clonebio_core::fastqreport::{self, BarcodeOpts};
    let (mut errs, mut ok, mut skipped) = (0, 0, 0);
    for (i, c) in fixture("parity-align-fastq-barcodes.json").as_array().unwrap().iter().enumerate() {
        let Some(list) = barcodes_of(&c["barcodes"]) else { skipped += 1; continue };
        let o = c.get("opts").cloned().unwrap_or(Value::Null);
        let mm = match o.get("maxMismatch") { None => None, Some(Value::Number(n)) => n.as_f64(), Some(_) => Some(f64::NAN) };
        let bo = BarcodeOpts { max_mismatch: mm, at_end: o["where"] == "end", max_records: o.get("maxRecords").and_then(|x| x.as_f64()) };
        if c.get("err").is_some() { errs += 1 } else { ok += 1 }
        check_fastq(c, fastqreport::barcode_report(c["text"].as_str().unwrap(), &list, &bo), &format!("barcode case {i}"));
    }
    assert!(errs >= 10 && ok >= 20 && skipped <= 2, "errors {errs}, ok {ok}, skipped {skipped}");
    // the CSV is checked on the reports the JS made, so a difference in the report cannot hide one in the CSV
    for (i, c) in fixture("parity-align-fastq-csv.json").as_array().unwrap().iter().enumerate() {
        let rep: fastqreport::BarcodeReport = serde_json::from_value(c["report"].clone()).unwrap();
        assert_eq!(fastqreport::barcode_csv(&rep), c["out"].as_str().unwrap(), "csv case {i}");
    }
}

#[test]
fn fastq_worker_handler_matches_js() {
    use clonebio_core::fastqreport;
    for (i, c) in fixture("parity-align-fastq-handle.json").as_array().unwrap().iter().enumerate() {
        let got = fastqreport::handle(&c["msg"]);
        if let Err(m) = same(&c["out"], &got, 0.0, "") { panic!("handle case {i} ({}): {m}\n  JS:   {}\n  Rust: {got}", c["msg"], c["out"]) }
    }
}

// ── repstats ──
// exp, ln and sin may differ from the JS engine in the last digit; the incomplete beta and the bisection pass that on,
// so floating-point values are compared to 1e-9 relative.

fn level_of(c: &Value, key: &str) -> Option<f64> { c.get(key).and_then(|o| o.get("level")).and_then(|x| x.as_f64()) }

#[test]
fn repstats_distribution_matches_js() {
    use clonebio_core::repstats;
    for (i, c) in fixture("parity-align-repstats-dist.json").as_array().unwrap().iter().enumerate() {
        let (x, df) = (c["args"][0].as_f64().unwrap(), c["args"][1].as_f64().unwrap());
        let got = match c["fn"].as_str().unwrap() { "tCdf" => repstats::t_cdf(x, df), _ => repstats::t_quantile(x, df) };
        check(c, got.map(|v| json!(v)), 1e-9, &format!("dist case {i} {} {:?}", c["fn"], c["args"]));
    }
}

#[test]
fn repstats_summary_matches_js() {
    use clonebio_core::repstats;
    for (i, c) in fixture("parity-align-repstats-summary.json").as_array().unwrap().iter().enumerate() {
        check(c, val(repstats::summarise(&c["values"], level_of(c, "opts"))), 1e-9, &format!("summary case {i}: {}", c["values"]));
    }
}

#[test]
fn repstats_replicates_match_js() {
    use clonebio_core::repstats;
    for (i, c) in fixture("parity-align-repstats-reps.json").as_array().unwrap().iter().enumerate() {
        let kind = c.get("opts").and_then(|o| o.get("kind")).and_then(|k| k.as_str());
        check(c, repstats::replicates(&c["groups"], kind, level_of(c, "opts")), 1e-9, &format!("replicates case {i}: {}", c["groups"]));
    }
}

#[test]
fn repstats_welch_matches_js() {
    use clonebio_core::repstats;
    for (i, c) in fixture("parity-align-repstats-compare.json").as_array().unwrap().iter().enumerate() {
        check(c, repstats::compare(&c["a"], &c["b"]), 1e-9, &format!("compare case {i}"));
    }
}

// ── phylo ──

fn tree_of(v: &Value) -> clonebio_core::phylo::Tree { serde_json::from_value(v.clone()).unwrap() }

#[test]
fn phylo_distances_match_js() {
    use clonebio_core::phylo;
    for (i, c) in fixture("parity-align-phylo-distances.json").as_array().unwrap().iter().enumerate() {
        let o = &c["opts"];
        let opts = phylo::DistOpts { jc: o["model"] == "jc", protein: o["molecule"] == "protein" };
        check(c, val(phylo::distances(&strs(&c["rows"]), &opts)), 1e-12, &format!("distances case {i} {:?}", c["rows"]));
    }
}

#[test]
fn phylo_neighbour_joining_matches_js() {
    use clonebio_core::phylo;
    let (mut errs, mut ok) = (0, 0);
    for (i, c) in fixture("parity-align-phylo-nj.json").as_array().unwrap().iter().enumerate() {
        let m = c["matrix"].as_array().unwrap();
        // a ragged matrix cannot be a Vec<Vec<f64>> of the same shape, so read it row by row
        let matrix: Vec<Vec<f64>> = m.iter().map(|r| r.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).collect();
        if c.get("err").is_some() { errs += 1 } else { ok += 1 }
        check(c, val(phylo::neighbour_joining(&matrix, &strs(&c["names"]))), 0.0, &format!("nj case {i}"));
    }
    assert!(errs >= 5 && ok >= 30);
}

#[test]
fn phylo_newick_text_matches_js() {
    use clonebio_core::phylo;
    for (i, c) in fixture("parity-align-phylo-newick.json").as_array().unwrap().iter().enumerate() {
        let digits = c.get("opts").map(|o| o["digits"].as_u64().unwrap() as usize);
        assert_eq!(json!(phylo::newick(&tree_of(&c["tree"]), digits)), c["out"], "newick case {i}: {}", c["tree"]);
    }
}

/// Newick may nest 2000 levels deep, which needs more stack than a test thread has by default (a debug build uses big frames).
fn on_big_stack<F: FnOnce() + Send + 'static>(f: F) { std::thread::Builder::new().stack_size(256 << 20).spawn(f).unwrap().join().unwrap() }

#[test]
fn phylo_parse_newick_matches_js() { on_big_stack(parse_newick_cases) }

fn parse_newick_cases() {
    use clonebio_core::phylo;
    let (mut errs, mut ok) = (0, 0);
    for (i, c) in fixture("parity-align-phylo-parse.json").as_array().unwrap().iter().enumerate() {
        if c.get("err").is_some() { errs += 1 } else { ok += 1 }
        let text = c["text"].as_str().unwrap();
        check(c, val(phylo::parse_newick(text)), 0.0, &format!("parse case {i}: {:?}", &text[..text.len().min(80)]));
    }
    assert!(errs >= 40 && ok >= 40, "errors {errs}, ok {ok}");
    // 2000 levels of nesting is the most that is allowed; the tree is too deep to store as JSON, so only the outcome is pinned
    let deep = fixture("parity-align-phylo-deep.json");
    assert_eq!(phylo::parse_newick(deep["text"].as_str().unwrap()).is_ok(), deep["ok"].as_bool().unwrap());
}

#[test]
fn phylo_path_distances_and_midpoint_match_js() {
    use clonebio_core::phylo;
    for (i, c) in fixture("parity-align-phylo-paths.json").as_array().unwrap().iter().enumerate() {
        check(c, Ok(serde_json::to_value(phylo::path_distances(&tree_of(&c["tree"]))).unwrap()), 0.0, &format!("paths case {i}"));
    }
    for (i, c) in fixture("parity-align-phylo-midpoint.json").as_array().unwrap().iter().enumerate() {
        check(c, Ok(serde_json::to_value(phylo::midpoint_root(&tree_of(&c["tree"]))).unwrap()), 0.0, &format!("midpoint case {i}: {}", c["tree"]));
    }
}

#[test]
fn phylo_tree_scene_matches_js() {
    use clonebio_core::phylo;
    for (i, c) in fixture("parity-align-phylo-scene.json").as_array().unwrap().iter().enumerate() {
        let mut o = phylo::SceneOpts::default();
        if let Some(Value::Object(m)) = c.get("opts") {
            if let Some(x) = m.get("width") { o.width = x.as_f64().unwrap() }
            if let Some(x) = m.get("rowHeight") { o.row_height = x.as_f64().unwrap() }
            if let Some(x) = m.get("size") { o.size = x.as_f64().unwrap() }
            if let Some(x) = m.get("margin") { o.margin = x.as_f64().unwrap() }
            if let Some(x) = m.get("title") { o.title = x.as_str().unwrap().to_string() }
            if m.get("root") == Some(&json!(false)) { o.root = false }
        }
        check(c, Ok(phylo::tree_scene(&tree_of(&c["tree"]), &o)), 1e-12, &format!("scene case {i}"));
    }
}

// ── contig ──
// The column rule uses ln, exp, powf and log10, which the JS engine and the Rust maths library may round differently in the
// last digit, so floating-point values are compared to 1e-9 relative (positions, depths and counts are whole numbers and stay exact).

fn read_in(v: &Value) -> clonebio_core::contig::ReadIn {
    clonebio_core::contig::ReadIn {
        name: v.get("name").and_then(|x| x.as_str()).map(String::from),
        bases: v.get("bases").and_then(|x| x.as_str()).map(String::from),
        quality: v.get("quality").and_then(|x| x.as_array()).map(|a| a.iter().map(|q| q.as_f64().unwrap()).collect()).unwrap_or_default(),
    }
}

fn reads_in(v: &Value) -> Vec<clonebio_core::contig::ReadIn> { v.as_array().unwrap().iter().map(read_in).collect() }

fn verify_opts(v: &Value) -> clonebio_core::contig::VerifyOpts {
    let mut o = clonebio_core::contig::VerifyOpts::default();
    let Value::Object(m) = v else { return o };
    if let Some(x) = m.get("circular") { o.circular = x.as_bool().unwrap() }
    if let Some(x) = m.get("minQ") { o.min_q = x.as_f64().unwrap() }
    if let Some(x) = m.get("minDepth") { o.min_depth = x.as_f64().unwrap() }
    if let Some(x) = m.get("bothStrands") { o.both_strands = x.as_bool().unwrap() }
    if let Some(x) = m.get("minIdentity") { o.min_identity = x.as_f64().unwrap() }
    if let Some(x) = m.get("minAligned") { o.min_aligned = x.as_f64().unwrap() }
    if let Some(x) = m.get("required") {
        o.required = x.as_array().unwrap().iter().map(|r| clonebio_core::contig::Required {
            from: r["from"].as_i64().unwrap(), to: r["to"].as_i64().unwrap(), label: r.get("label").and_then(|l| l.as_str()).map(String::from),
        }).collect();
    }
    o
}

#[test]
fn contig_column_rule_matches_js() {
    use clonebio_core::contig::{consensus_call, Call};
    for (i, c) in fixture("parity-align-contig-column.json").as_array().unwrap().iter().enumerate() {
        let calls: Vec<Call> = c["calls"].as_array().unwrap().iter().map(|k| Call { base: k["base"].as_str().unwrap().chars().next().unwrap(), q: k["q"].as_f64().unwrap() }).collect();
        let r = consensus_call(&calls);
        let posterior: serde_json::Map<String, Value> = r.posterior.iter().map(|(b, p)| (b.to_string(), json!(p))).collect();
        check(c, Ok(json!({ "base": r.base.to_string(), "q": r.q, "posterior": posterior })), 1e-9, &format!("column case {i}"));
    }
}

#[test]
fn contig_assemble_matches_js() {
    use clonebio_core::contig::{assemble, AssembleOpts};
    for (i, c) in fixture("parity-align-contig-assemble.json").as_array().unwrap().iter().enumerate() {
        let mut o = AssembleOpts::default();
        if let Value::Object(m) = &c["opts"] {
            if let Some(x) = m.get("minOverlap") { o.min_overlap = x.as_f64().unwrap() }
            if let Some(x) = m.get("minIdentity") { o.min_identity = x.as_f64().unwrap() }
            if let Some(x) = m.get("flagQ") { o.flag_q = x.as_f64().unwrap() }
            if let Some(x) = m.get("highQ") { o.high_q = x.as_f64().unwrap() }
            if let Some(x) = m.get("weakQ") { o.weak_q = x.as_f64().unwrap() }
        }
        check(c, Ok(serde_json::to_value(assemble(&reads_in(&c["reads"]), &o)).unwrap()), 1e-9, &format!("assemble case {i}"));
    }
}

#[test]
fn contig_verify_and_report_match_js() {
    use clonebio_core::contig::{report_text, verify};
    for (i, c) in fixture("parity-align-contig-verify.json").as_array().unwrap().iter().enumerate() {
        let rep = verify(c["reference"].as_str().unwrap(), &reads_in(&c["reads"]), &verify_opts(&c["opts"]));
        let got = json!({ "report": serde_json::to_value(&rep).unwrap(), "text": report_text(&rep) });
        check(c, Ok(got), 1e-9, &format!("verify case {i}"));
    }
}

#[test]
fn contig_plan_gaps_matches_js() {
    use clonebio_core::contig::{plan_gaps, verify, PlanOpts};
    for (i, c) in fixture("parity-align-contig-plan.json").as_array().unwrap().iter().enumerate() {
        let reference = c["reference"].as_str().unwrap();
        let rep = verify(reference, &reads_in(&c["reads"]), &verify_opts(&c["vopts"]));
        let mut o = PlanOpts::default();
        if let Value::Object(m) = &c["popts"] {
            for (k, v) in m {
                match k.as_str() {
                    "skip" => o.skip = v.as_i64().unwrap(), "readLen" => o.read_len = v.as_i64().unwrap(), "margin" => o.margin = v.as_i64().unwrap(),
                    "primerLen" => o.primer_len = v.as_i64().unwrap(), "window" => o.window = v.as_i64().unwrap(), "maxSteps" => o.max_steps = v.as_i64().unwrap(),
                    "tmMin" => o.tm_min = v.as_f64().unwrap(), "tmMax" => o.tm_max = v.as_f64().unwrap(), "gcMin" => o.gc_min = v.as_f64().unwrap(), "gcMax" => o.gc_max = v.as_f64().unwrap(),
                    other => panic!("unknown plan option {other}"),
                }
            }
        }
        check(c, Ok(serde_json::to_value(plan_gaps(reference, &rep, &o)).unwrap()), 1e-9, &format!("plan case {i}"));
    }
}

// ── compare ──

#[test]
fn compare_matches_js() {
    for (i, c) in fixture("parity-align-compare.json").as_array().unwrap().iter().enumerate() {
        let max_text = c.get("maxText").and_then(|x| x.as_f64());
        check(c, Ok(clonebio_core::compare::compare(&c["a"], &c["b"], max_text)), 0.0, &format!("compare case {i}"));
    }
}

#[test]
fn compare_blocks_match_js() {
    for (i, c) in fixture("parity-align-compare-blocks.json").as_array().unwrap().iter().enumerate() {
        let r = &c["rows"];
        let got = clonebio_core::compare::blocks(r["a"].as_str().unwrap(), r["marks"].as_str().unwrap(), r["b"].as_str().unwrap(), c.get("width").and_then(|x| x.as_f64()));
        check(c, Ok(serde_json::to_value(got).unwrap()), 0.0, &format!("blocks case {i}"));
    }
}

// ── variant ──

#[test]
fn variant_effect_matches_js() {
    use clonebio_core::variant::{effect, Change};
    let docs = fixture("parity-align-variant-docs.json");
    let mut seen = std::collections::BTreeSet::new();
    for (i, c) in fixture("parity-align-variant-effect.json").as_array().unwrap().iter().enumerate() {
        let doc = &docs[c["di"].as_u64().unwrap() as usize];
        let f = &doc["features"][c["fi"].as_u64().unwrap() as usize];
        let got = effect(doc, f, &Change::from_value(&c["variant"]), c.get("table").and_then(|t| t.as_f64()));
        if let Ok(e) = &got { seen.insert(e.consequence.clone()); }
        check(c, val(got), 0.0, &format!("variant case {i}: {}", c["variant"]));
    }
    // every consequence the JS can name was seen
    for want in ["synonymous_variant", "missense_variant", "stop_gained", "stop_lost", "start_lost", "frameshift_variant", "inframe_insertion", "inframe_deletion", "inframe_indel", "spans_junction", "intron", "outside"] {
        assert!(seen.contains(want), "no case reached {want}");
    }
}

#[test]
fn variant_misc_matches_js() {
    use clonebio_core::variant::{effects_on_doc, from_vcf, trim, Change, SO_STATUS};
    let docs = fixture("parity-align-variant-docs.json");
    for (i, c) in fixture("parity-align-variant-misc.json").as_array().unwrap().iter().enumerate() {
        let what = format!("variant misc case {i} ({})", c["fn"]);
        match c["fn"].as_str().unwrap() {
            "effectsOnDoc" => {
                let doc = &docs[c["di"].as_u64().unwrap() as usize];
                check(c, effects_on_doc(doc, &Change::from_value(&c["variant"]), c.get("table").and_then(|t| t.as_f64())), 0.0, &what);
            }
            "trim" => {
                let v = &c["variant"];
                let (pos, r, a) = trim(v["pos"].as_i64().unwrap(), v.get("ref").and_then(|x| x.as_str()).unwrap_or(""), v.get("alt").and_then(|x| x.as_str()).unwrap_or(""));
                check(c, Ok(json!({ "pos": pos, "ref": r, "alt": a })), 0.0, &what);
            }
            "fromVcf" => check(c, Ok(from_vcf(&c["records"], c.get("chrom").and_then(|x| x.as_str()))), 0.0, &what),
            _ => {
                assert_eq!(c["out"]["SO_STATUS"].as_str().unwrap(), SO_STATUS);
                for (k, v) in c["out"]["SO"].as_object().unwrap() { assert_eq!(clonebio_core::variant::so(k), v.as_str(), "SO id of {k}") }
            }
        }
    }
}
