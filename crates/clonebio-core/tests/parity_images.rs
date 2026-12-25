//! The images group (imagecal, cellstats, cellcount, gel_image) must give what the JavaScript gives.
//! Fixtures come from `node d415f88:scripts/rust-parity-gen.js` (d415f88:scripts/parity/images.js): seeded synthetic pictures
//! (blobs, lanes with bands, noise, chamber grids) written as base64 bytes, and what the JS made of them.
//!
//! Comparison rule (`close`): strings, booleans, nulls, array lengths, object keys and every number the JS gave as an
//! integer (counts, labels, positions rounded to whole pixels, indexes) must match exactly. A number the JS gave
//! with a fraction may differ by a relative tolerance stated per test, because the platform maths library (`exp`,
//! `ln`, `pow`, `sin`...) is not promised to agree with the JS engine's in the last binary digit.
mod common;

use clonebio_core::{cellcount, cellstats as cs, gel_image as gi, imagecal as ic};
use serde::Serialize;
use serde_json::{json, Map, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

/// Deep comparison, see the module docs. Returns the first difference.
fn close(path: &str, got: &Value, want: &Value, tol: f64) -> Result<(), String> {
    match (got, want) {
        (Value::Number(g), Value::Number(w)) => {
            let (g, w) = (g.as_f64().unwrap(), w.as_f64().unwrap());
            let exact = matches!(want, Value::Number(n) if n.is_i64() || n.is_u64());
            let ok = if exact { g == w } else { (g - w).abs() <= tol * f64::max(1.0, w.abs()) };
            if ok { Ok(()) } else { Err(format!("{path}: got {g} want {w}")) }
        }
        (Value::Object(g), Value::Object(w)) => {
            let (mut gk, mut wk): (Vec<_>, Vec<_>) = (g.keys().collect(), w.keys().collect());
            gk.sort(); wk.sort();
            if gk != wk { return Err(format!("{path}: keys got {gk:?} want {wk:?}")) }
            for k in w.keys() { close(&format!("{path}.{k}"), &g[k], &w[k], tol)? }
            Ok(())
        }
        (Value::Array(g), Value::Array(w)) => {
            if g.len() != w.len() { return Err(format!("{path}: length got {} want {}", g.len(), w.len())) }
            for (i, (a, b)) in g.iter().zip(w).enumerate() { close(&format!("{path}[{i}]"), a, b, tol)? }
            Ok(())
        }
        _ => if got == want { Ok(()) } else { Err(format!("{path}: got {got} want {want}")) },
    }
}
fn check(what: &str, got: &Value, want: &Value, tol: f64) {
    if let Err(e) = close("", got, want, tol) { panic!("{what}: {e}") }
}

fn val<T: Serialize>(t: T) -> Value { serde_json::to_value(t).unwrap() }
/// A float32 array as the JS's numbers.
fn v32(a: &[f32]) -> Value { Value::Array(a.iter().map(|x| json!(*x as f64)).collect()) }
/// `run()` of the generator: `{ ok }` or `{ threw, code? }`.
fn ok(v: Value) -> Value { json!({ "ok": v }) }
fn threw(m: &str) -> Value { json!({ "threw": m }) }
fn res<T: Serialize>(r: Result<T, String>) -> Value { match r { Ok(v) => ok(val(v)), Err(m) => threw(&m) } }
fn stat<T: Serialize>(r: Result<T, cs::StatError>) -> Value {
    match r { Ok(v) => ok(val(v)), Err(e) if e.thrown => threw(&e.error), Err(e) => ok(val(e)) }
}
fn arr(v: &Value) -> &Vec<Value> { v.as_array().unwrap_or_else(|| panic!("not an array: {v}")) }
fn f(v: &Value) -> f64 { v.as_f64().unwrap_or(f64::NAN) }
fn fs(v: &Value) -> Vec<f64> { arr(v).iter().map(f).collect() }
fn f32s(v: &Value) -> Vec<f32> { arr(v).iter().map(|x| f(x) as f32).collect() }
/// `Number(v)`: absent is NaN, null is 0, strings are parsed, numbers are themselves.
fn numval(v: Option<&Value>) -> f64 {
    match v { None => f64::NAN, Some(Value::Null) => 0.0, Some(Value::Number(n)) => n.as_f64().unwrap(), Some(Value::String(s)) => cs::js_number(s), Some(Value::Bool(b)) => *b as i32 as f64, _ => f64::NAN }
}
/// A typed-in field: absent, null and "" are not given.
fn field(v: Option<&Value>) -> cs::Field {
    match v { None | Some(Value::Null) => None, Some(Value::String(s)) if s.is_empty() => None, other => Some(numval(other)) }
}
fn opt_num(v: Option<&Value>) -> Option<f64> { match v { None | Some(Value::Null) => None, o => Some(numval(o)) } }
fn b64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue } as u32;
        acc = (acc << 6) | v; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1 }
    }
    out
}
fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() }

/* ============================ imagecal ============================ */

#[test]
fn imagecal_matches_js() {
    let fx = fixture("parity-images-imagecal.json");
    for (i, c) in arr(&fx["calibration"]).iter().enumerate() {
        check(&format!("calibration {i}"), &val(ic::read_calibration(&hex(c["hex"].as_str().unwrap()))), &c["expected"], 1e-12);
    }
    for c in arr(&fx["known"]) {
        let got = match ic::from_known_length(f(&c["pixels"]), f(&c["length"]), c["unit"].as_str().unwrap()) { Ok(u) => json!({ "umPerPixel": u }), Err(e) => json!({ "error": e }) };
        check(&format!("known {c}"), &got, &c["expected"], 1e-12);
    }
    for c in arr(&fx["bars"]) {
        let got = match ic::scale_bar(f(&c["um"]), f(&c["maxW"])) { Ok(b) => val(b), Err(e) => json!({ "error": e }) };
        check(&format!("bar {c}"), &got, &c["expected"], 1e-12);
    }
    for (i, c) in arr(&fx["zproject"]).iter().enumerate() {
        let planes: Vec<Vec<f64>> = arr(&c["planes"]).iter().map(fs).collect();
        let got = match ic::z_project(&planes, c["mode"].as_str().unwrap()) { Ok(v) => ok(val(v)), Err(e) => json!({ "threw": e.message, "code": e.code }) };
        check(&format!("zproject {i}"), &got, &c["expected"], 1e-12);
    }
    for (i, c) in arr(&fx["roi"]).iter().enumerate() {
        let raw = fs(&c["raw"]);
        let rois: Vec<ic::Roi> = arr(&c["rois"]).iter().map(|r| {
            let g = |k: &str| r.get(k).map_or(f64::NAN, f);
            ic::Roi { kind: r["type"].as_str().unwrap_or("").to_string(), x0: g("x0"), y0: g("y0"), x1: g("x1"), y1: g("y1"), cx: g("cx"), cy: g("cy"), rx: g("rx"), ry: g("ry"), name: r.get("name").and_then(|n| n.as_str()).map(String::from) }
        }).collect();
        let got = match ic::roi_stats(&raw, c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize, &rois) { Ok(v) => ok(val(v)), Err(e) => json!({ "threw": e.message, "code": e.code }) };
        check(&format!("roi {i}"), &got, &c["expected"], 1e-12);
    }
}

/* ============================ cellstats ============================ */

fn conc_input(i: &Value) -> cs::ConcInput {
    cs::ConcInput { count: field(i.get("count")), squares: field(i.get("squares")), dilution: field(i.get("dilution")), chamber: i.get("chamber").and_then(|c| c.as_str()).map(String::from),
        depth_mm: field(i.get("depthMm")), side_mm: field(i.get("sideMm")), level: i.get("level").map(f) }
}
const T: f64 = 1e-9;

#[test]
fn cellstats_tables_and_special_functions_match_js() {
    let fx = fixture("parity-images-cellstats.json");
    check("chambers", &val(cs::chambers()), &fx["chambers"], T);
    check("conventions", &val(cs::conventions()), &fx["conventions"], T);
    check("methods", &json!({ "wilson": cs::METHOD_WILSON, "garwood": cs::METHOD_GARWOOD, "trypan": cs::METHOD_TRYPAN, "cfu": cs::METHOD_CFU, "confluence": cs::METHOD_CONFLUENCE }), &fx["methods"], T);
    check("countable", &val(cs::countable_range()), &fx["countable"], T);
    for c in arr(&fx["chamberById"]) { check("chamber", &val(cs::chamber(c["id"].as_str().unwrap())), &c["expected"], T) }
    for c in arr(&fx["volumes"]) { assert_eq!(cs::square_volume_ul(f(&c["s"]), f(&c["d"])), f(&c["expected"])) }
    assert_eq!(cs::LOW_COUNT_HALF_WIDTH, f(&fx["lowCountHalfWidth"]));
    for c in arr(&fx["special"]) {
        let (a, x) = (f(&c["a"]), f(&c["x"]));
        let got = json!({ "a": a, "x": x, "p": cs::gamma_p(a, x), "q": cs::gamma_q(a, x), "lg": cs::ln_gamma(a), "cdf": cs::poisson_cdf(a.round(), x), "up": cs::poisson_upper(a.round(), x), "chi": cs::chi2_upper(x, f64::max(1.0, a.round())) });
        let mut got = got;
        // the generator's last row (a = 0.3) uses the edge arguments poissonCdf(-1, 1), poissonUpper(0, 1), chi2Upper(0, 4)
        if a == 0.3 { got["cdf"] = json!(cs::poisson_cdf(-1.0, x)); got["up"] = json!(cs::poisson_upper(0.0, x)); got["chi"] = json!(cs::chi2_upper(0.0, 4.0)); }
        check(&format!("special {c}"), &got, c, T);
    }
    for c in arr(&fx["normalQuantile"]) { check("nq", &json!(cs::normal_quantile(f(&c["p"]))), &c["expected"], T) }
    for c in arr(&fx["poisson"]) { check(&format!("poisson {c}"), &stat(cs::poisson_interval(f(&c["k"]), c.get("level").map(f))), &c["expected"], T) }
}

#[test]
fn cellstats_concentration_and_scatter_match_js() {
    let fx = fixture("parity-images-cellstats.json");
    for (i, c) in arr(&fx["concentration"]).iter().enumerate() {
        let inp = if c["nul"].as_bool().unwrap() { cs::ConcInput::default() } else { conc_input(&c["inp"]) };
        check(&format!("concentration {i} {}", c["inp"]), &stat(cs::concentration(&inp)), &c["expected"], T);
    }
    for (i, c) in arr(&fx["dispersion"]).iter().enumerate() {
        let counts = fs(&c["counts"]);
        let alpha = c["o"].get("alpha").map(f);
        check(&format!("dispersion {i}"), &stat(cs::dispersion(&counts, alpha)), &c["expected"], T);
    }
    for (i, c) in arr(&fx["aggregate"]).iter().enumerate() {
        let items: Vec<Option<cs::AggItem>> = c["items"].as_array().map(|a| a.iter().map(|it| match it {
            Value::Object(o) => Some(cs::AggItem { name: o.get("name").and_then(|n| n.as_str()).map(String::from), count: o.get("count").and_then(|n| if n.is_number() { n.as_f64() } else { None }), stale: o.get("stale").is_some_and(|s| s.as_bool() == Some(true)) }),
            _ => None }).collect()).unwrap_or_default();
        let agg = cs::aggregate(&items);
        check(&format!("aggregate {i}"), &val(&agg), &c["expected"], T);
        let inp = if c["inp"].is_object() { conc_input(&c["inp"]) } else { cs::ConcInput::default() };
        check(&format!("mean {i}"), &stat(cs::concentration_of_mean(&agg, &inp)), &c["mean"], T);
    }
}

#[test]
fn cellstats_viability_cfu_sizes_and_formatting_match_js() {
    let fx = fixture("parity-images-cellstats.json");
    for c in arr(&fx["wilson"]) { check(&format!("wilson {c}"), &stat(cs::wilson(f(&c["k"]), f(&c["n"]), c.get("level").map(f))), &c["expected"], T) }
    for (i, c) in arr(&fx["viability"]).iter().enumerate() {
        let n = &c["inp"];
        let v = cs::ViabilityInput { live: numval(n.get("live")), dead: numval(n.get("dead")), chamber: n.get("chamber").and_then(|c| c.as_str()).map(String::from),
            squares: field(n.get("squares")), dilution: field(n.get("dilution")), depth_mm: field(n.get("depthMm")), side_mm: field(n.get("sideMm")), level: n.get("level").map(f) };
        check(&format!("viability {i} {n}"), &stat(cs::viability(&v)), &c["expected"], T);
    }
    for (i, c) in arr(&fx["cfu"]).iter().enumerate() {
        let n = &c["inp"];
        let colonies: Vec<f64> = n.get("colonies").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| numval(Some(x))).collect()).unwrap_or_default();
        let range = n.get("range").map(|r| (f(&r["lo"]), f(&r["hi"])));
        let v = cs::CfuInput { colonies, volume_plated_ml: numval(n.get("volumePlatedMl")), dilution_factor: numval(n.get("dilutionFactor")), range, level: n.get("level").map(f) };
        check(&format!("cfu {i} {n}"), &stat(cs::cfu(&v)), &c["expected"], T);
    }
    for c in arr(&fx["confluence"]) { check(&format!("confluence {c}"), &stat(cs::confluence(numval(c.get("c")), numval(c.get("t")))), &c["expected"], T) }
    for (i, c) in arr(&fx["sizes"]).iter().enumerate() {
        let d = c["d"].as_array().map(|a| a.iter().map(f).collect::<Vec<_>>()).unwrap_or_default();
        let (um, bw) = (c["o"].get("umPerPixel").map(f), c["o"].get("binWidth").map(f));
        check(&format!("sizes {i}"), &stat(cs::size_distribution(&d, um, bw)), &c["expected"], T);
    }
    for c in arr(&fx["format"]) {
        let x = f(&c["x"]);
        assert_eq!(cs::js_to_exponential(x, 2), c["exp2"].as_str().unwrap(), "toExponential(2) of {x}");
        assert_eq!(cs::js_to_exponential(x, 0), c["exp0"].as_str().unwrap(), "toExponential(0) of {x}");
        assert_eq!(cs::js_to_precision(x, 2), c["prec2"].as_str().unwrap(), "toPrecision(2) of {x}");
        assert_eq!(cs::js_to_precision(x, 1), c["prec1"].as_str().unwrap(), "toPrecision(1) of {x}");
        assert_eq!(cs::js_to_fixed(x, 2), c["fix2"].as_str().unwrap(), "toFixed(2) of {x}");
        assert_eq!(cs::js_to_fixed(x, 1), c["fix1"].as_str().unwrap(), "toFixed(1) of {x}");
        assert_eq!(cs::js_to_fixed(x, 0), c["fix0"].as_str().unwrap(), "toFixed(0) of {x}");
        assert_eq!(cs::js_num_to_string(x), c["str"].as_str().unwrap(), "String({x})");
        assert_eq!(cs::js_round(x), f(&c["round"]), "Math.round({x})");
    }
    for c in arr(&fx["numbers"]) {
        let (g, w) = (cs::js_number(c["s"].as_str().unwrap()), &c["expected"]);
        // JSON turns +-Infinity into null as well as NaN, so the infinite inputs are told apart by their text
        let inf = c["s"].as_str().unwrap().contains("Infinity");
        if w.is_null() && inf { assert!(g.is_infinite(), "Number({}) should be infinite, got {g}", c["s"]) }
        else if w.is_null() { assert!(g.is_nan(), "Number({}) should be NaN, got {g}", c["s"]) } else { assert_eq!(g, f(w), "Number({})", c["s"]) }
    }
}

/* ============================ cellcount ============================ */

fn image(p: &Value) -> cellcount::Image {
    let (w, h, ch) = (p["w"].as_u64().unwrap() as usize, p["h"].as_u64().unwrap() as usize, p["ch"].as_u64().unwrap() as usize);
    let src = b64(p["b64"].as_str().unwrap());
    let mut data = vec![255u8; w * h * 4];
    for i in 0..w * h {
        for k in 0..3 { data[4 * i + k] = if ch == 1 { src[i] } else { src[3 * i + k] } }
    }
    cellcount::Image { width: w, height: h, data }
}
fn levels(l: &Value) -> cellcount::Levels {
    cellcount::Levels { black: opt_num(l.get("black")), white: opt_num(l.get("white")), gamma: opt_num(l.get("gamma")) }
}
fn options(o: &Value) -> cellcount::Options {
    let s = |k: &str| o.get(k).and_then(|v| v.as_str()).map(String::from);
    let b = |k: &str| o.get(k).and_then(|v| v.as_bool());
    cellcount::Options {
        mode: s("mode"), bg: opt_num(o.get("bg")), smooth: opt_num(o.get("smooth")), sens: opt_num(o.get("sens")), threshold: opt_num(o.get("threshold")),
        min_area: opt_num(o.get("minArea")), max_area: opt_num(o.get("maxArea")), split: opt_num(o.get("split")), fill: b("fill"), max_side: opt_num(o.get("maxSide")),
        size: opt_num(o.get("size")), shape: s("shape"), levels: o.get("levels").map(levels), field: b("field"), pale: b("pale"), open: opt_num(o.get("open")),
        lines: b("lines"), edge_step: opt_num(o.get("edgeStep")), search: b("search"), debug: b("debug") == Some(true),
    }
}

#[test]
fn cellcount_analyse_matches_js() {
    // Counts, kinds, reasons and every whole number match exactly; the other numbers to 1e-6 (see cellcount.rs on the maths library).
    let fx = fixture("parity-images-cellcount.json");
    let mut counter = cellcount::CellCounter::new();
    for (i, c) in arr(&fx["cases"]).iter().enumerate() {
        let img = image(&fx["images"][c["img"].as_str().unwrap()]);
        let o = if c["options"].is_object() { options(&c["options"]) } else { cellcount::Options::default() };
        let got = val(cellcount::analyse(&img, &o));
        check(&format!("cellcount case {i} ({} {})", c["img"], c["options"]), &got, &c["expected"]["ok"], 1e-6);
        if i % 9 == 0 {
            // the worker's way: load once, run against it
            counter.load(img.width, img.height, &img.data);
            check(&format!("worker {i}"), &val(counter.run(&o).unwrap()), &got, 0.0);
        }
    }
    assert!(cellcount::CellCounter::new().run(&cellcount::Options::default()).is_err());
}

#[test]
fn cellcount_building_blocks_match_js() {
    let fx = fixture("parity-images-cellcount.json");
    let bb = &fx["blocks"];
    for c in arr(&bb["boxBlur"]) {
        let got = cellcount::box_blur(&f32s(&c["src"]), c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize, c["r"].as_i64().unwrap());
        check("boxBlur", &v32(&got), &c["expected"], 1e-12);
    }
    for (i, c) in arr(&bb["masks"]).iter().enumerate() {
        let (w, h) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize);
        let mask: Vec<u8> = arr(&c["mask"]).iter().map(|v| v.as_u64().unwrap() as u8).collect();
        check(&format!("fill {i}"), &val(cellcount::fill_holes(&mask, w, h)), &c["fill"], 0.0);
        check(&format!("dist {i}"), &v32(&cellcount::distance(&mask, w, h)), &c["dist"], 1e-12);
        let cc = cellcount::components(&mask, w, h);
        let list: Vec<Value> = cc.list.iter().map(|b| json!({ "id": b.id, "area": b.area, "cx": b.cx, "cy": b.cy, "vxx": b.vxx, "vxy": b.vxy, "vyy": b.vyy })).collect();
        check(&format!("components {i}"), &json!({ "labels": cc.labels, "list": list }), &c["comps"], 1e-12);
    }
    for c in arr(&bb["otsu"]) {
        let a: Vec<u8> = arr(&c["a"]).iter().map(|v| v.as_u64().unwrap() as u8).collect();
        assert_eq!(cellcount::otsu(&a) as f64, f(&c["expected"]));
    }
    for c in arr(&bb["lut"]) {
        let l = if c["l"].is_object() { Some(levels(&c["l"])) } else { None };
        let lut = cellcount::levels_lut(l.as_ref());
        check(&format!("lut {}", c["l"]), &lut.map_or(Value::Null, |t| val(t.to_vec())), &c["lut"], 0.0);
        if let Some(t) = lut {
            let data: Vec<u8> = arr(&c["data"]).iter().map(|v| v.as_u64().unwrap() as u8).collect();
            check("applyLut", &val(cellcount::apply_lut(&data, &t)), &c["applied"], 0.0);
        }
    }
    for (i, c) in arr(&bb["round"]).iter().enumerate() {
        let img = image(&fx["images"][c["img"].as_str().unwrap()]);
        let n = img.width * img.height;
        let lum: Vec<f32> = (0..n).map(|k| (0.299 * img.data[4 * k] as f64 + 0.587 * img.data[4 * k + 1] as f64 + 0.114 * img.data[4 * k + 2] as f64) as f32).collect();
        let o = &c["o"];
        let ro = cellcount::RoundOpts { rmin: f(&o["rmin"]), rmax: f(&o["rmax"]), r: o.get("r").map_or(0.0, f), shape: o.get("shape").and_then(|s| s.as_str()).map(String::from), sens: o.get("sens").map_or(0.0, f), lines: o.get("lines").and_then(|b| b.as_bool()), edge_step: o.get("edgeStep").map(f) };
        check(&format!("findRound {i}"), &val(cellcount::find_round(&lum, img.width, img.height, &ro)), &c["expected"], 1e-6);
    }
}

/* ============================ gel_image ============================ */

struct Gel { g: Vec<u16>, w: usize, h: usize }
fn gel(fx: &Value, id: &str) -> Gel {
    let p = &fx["gels"][id];
    let bytes = b64(p["b64"].as_str().unwrap());
    Gel { g: bytes.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(), w: p["w"].as_u64().unwrap() as usize, h: p["h"].as_u64().unwrap() as usize }
}
fn lanes_res(r: Result<gi::LaneResult, String>) -> Value { res(r) }
const GT: f64 = 1e-6;
fn nz_idx(v: &Value) -> Vec<(usize, u32)> { arr(v).iter().map(|p| (p[0].as_u64().unwrap() as usize, p[1].as_u64().unwrap() as u32)).collect() }

#[test]
fn gel_one_dimensional_helpers_match_js() {
    let fx = fixture("parity-images-gel.json");
    for (i, c) in arr(&fx["oned"]).iter().enumerate() {
        let a = fs(&c["a"]);
        let a32: Vec<f32> = a.iter().map(|x| *x as f32).collect();
        let (sigma, r) = (f(&c["sigma"]), f(&c["R"]));
        let n = a.len() as i64;
        check(&format!("gauss {i}"), &v32(&gi::gauss(&a32, sigma)), &c["gauss"], GT);
        check(&format!("minF {i}"), &v32(&gi::min_f(&a32, cs::js_round(r) as usize)), &c["minF"], 0.0);
        check(&format!("maxF {i}"), &v32(&gi::max_f(&a32, cs::js_round(r) as usize)), &c["maxF"], 0.0);
        check(&format!("baseline {i}"), &v32(&gi::baseline(&a32, r)), &c["baseline"], GT);
        check(&format!("median {i}"), &json!(gi::median(&a)), &c["median"], 0.0);
        let pct: Vec<f64> = [0.0, 0.3, 0.995, 1.0].iter().map(|q| gi::percentile(&a, *q)).collect();
        check(&format!("percentile {i}"), &val(pct), &c["pct"], 0.0);
        let lm: Vec<Value> = [(0, n), (-3, 4), (n - 2, n + 5), (5, 2)].iter().map(|(fr, to)| val(gi::local_max(&a32, *fr, *to))).collect();
        check(&format!("localMax {i}"), &Value::Array(lm), &c["localMax"], 0.0);
        check(&format!("autocorr {i}"), &ok(val(gi::autocorr_pitch(&a32))), &c["autocorr"], GT);
        let per: Vec<Value> = [3.0, 8.0, 17.5].iter().map(|p0| ok(val(gi::period_score(&a32, *p0)))).collect();
        check(&format!("period {i}"), &Value::Array(per), &c["period"], GT);
        let rb = gi::run_box(&a32, 0.35);
        check(&format!("runBox {i}"), &ok(json!([rb.0, rb.1])), &c["runBox"], 0.0);
        check(&format!("peaks {i}"), &val(gi::peaks(&a32)), &c["peaks"], GT);
    }
    for (i, c) in arr(&fx["comb"]).iter().enumerate() {
        let mb = c["maxBins"].as_f64();
        check(&format!("comb {i}"), &val(gi::comb_fit(&f32s(&c["sm"]), f(&c["N"]), f(&c["pMin"]), f(&c["pMax"]), mb)), &c["expected"], GT);
    }
    for c in arr(&fx["sizes"]) {
        let markers: Vec<gi::Marker> = arr(&c["markers"]).iter().map(|m| gi::Marker { rf: m.get("rf").map_or(f64::NAN, |r| if r.is_null() { 0.0 } else { f(r) }), size: m.get("size").map_or(f64::NAN, f) }).collect();
        // the JS uses the global isFinite, which turns a null rf into 0 (a missing rf is NaN); the JSON null stands for that 0
        check(&format!("sizeFromMarkers {c}"), &ok(val(gi::size_from_markers(&markers, &fs(&c["rfs"])))), &c["expected"], GT);
    }
    for c in arr(&fx["parse"]) { check(&format!("parseSizes {}", c["t"]), &ok(val(gi::parse_sizes(c["t"].as_str().unwrap()))), &c["expected"], 0.0) }
    check("ladders", &val(gi::protein_ladders()), &fx["ladders"], 0.0);
}

#[test]
fn gel_statistics_and_polarity_match_js() {
    let fx = fixture("parity-images-gel.json");
    for c in arr(&fx["stats"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let h = gi::hist_stats(&s.g, s.w, s.h);
        let mut hv = val(&h);
        let pairs: Vec<Value> = h.hist.iter().enumerate().filter(|(_, c)| **c != 0).map(|(i, c)| json!([i, c])).collect();
        hv["hist"] = Value::Array(pairs);
        check(&format!("histStats {}", c["id"]), &hv, &c["hist"], 0.0);
        let _ = nz_idx(&c["hist"]["hist"]);
        assert_eq!(gi::histogram_polarity(&s.g, s.w, s.h), c["pol"].as_str().unwrap(), "{}", c["id"]);
        check(&format!("polarityEvidence {}", c["id"]), &ok(val(gi::polarity_evidence(&s.g, s.w, s.h))), &c["evidence"], GT);
        check(&format!("autoPolarity {}", c["id"]), &ok(json!(gi::auto_polarity(&s.g, s.w, s.h))), &c["auto"], 0.0);
    }
}

#[test]
fn gel_lane_detection_matches_js() {
    let fx = fixture("parity-images-gel.json");
    for c in arr(&fx["detect"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let (n, pol) = (f(&c["N"]), c["pol"].as_str().unwrap());
        let tag = format!("{} N={n} pol={pol}", c["id"]);
        check(&format!("robust {tag}"), &lanes_res(gi::detect_lanes_robust(&s.g, s.w, s.h, pol, n)), &c["robust"], GT);
        check(&format!("v2 {tag}"), &ok(val(gi::detect_lanes_v2(&s.g, s.w, s.h, pol, n))), &c["v2"], GT);
        check(&format!("legacy {tag}"), &lanes_res(gi::detect_lanes_legacy(&s.g, s.w, s.h, pol, n)), &c["legacy"], GT);
        check(&format!("plain {tag}"), &lanes_res(gi::detect_lanes(&s.g, s.w, s.h, pol, n, &gi::DetectOpts::default())), &c["plain"], GT);
    }
    for c in arr(&fx["detectOpts"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let rows = Some((f(&c["rows"][0]), f(&c["rows"][1])));
        let w = f32s(&c["weights"]);
        let t = |o: gi::DetectOpts, n: f64| lanes_res(gi::detect_lanes(&s.g, s.w, s.h, "bright", n, &o));
        check(&format!("rows {}", c["id"]), &t(gi::DetectOpts { rows, weights: None }, 0.0), &c["rowsOnly"], GT);
        check(&format!("weights {}", c["id"]), &t(gi::DetectOpts { rows: None, weights: Some(&w) }, 5.0), &c["weightsOnly"], GT);
        check(&format!("both {}", c["id"]), &t(gi::DetectOpts { rows, weights: Some(&w) }, 0.0), &c["both"], GT);
        check(&format!("none {}", c["id"]), &t(gi::DetectOpts::default(), 0.0), &c["none"], GT);
    }
}

#[test]
fn gel_features_filters_and_prepare_match_js() {
    let fx = fixture("parity-images-gel.json");
    for c in arr(&fx["features"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let ft = gi::features(&s.g, s.w, s.h, "bright");
        let id = c["id"].to_string();
        assert_eq!((ft.w, ft.h, ft.f), (c["W"].as_u64().unwrap() as usize, c["H"].as_u64().unwrap() as usize, c["f"].as_u64().unwrap() as usize), "{id}");
        if !c["T"].is_null() { check(&format!("T {id}"), &v32(&ft.t), &c["T"], GT); check(&format!("a {id}"), &v32(&ft.a), &c["a"], GT) }
        let sum = |a: &[f32]| a.iter().fold(0.0f64, |x, y| x + *y as f64);
        check(&format!("sumT {id}"), &json!(sum(&ft.t)), &c["sumT"], GT);
        check(&format!("sumA {id}"), &json!(sum(&ft.a)), &c["sumA"], GT);
        for sm in arr(&c["samples"]) { let i = sm[0].as_u64().unwrap() as usize; check(&format!("sample {id} {i}"), &json!([i, ft.t[i] as f64, ft.a[i] as f64]), sm, GT) }
        let cols = gi::col_sum(&ft.t, ft.w, ft.h, 0, ft.h as i64);
        check(&format!("colSum {id}"), &v32(&cols), &c["colSum"], GT);
        for cc in arr(&c["colSums"]) { check(&format!("colSums {id}"), &v32(&gi::col_sum(&ft.t, ft.w, ft.h, f(&cc["a"]) as i64, f(&cc["b"]) as i64)), &cc["v"], GT) }
        for cc in arr(&c["skew"]) { check(&format!("skew {id} {cc}"), &json!(gi::estimate_skew(&ft, f(&cc["a"]) as i64, f(&cc["b"]).min(1e12) as i64)), &cc["v"], GT) }
        check(&format!("period {id}"), &ok(val(gi::period_score(&cols, f64::max(3.0, ft.w as f64 / 8.0)))), &c["period"], GT);
    }
    for (i, c) in arr(&fx["filters"]).iter().enumerate() {
        let (w, h, k, ff) = (c["w"].as_u64().unwrap() as usize, c["h"].as_u64().unwrap() as usize, c["k"].as_u64().unwrap() as usize, c["f"].as_u64().unwrap() as usize);
        let a = f32s(&c["a"]);
        let g: Vec<u16> = arr(&c["g"]).iter().map(|v| v.as_u64().unwrap() as u16).collect();
        for (j, m) in [true, false].iter().enumerate() { check(&format!("filt {i}"), &v32(&gi::filt(&a, w, h, k, *m)), &c["filt"][j], 0.0) }
        for (j, (m, v)) in [(true, true), (true, false), (false, true), (false, false)].iter().enumerate() { check(&format!("filt1 {i}"), &v32(&gi::filt1(&a, w, h, k, *m, *v)), &c["filt1"][j], 0.0) }
        check(&format!("opening {i}"), &v32(&gi::opening(&a, w, h, k)), &c["opening"], 0.0);
        for (j, p) in ["bright", "dark"].iter().enumerate() { let d = gi::box_down(&g, w, h, ff, p); check(&format!("boxDown {i}"), &json!({ "a": v32(&d.a), "w": d.w, "h": d.h }), &c["boxDown"][j], GT) }
        check(&format!("lowpass {i}"), &v32(&gi::lowpass(&a, w, h, f(&c["sigma"]))), &c["lowpass"], GT);
    }
    for c in arr(&fx["prepare"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let pol = c["pol"].as_str().unwrap();
        let e = &c["expected"];
        match gi::prepare(&s.g, s.w, s.h, pol) {
            Err(m) => assert_eq!(e["threw"].as_str().unwrap(), m, "{}", c["id"]),
            Ok(p) => {
                let o = &e["ok"];
                let sum: u64 = p.t.iter().map(|v| *v as u64).sum();
                // a stored sum within 1 per 1000 pixels (the light correction is f32 maths)
                assert_eq!((p.bw, p.bh, p.f, p.x0, p.y0), (o["bw"].as_u64().unwrap() as usize, o["bh"].as_u64().unwrap() as usize, o["f"].as_u64().unwrap() as usize, o["x0"].as_i64().unwrap(), o["y0"].as_i64().unwrap()), "{}", c["id"]);
                assert_eq!(sum, o["sum"].as_u64().unwrap(), "prepare sum {}", c["id"]);
                if !o["t"].is_null() { check("prepare t", &val(&p.t), &o["t"], 0.0) }
                for sm in arr(&o["samples"]) { let i = sm[0].as_u64().unwrap() as usize; assert_eq!(p.t[i] as u64, sm[1].as_u64().unwrap(), "prepare sample {} {i}", c["id"]) }
            }
        }
    }
}

fn prof_core(p: &gi::LaneProfile) -> Value { json!({ "y0": p.y0, "n": p.n, "raw": v32(&p.raw), "cw": p.cw, "x0": p.x0, "x1": p.x1 }) }

#[test]
fn gel_bands_match_js() {
    let fx = fixture("parity-images-gel.json");
    for c in arr(&fx["bands"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let pol = c["pol"].as_str().unwrap();
        let (pct, do_base, sens) = (f(&c["pct"]), c["doBase"].as_bool().unwrap(), f(&c["sens"]));
        let ft = gi::features(&s.g, s.w, s.h, pol);
        let lanes: Vec<gi::LaneBox> = arr(&c["lanes"]).iter().map(|l| gi::LaneBox { x: f(&l["x"]), w: f(&l["w"]), y0: f(&l["y0"]), y1: f(&l["y1"]) }).collect();
        let tag = format!("{} {pct}", c["id"]);
        if !c["raw0"].is_null() { check(&format!("laneProfile {tag}"), &prof_core(&gi::lane_profile(&s.g, s.w, s.h, pol, lanes[0])), &c["raw0"], GT) }
        let profs: Vec<gi::LaneProfile> = lanes.iter().map(|l| gi::prep_profile(gi::lane_profile(&s.g, s.w, s.h, pol, *l), pct, do_base)).collect();
        let pj: Vec<Value> = profs.iter().enumerate().map(|(k, p)| if c["profs"][k].get("raw").is_some() { val(p) } else { json!({ "y0": p.y0, "n": p.n }) }).collect();
        check(&format!("prepProfile {tag}"), &Value::Array(pj), &c["profs"], GT);
        check(&format!("findBandsT {tag}"), &ok(val(gi::find_bands_t(&profs, sens, &ft))), &c["bandsT"], GT);
        check(&format!("findBands {tag}"), &ok(val(gi::find_bands(&profs, sens, None))), &c["bands"], GT);
        check(&format!("findBands+F {tag}"), &ok(val(gi::find_bands(&profs, sens, Some(&ft)))), &c["bandsCtx"], GT);
        for (k, st) in arr(&c["stats"]).iter().enumerate() { for (j, e) in arr(st).iter().enumerate() { let _ = j; check(&format!("bandStats {tag}"), &val(gi::band_stats(&profs[k], f(&e["a"]), f(&e["b"]))), &e["v"], GT) } }
        for (k, th) in arr(&c["thin"]).iter().enumerate() {
            let p = &profs[k];
            let got = [gi::thin_feature_at(&ft, p, p.y0, p.y0 + 8.0), gi::thin_feature_at(&ft, p, p.y0 + p.n as f64 / 2.0, p.y0 + p.n as f64 / 2.0 + 4.0)];
            check(&format!("thinFeatureAt {tag}"), &val(got), th, 0.0);
        }
    }
    for c in arr(&fx["laneProfileEdge"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let l = &c["lane"];
        let p = gi::prep_profile(gi::lane_profile(&s.g, s.w, s.h, "bright", gi::LaneBox { x: f(&l["x"]), w: f(&l["w"]), y0: f(&l["y0"]), y1: f(&l["y1"]) }), 0.08, true);
        check(&format!("laneProfile edge {l}"), &ok(val(&p)), &c["expected"], GT);
    }
    for c in arr(&fx["bottom"]) {
        let s = gel(&fx, c["id"].as_str().unwrap());
        let cols: Vec<gi::ColSpan> = arr(&c["cols"]).iter().map(|k| gi::ColSpan { x0: f(&k["x0"]), x1: f(&k["x1"]) }).collect();
        check(&format!("gelBottom {c}"), &ok(json!(gi::gel_bottom(&s.g, s.w, s.h, &cols, f(&c["top"]), f(&c["from"])))), &c["expected"], GT);
    }
}

#[allow(dead_code)]
fn _unused(_: Map<String, Value>) {}
