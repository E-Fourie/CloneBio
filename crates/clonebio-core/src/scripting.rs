//! The scripting object: one stable, read-mostly set of functions over the same core modules the window and the command line use.
//! Port of `main:app/js/core/scripting.js`.
//!
//! `Scripting::create(version)` gives the object; `call(namespace, name, args)` runs one function of the surface; `describe()` gives the surface as a snapshot
//! test reads it: `{ apiVersion, namespaces: { name: { fn: declaredLength } } }`. The surface (every namespace, function name and declared length) is
//! [`SURFACE`], the same table the JS builds, and a name or a declared length changes only with a new `API_VERSION`.
//!
//! Read-mostly means: every function returns new values and changes nothing it was given, and none of them touches a file, the clock or the network.
//! Functions take text, bytes and documents, not paths. Every error is a [`ScriptError`] with a `code` (never a bare failure from inside): an error that already
//! has a code keeps it; an argument of the wrong kind is `BAD_ARGUMENT`; anything else is `ERROR` and names the function.
//!
//! Every function of the surface is wired to its Rust module by `create` (formats, readers, dna, digest, thermo, repstats, cellstats, imagecal, fastqreport). [`Scripting::register`] stays so a host can replace one function (by namespace and name); a name of the surface with nothing wired gives code
//! `NOT_AVAILABLE` (the JS has no such case, and `create` leaves none unwired).
//! Arguments and results are JSON values; an argument that is not given is simply absent from the list (`undefined` in the JS).

use crate::digest::{self, DigestOpts};
use crate::scene::js_str;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// The version of the surface. A name or a declared length changes only with a new version.
pub const API_VERSION: u32 = 1;

/// Every namespace of the surface, with each function and its declared length, in the order the JS lists them.
pub const SURFACE: [(&str, &[(&str, usize)]); 7] = [
    ("parse", &[("sequence", 2), ("gtf", 2), ("bed", 2), ("vcf", 2), ("fastq", 2)]),
    ("dna", &[("reverseComplement", 1), ("translate", 2), ("gcFraction", 1)]),
    ("digest", &[("run", 3)]),
    ("thermo", &[("tm", 2)]),
    ("stats", &[("summarise", 2), ("replicates", 2), ("compare", 2), ("tQuantile", 2), ("poissonInterval", 2), ("wilson", 3), ("concentration", 1), ("viability", 1), ("cfu", 1), ("sizeDistribution", 2)]),
    ("image", &[("readCalibration", 1), ("fromKnownLength", 3), ("scaleBar", 2)]),
    ("reads", &[("summarise", 2), ("barcodeReport", 3), ("parseBarcodes", 1)]),
];

/// An error with a code: `BAD_ARGUMENT`, `NOT_A_DOCUMENT`, `ERROR` and the codes of the modules below (such as `NO_SEQUENCE`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptError { pub code: String, pub message: String }

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.message) }
}

/// What a function can fail with, before it is wrapped.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// An error that has a code already: passes through unchanged.
    Coded(ScriptError),
    /// An argument that is not the kind of value the function takes (a `TypeError` in the JS), with the message of the cause.
    Type(String),
    /// Any other failure.
    Other(String),
}

/// What an implementation takes: the arguments given, in order.
pub type Func = Box<dyn Fn(&[Value]) -> Result<Value, Failure>>;

/// The error a call gives for a failure of the function `name` (`namespace.fn`).
pub fn wrap_failure(name: &str, f: Failure) -> ScriptError {
    match f {
        Failure::Coded(e) => e,
        Failure::Type(m) => ScriptError { code: "BAD_ARGUMENT".into(), message: format!("{name}: an argument is not the kind of value this function takes ({m}).") },
        Failure::Other(m) => ScriptError { code: "ERROR".into(), message: format!("{name}: {m}") },
    }
}

fn coded(code: &str, message: &str) -> Failure { Failure::Coded(ScriptError { code: code.into(), message: message.into() }) }

/// The surface as a snapshot test reads it.
pub fn describe() -> Value {
    let mut namespaces = Map::new();
    for (ns, fns) in SURFACE.iter() {
        let mut m = Map::new();
        for (name, arity) in fns.iter() { m.insert((*name).to_string(), json!(arity)); }
        namespaces.insert((*ns).to_string(), Value::Object(m));
    }
    json!({ "apiVersion": API_VERSION, "namespaces": namespaces })
}

/// The declared length of a function of the surface.
pub fn arity(ns: &str, name: &str) -> Option<usize> {
    SURFACE.iter().find(|(n, _)| *n == ns).and_then(|(_, fns)| fns.iter().find(|(f, _)| *f == name)).map(|f| f.1)
}

/// `String(x)` of an argument that may be absent.
fn arg_str(args: &[Value], i: usize) -> String { args.get(i).map_or_else(|| "undefined".to_string(), js_str) }

fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(x) => x.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Value::String(t) => !t.is_empty(), _ => true }
}

fn not_doc(d: Option<&Value>) -> Result<(), Failure> {
    match d.and_then(|d| d.get("seq")) { Some(Value::String(_)) => Ok(()), _ => Err(coded("NOT_A_DOCUMENT", "A document is expected (what parse.sequence returns in docs).")) }
}

/// The scripting object.
pub struct Scripting { version: String, funcs: HashMap<(String, String), Func> }

impl Scripting {
    /// `create({ version })`: the version is `"unknown"` when none is given. The functions of the modules that are ported are wired.
    pub fn create(version: Option<&str>) -> Scripting {
        let mut s = Scripting { version: match version { Some(v) if !v.is_empty() => v.to_string(), _ => "unknown".to_string() }, funcs: HashMap::new() };
        s.register("dna", "reverseComplement", Box::new(|a| Ok(Value::String(crate::dna::reverse_complement(&arg_str(a, 0))))));
        s.register("dna", "translate", Box::new(|a| {
            let frame = match a.get(1) { None => 0, Some(Value::Number(n)) if n.as_f64().is_some_and(|f| f >= 0.0 && f.fract() == 0.0) => n.as_f64().unwrap() as usize, Some(v) if !truthy(v) => 0, Some(_) => return Err(Failure::Type("the frame is a whole number from 0".into())) };
            Ok(Value::String(crate::dna::translate(&arg_str(a, 0), frame)))
        }));
        s.register("dna", "gcFraction", Box::new(|a| Ok(json!(crate::dna::gc_fraction(&arg_str(a, 0))))));
        s.register("digest", "run", Box::new(|a| {
            not_doc(a.first())?;
            let doc = &a[0];
            let names: Vec<String> = match a.get(1) {
                Some(Value::Array(n)) => n.iter().map(|x| x.as_str().map(String::from).ok_or_else(|| Failure::Type("an enzyme name is not text".into()))).collect::<Result<_, _>>()?,
                _ => return Err(coded("BAD_ARGUMENT", "Enzyme names are a list of strings.")),
            };
            let o = a.get(2).and_then(|o| o.as_object());
            let flag = |k: &str, d: bool| o.and_then(|o| o.get(k)).map_or(d, truthy);
            let opts = DigestOpts { partial: flag("partial", false), dam: flag("dam", true), dcm: flag("dcm", true), skip_blocked: flag("skipBlocked", false) };
            let r = digest::digest(doc["seq"].as_str().unwrap_or(""), truthy(doc.get("circular").unwrap_or(&Value::Null)), &names, opts);
            serde_json::to_value(r).map_err(|e| Failure::Other(e.to_string()))
        }));
        wire(&mut s);
        s
    }

    pub fn version(&self) -> &str { &self.version }

    pub fn api_version(&self) -> u32 { API_VERSION }

    /// Wires an implementation to a name of the surface. Gives false (and wires nothing) for a name that is not in the surface.
    pub fn register(&mut self, ns: &str, name: &str, f: Func) -> bool {
        if arity(ns, name).is_none() { return false }
        self.funcs.insert((ns.to_string(), name.to_string()), f);
        true
    }

    /// Runs `ns.name` on the arguments given. Every failure is a [`ScriptError`] with a code.
    pub fn call(&self, ns: &str, name: &str, args: &[Value]) -> Result<Value, ScriptError> {
        let full = format!("{ns}.{name}");
        if arity(ns, name).is_none() { return Err(ScriptError { code: "ERROR".into(), message: format!("{full}: not a function of the scripting object.") }) }
        match self.funcs.get(&(ns.to_string(), name.to_string())) {
            Some(f) => f(args).map_err(|e| wrap_failure(&full, e)),
            None => Err(ScriptError { code: "NOT_AVAILABLE".into(), message: format!("{full}: not available in this build.") }),
        }
    }

    /// The surface, as `describe()` gives it.
    pub fn describe(&self) -> Value { describe() }
}

// ── the other namespaces: arguments are JSON, as a script gives them; each function converts them for its module ──

fn val<T: Serialize>(t: T) -> Value { serde_json::to_value(t).unwrap_or(Value::Null) }

/// `Number(x)` of an argument: absent is NaN, null is 0.
fn numval(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(t)) => crate::cellstats::js_number(t),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    }
}
fn opt_num(v: Option<&Value>) -> Option<f64> { match v { None | Some(Value::Null) => None, o => Some(numval(o)) } }
/// A typed-in field: absent, null and "" are not given.
fn field(v: Option<&Value>) -> Option<f64> { match v { None | Some(Value::Null) => None, Some(Value::String(t)) if t.is_empty() => None, o => Some(numval(o)) } }
fn key<'a>(o: Option<&'a Value>, k: &str) -> Option<&'a Value> { o.and_then(|o| o.get(k)) }
fn text_of(a: &[Value], i: usize) -> Result<&str, Failure> { match a.get(i) { Some(Value::String(t)) => Ok(t), _ => Err(Failure::Type("the text is not a string".into())) } }
fn bytes_of(v: Option<&Value>) -> Result<Vec<u8>, Failure> {
    match v {
        Some(Value::String(t)) => Ok(t.as_bytes().to_vec()),
        Some(Value::Array(a)) => a.iter().map(|x| x.as_u64().filter(|n| *n < 256).map(|n| n as u8).ok_or_else(|| Failure::Type("a byte is not a whole number from 0 to 255".into()))).collect(),
        // `new Uint8Array(n)`: n zero bytes
        Some(Value::Number(n)) if n.as_u64().is_some_and(|n| n <= 1 << 20) => Ok(vec![0; n.as_u64().unwrap_or(0) as usize]),
        _ => Err(Failure::Type("the data is not text or bytes".into())),
    }
}
fn stat<T: Serialize>(r: Result<T, crate::cellstats::StatError>) -> Result<Value, Failure> {
    match r { Ok(v) => Ok(val(v)), Err(e) if e.thrown => Err(Failure::Other(e.error)), Err(e) => Ok(val(e)) }
}
fn read_opts(o: Option<&Value>) -> crate::readers::ReadOpts {
    let mut r = crate::readers::DEFAULTS;
    if let Some(n) = key(o, "maxRecords").and_then(Value::as_u64) { r.max_records = n as usize }
    if let Some(n) = key(o, "maxLineLength").and_then(Value::as_u64) { r.max_line_length = n as usize }
    if let Some(n) = key(o, "maxColumns").and_then(Value::as_u64) { r.max_columns = n as usize }
    r
}
fn read_result<T: Serialize>(r: Result<T, crate::readers::ReadError>) -> Result<Value, Failure> {
    r.map(val).map_err(|e| Failure::Coded(ScriptError { code: e.code, message: e.message }))
}
/// The read-file handler's answer to a request, as a result or a coded failure.
fn handled(m: Value) -> Result<Value, Failure> {
    let out = crate::fastqreport::handle(&m);
    match out.get("error") {
        Some(e) => Err(Failure::Coded(ScriptError { code: out.get("code").and_then(Value::as_str).unwrap_or("ERROR").into(), message: js_str(e) })),
        None => Ok(out.get("result").cloned().unwrap_or(Value::Null)),
    }
}
fn conc_input(i: &Value) -> crate::cellstats::ConcInput {
    crate::cellstats::ConcInput { count: field(i.get("count")), squares: field(i.get("squares")), dilution: field(i.get("dilution")), chamber: i.get("chamber").and_then(Value::as_str).map(String::from),
        depth_mm: field(i.get("depthMm")), side_mm: field(i.get("sideMm")), level: i.get("level").map(|l| numval(Some(l))) }
}

fn wire(s: &mut Scripting) {
    use crate::{cellstats as cs, fastqreport as fq, formats, imagecal, readers, repstats, thermo};
    s.register("parse", "sequence", Box::new(|a| {
        let bytes = bytes_of(a.get(1))?;
        let r = formats::parse(&arg_str(a, 0), &bytes, None).map_err(Failure::Other)?;
        Ok(json!({ "format": r.format, "docs": val(r.docs) }))
    }));
    s.register("parse", "gtf", Box::new(|a| read_result(readers::parse_gtf(text_of(a, 0)?, read_opts(a.get(1))))));
    s.register("parse", "bed", Box::new(|a| read_result(readers::parse_bed(text_of(a, 0)?, read_opts(a.get(1))))));
    s.register("parse", "vcf", Box::new(|a| read_result(readers::parse_vcf(text_of(a, 0)?, read_opts(a.get(1))))));
    s.register("parse", "fastq", Box::new(|a| read_result(readers::parse_fastq(text_of(a, 0)?, read_opts(a.get(1))))));

    s.register("thermo", "tm", Box::new(|a| {
        let cond = a.get(1).filter(|c| truthy(c)).cloned().unwrap_or_else(|| json!({}));
        Ok(val(thermo::tm(&arg_str(a, 0), &cond, &thermo::TmOpts::default())))
    }));

    s.register("stats", "summarise", Box::new(|a| repstats::summarise(a.first().unwrap_or(&Value::Null), key(a.get(1), "level").and_then(Value::as_f64)).map(val).map_err(Failure::Other)));
    s.register("stats", "replicates", Box::new(|a| {
        let o = a.get(1);
        repstats::replicates(a.first().unwrap_or(&Value::Null), key(o, "kind").and_then(Value::as_str), key(o, "level").and_then(Value::as_f64)).map_err(Failure::Other)
    }));
    s.register("stats", "compare", Box::new(|a| repstats::compare(a.first().unwrap_or(&Value::Null), a.get(1).unwrap_or(&Value::Null)).map_err(Failure::Other)));
    s.register("stats", "tQuantile", Box::new(|a| repstats::t_quantile(numval(a.first()), numval(a.get(1))).map(|x| json!(x)).map_err(Failure::Other)));
    s.register("stats", "poissonInterval", Box::new(|a| stat(cs::poisson_interval(numval(a.first()), opt_num(a.get(1))))));
    s.register("stats", "wilson", Box::new(|a| stat(cs::wilson(numval(a.first()), numval(a.get(1)), opt_num(a.get(2))))));
    s.register("stats", "concentration", Box::new(|a| stat(cs::concentration(&a.first().map(conc_input).unwrap_or_default()))));
    s.register("stats", "viability", Box::new(|a| {
        let n = a.first().unwrap_or(&Value::Null);
        stat(cs::viability(&cs::ViabilityInput { live: numval(n.get("live")), dead: numval(n.get("dead")), chamber: n.get("chamber").and_then(Value::as_str).map(String::from),
            squares: field(n.get("squares")), dilution: field(n.get("dilution")), depth_mm: field(n.get("depthMm")), side_mm: field(n.get("sideMm")), level: n.get("level").map(|l| numval(Some(l))) }))
    }));
    s.register("stats", "cfu", Box::new(|a| {
        let n = a.first().unwrap_or(&Value::Null);
        let colonies = n.get("colonies").and_then(Value::as_array).map(|c| c.iter().map(|x| numval(Some(x))).collect()).unwrap_or_default();
        let range = n.get("range").map(|r| (numval(r.get("lo")), numval(r.get("hi"))));
        stat(cs::cfu(&cs::CfuInput { colonies, volume_plated_ml: numval(n.get("volumePlatedMl")), dilution_factor: numval(n.get("dilutionFactor")), range, level: n.get("level").map(|l| numval(Some(l))) }))
    }));
    s.register("stats", "sizeDistribution", Box::new(|a| {
        let d: Vec<f64> = a.first().and_then(Value::as_array).map(|d| d.iter().map(|x| numval(Some(x))).collect()).unwrap_or_default();
        stat(cs::size_distribution(&d, opt_num(key(a.get(1), "umPerPixel")), opt_num(key(a.get(1), "binWidth"))))
    }));

    s.register("image", "readCalibration", Box::new(|a| Ok(val(imagecal::read_calibration(&bytes_of(a.first())?)))));
    s.register("image", "fromKnownLength", Box::new(|a| Ok(match imagecal::from_known_length(numval(a.first()), numval(a.get(1)), &arg_str(a, 2)) { Ok(u) => json!({ "umPerPixel": u }), Err(e) => json!({ "error": e }) })));
    s.register("image", "scaleBar", Box::new(|a| Ok(match imagecal::scale_bar(numval(a.first()), numval(a.get(1))) { Ok(b) => val(b), Err(e) => json!({ "error": e }) })));

    s.register("reads", "summarise", Box::new(|a| handled(json!({ "type": "summary", "text": a.first().cloned().unwrap_or(Value::Null), "options": a.get(1).cloned().unwrap_or(Value::Null) }))));
    s.register("reads", "barcodeReport", Box::new(|a| handled(json!({ "type": "barcodes", "text": a.first().cloned().unwrap_or(Value::Null), "barcodes": a.get(1).cloned().unwrap_or(Value::Null), "options": a.get(2).cloned().unwrap_or(Value::Null) }))));
    s.register("reads", "parseBarcodes", Box::new(|a| fq::parse_barcodes(text_of(a, 0)?).map(val).map_err(|e| Failure::Coded(ScriptError { code: e.code, message: e.message }))));
}
