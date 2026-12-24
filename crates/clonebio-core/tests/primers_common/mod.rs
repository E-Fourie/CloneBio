//! Shared helpers of the primers-group parity tests: load a fixture (putting the shared `defs` back), compare
//! serde_json values with an explicit floating-point tolerance, and run every case of one function.
#![allow(dead_code)]

use serde::Serialize;
use serde_json::{json, Value};

#[path = "../common/mod.rs"]
mod gz;

/// Loads `tests/fixtures/parity-primers-<name>.json` and replaces each "$$def:N" by its definition.
pub fn load(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/parity-primers-{name}.json", env!("CARGO_MANIFEST_DIR"));
    let mut v: Value = serde_json::from_str(&gz::read_fixture(&p)).unwrap();
    let defs = v.as_object_mut().unwrap().remove("defs").unwrap();
    expand(&mut v, defs.as_array().unwrap());
    v
}

fn expand(v: &mut Value, defs: &[Value]) {
    match v {
        Value::String(s) => { if let Some(n) = s.strip_prefix("$$def:") { *v = defs[n.parse::<usize>().unwrap()].clone() } }
        Value::Array(a) => a.iter_mut().for_each(|x| expand(x, defs)),
        Value::Object(m) => m.values_mut().for_each(|x| expand(x, defs)),
        _ => {}
    }
}

/// How numbers are compared: exactly (`tol` 0) or, where a maths-library difference is unavoidable, to a relative
/// tolerance (`|a-b| <= tol * max(1, |a|, |b|)`). `fuzzy` counts the numbers that were not bit-identical.
#[derive(Default)]
pub struct Cmp { pub tol: f64, pub fuzzy: usize, pub worst: f64 }

impl Cmp {
    pub fn new(tol: f64) -> Self { Cmp { tol, ..Default::default() } }
    pub fn eq(&mut self, got: &Value, want: &Value, path: &str) -> Result<(), String> {
        match (got, want) {
            (Value::Number(a), Value::Number(b)) => {
                let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                if a == b { return Ok(()) }
                let rel = (a - b).abs() / 1f64.max(a.abs()).max(b.abs());
                if self.tol > 0.0 && rel <= self.tol { self.fuzzy += 1; self.worst = self.worst.max(rel); Ok(()) } else { Err(format!("{path}: got {a:?}, want {b:?}")) }
            }
            (Value::Array(a), Value::Array(b)) => {
                if a.len() != b.len() { return Err(format!("{path}: length {} vs {}", a.len(), b.len())) }
                for (i, (x, y)) in a.iter().zip(b).enumerate() { self.eq(x, y, &format!("{path}[{i}]"))? }
                Ok(())
            }
            (Value::Object(a), Value::Object(b)) => {
                let (mut ka, mut kb): (Vec<_>, Vec<_>) = (a.keys().collect(), b.keys().collect());
                ka.sort();
                kb.sort();
                if ka != kb { return Err(format!("{path}: keys {ka:?} vs {kb:?}")) }
                for k in ka { self.eq(&a[k], &b[k], &format!("{path}.{k}"))? }
                Ok(())
            }
            (a, b) => if a == b { Ok(()) } else { Err(format!("{path}: got {a}, want {b}")) },
        }
    }
}

/// `Result<T, String>` as the fixtures write it: the value, or `{ "$err": message }`.
pub fn r<T: Serialize>(x: Result<T, String>) -> Value {
    match x { Ok(v) => serde_json::to_value(v).unwrap(), Err(e) => json!({ "$err": e }) }
}
pub fn v<T: Serialize>(x: T) -> Value { serde_json::to_value(x).unwrap() }

pub fn de<T: serde::de::DeserializeOwned>(x: &Value) -> T { serde_json::from_value(x.clone()).unwrap_or_else(|e| panic!("input {x}: {e}")) }
pub fn s(x: &Value) -> &str { x.as_str().unwrap_or("") }
pub fn f(x: &Value) -> f64 { x.as_f64().unwrap_or(f64::NAN) }

/// Runs `func` over every case of `fixture[key]` and requires the output to equal the JS output.
pub fn run(fx: &Value, key: &str, tol: f64, func: impl Fn(&Value) -> Value) {
    let cases = fx[key].as_array().unwrap_or_else(|| panic!("no cases for {key}"));
    assert!(!cases.is_empty(), "{key}: no cases");
    let mut cmp = Cmp::new(tol);
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let got = func(&c["in"]);
        if let Err(e) = cmp.eq(&got, &c["out"], "$") { bad.push(format!("{key} case {i}: {e}\n   input: {}", c["in"].to_string().chars().take(300).collect::<String>())) }
    }
    if cmp.fuzzy > 0 { eprintln!("{key}: {} numbers differed within tolerance {} (worst relative {:e})", cmp.fuzzy, tol, cmp.worst) }
    assert!(bad.is_empty(), "{} of {} cases differ:\n{}", bad.len(), cases.len(), bad.iter().take(6).cloned().collect::<Vec<_>>().join("\n"));
}
