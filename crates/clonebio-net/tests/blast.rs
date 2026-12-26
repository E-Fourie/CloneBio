mod common;
use clonebio_net::blast::{self, Client, Query};
use clonebio_net::transport::{FakeTransport, NetError, Response};
use common::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const RESULTS: &str = r#"{"BlastOutput2":[{"report":{"program":"blastn","search_target":{"db":"core_nt"},"results":{"search":{"query_len":10,"hits":[{"len":99,"description":[{"accession":"X1","title":"a thing","sciname":"Homo sapiens"}],"hsps":[{"bit_score":20,"evalue":1e-5,"identity":10,"align_len":10,"query_from":1,"query_to":10,"hit_from":3,"hit_to":12,"qseq":"ACGT","hseq":"ACGT","midline":"||||"}]}]}}}}]}"#;

fn q(seq: &str) -> Query { Query { seq: seq.into(), ..Default::default() } }

/// A pretend NCBI. `ready_after`: the poll number (counting every request) from which the search is READY.
fn ncbi(clock: Rc<FakeClock>, stamps: Rc<RefCell<Vec<i64>>>, ready_after: usize, results: &'static str) -> FakeTransport {
    FakeTransport::new(move |req, n| {
        stamps.borrow_mut().push(clock.t.get());
        let body = String::from_utf8_lossy(req.body.as_deref().unwrap_or(b"")).to_string();
        let text = if body.contains("CMD=Put") { "<!--QBlastInfoBegin\n RID = ABC123\n RTOE = 5\nQBlastInfoEnd-->".to_string() }
            else if req.url.contains("SearchInfo") { if n < ready_after { "Status=WAITING".into() } else { "Status=READY\nThereAreHits=yes".into() } }
            else { results.to_string() };
        Ok(Response { status: 200, body: text.into_bytes() })
    })
}

#[test]
fn a_search_is_sent_polled_and_read_and_respects_the_pacing_rules() {
    let clock = Rc::new(FakeClock::default());
    let stamps = Rc::new(RefCell::new(vec![]));
    let t = ncbi(clock.clone(), stamps.clone(), 4, RESULTS);
    let c = Client::new(&t, &*clock);
    let mut stages = vec![];
    let r = c.run(&Query { seq: "ATGCATGCATGC".into(), program: Some("blastn".into()), ..Default::default() }, &mut |p| stages.push(p.stage), &|| false).unwrap();
    assert_eq!(r.rid, "ABC123");
    let res = r.results.as_ref().unwrap();
    assert_eq!(res.hits[0]["accession"], "X1");
    assert_eq!(res.hits[0]["hsps"][0]["identity"], 10);
    let calls = t.calls.borrow();
    let body0 = String::from_utf8_lossy(calls[0].body.as_ref().unwrap()).to_string();
    assert!(body0.contains("tool=CloneBio"));
    assert!(!body0.contains("email"));
    let s = stamps.borrow();
    for i in 1..s.len() { assert!(s[i] - s[i - 1] >= 10_000, "requests at least 10 s apart") }
    let polls = &s[1..s.len() - 1];
    for i in 1..polls.len() { assert!(polls[i] - polls[i - 1] >= 60_000, "polls at least a minute apart") }
    assert_eq!(stages[0], "sending");
    assert!(stages.contains(&"waiting") && stages.contains(&"reading"));
}

#[test]
fn bad_input_is_refused_before_anything_is_sent() {
    let clock = FakeClock::default();
    let t = FakeTransport::text(|_, _| String::new());
    let c = Client::new(&t, &clock);
    assert!(c.run(&q("AC"), &mut |_| {}, &|| false).unwrap_err().contains("too short"));
    assert_eq!(t.call_count(), 0);
    let long = "A".repeat(500_001);
    assert!(c.submit(&q(&long)).unwrap_err().contains("too long"));
    assert_eq!(t.call_count(), 0);
}

#[test]
fn only_known_programs_and_databases_are_sent() {
    let c = blast::clean(&Query { seq: "ATGCATGCATGC".into(), program: Some("evil".into()), database: Some("../x".into()), ..Default::default() }).unwrap();
    assert_eq!((c.program.as_str(), c.database.as_str()), ("blastn", "core_nt"));
    let p = blast::clean(&Query { seq: "MKVLAAGIVG".into(), program: Some("blastp".into()), ..Default::default() }).unwrap();
    assert_eq!(p.database, "nr");
    assert!(!p.megablast);
    // sequence characters and hit counts are cleaned
    let h = blast::clean(&Query { seq: "at gc-*1234ATGC".into(), hits: Some(500.0), ..Default::default() }).unwrap();
    assert_eq!((h.seq.as_str(), h.hits), ("ATGC-*ATGC", 100.0));
    assert_eq!(blast::clean(&Query { seq: "ATGCATGC".into(), hits: Some(f64::NAN), ..Default::default() }).unwrap().hits, 20.0);
    assert_eq!(blast::clean(&Query { seq: "ATGCATGC".into(), hits: Some(-3.0), ..Default::default() }).unwrap().hits, 1.0);
}

#[test]
fn a_failed_search_is_reported() {
    let clock = FakeClock::default();
    let t = FakeTransport::text(|r, _| if String::from_utf8_lossy(r.body.as_deref().unwrap_or(b"")).contains("CMD=Put") { "RID = Z\nRTOE = 1".into() } else { "Status=FAILED".into() });
    let e = Client::new(&t, &clock).run(&q("ATGCATGCATGC"), &mut |_| {}, &|| false).unwrap_err();
    assert!(e.contains("could not run"), "{e}");
}

#[test]
fn a_contact_email_is_sent_only_when_one_is_given() {
    let clock = FakeClock::default();
    let t = FakeTransport::text(|r, _| if String::from_utf8_lossy(r.body.as_deref().unwrap_or(b"")).contains("CMD=Put") { "RID = Z\nRTOE = 1".into() } else { "Status=READY\nThereAreHits=no".into() });
    let mut c = Client::new(&t, &clock);
    c.email = "a@b.org".into();
    let r = c.run(&q("ATGCATGCATGC"), &mut |_| {}, &|| false).unwrap();
    assert!(String::from_utf8_lossy(t.calls.borrow()[0].body.as_ref().unwrap()).contains("email=a%40b.org"));
    assert!(r.none);
}

#[test]
fn cancel_timeout_and_errors() {
    let clock = Rc::new(FakeClock::default());
    let st = Rc::new(RefCell::new(vec![]));
    let t = ncbi(clock.clone(), st, 1000, RESULTS);
    assert_eq!(Client::new(&t, &*clock).run(&q("ATGCATGCATGC"), &mut |_| {}, &|| true).unwrap_err(), "Cancelled.");
    let clock2 = Rc::new(FakeClock::default());
    let t2 = ncbi(clock2.clone(), Rc::new(RefCell::new(vec![])), 1000, RESULTS);
    let e = Client::new(&t2, &*clock2).run(&q("ATGCATGCATGC"), &mut |_| {}, &|| false).unwrap_err();
    assert!(e.starts_with("NCBI took too long.") && e.contains("ABC123"), "{e}");
    let clock3 = FakeClock::default();
    let bad = FakeTransport::new(|_, _| Ok(Response { status: 503, body: vec![] }));
    assert!(Client::new(&bad, &clock3).run(&q("ATGCATGCATGC"), &mut |_| {}, &|| false).unwrap_err().contains("(503)"));
    let down = FakeTransport::new(|_, _| Err(NetError::Timeout));
    assert!(Client::new(&down, &clock3).submit(&q("ATGCATGCATGC")).is_err());
    let rejected = FakeTransport::text(|_, _| "no id here".into());
    assert_eq!(Client::new(&rejected, &clock3).submit(&q("ATGCATGCATGC")).unwrap_err(), "NCBI did not accept the search.");
    let junk = FakeTransport::text(|_, _| "not json".into());
    assert!(Client::new(&junk, &clock3).fetch_results("X").unwrap_err().contains("could not read"));
}

#[test]
fn short_blastn_queries_use_the_short_settings() {
    let clock = FakeClock::default();
    let t = FakeTransport::text(|_, _| "RID = Z\nRTOE = 1".into());
    Client::new(&t, &clock).submit(&q("ATGCATGCATGC")).unwrap();
    let b = String::from_utf8_lossy(t.calls.borrow()[0].body.as_ref().unwrap()).to_string();
    assert!(b.contains("WORD_SIZE=7") && b.contains("EXPECT=1000") && !b.contains("MEGABLAST"), "{b}");
    assert!(b.ends_with("HITLIST_SIZE=20&WORD_SIZE=7&EXPECT=1000"), "{b}");
}

// ---- differential against main:electron/blast.js ----

const JS_RUN: &str = r#"
const blast = require('./electron/blast.js');
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
(async () => {
  const out = [];
  for (const sc of inp.scenarios) {
    let t = 0; const calls = [];
    const fetch = async (url, init) => {
      const body = init && init.body ? String(init.body) : '';
      calls.push({ url: String(url), body, t, post: !!(init && init.method === 'POST') });
      const n = calls.length;
      let text, status = 200;
      if (body.includes('CMD=Put')) text = sc.put;
      else if (String(url).includes('SearchInfo')) text = n < sc.readyAfter ? 'Status=WAITING' : sc.ready;
      else text = sc.results;
      if (sc.status) status = sc.status;
      return { ok: status >= 200 && status < 300, status, text: async () => text };
    };
    const client = blast.create({ fetch, now: () => t, sleep: async ms => { t += ms; }, email: sc.email || '' });
    const stages = [];
    let r;
    try { r = { ok: await client.run(sc.query, p => stages.push(p), () => false) }; } catch (e) { r = { error: e.message }; }
    out.push({ r, calls, stages });
  }
  const cleaned = inp.cleans.map(c => { try { return { ok: blast.create({}).clean(c) }; } catch (e) { return { error: e.message }; } });
  const parsed = inp.parses.map(c => { try { return { ok: JSON.parse(JSON.stringify(blast.parseResults(c))) }; } catch (e) { return { error: e.message }; } });
  console.log(JSON.stringify({ out, cleaned, parsed }));
})();
"#;

fn query_from(v: &Value) -> Query {
    Query {
        seq: v["seq"].as_str().unwrap_or("").into(),
        program: v.get("program").and_then(Value::as_str).map(String::from),
        database: v.get("database").and_then(Value::as_str).map(String::from),
        megablast: v.get("megablast").and_then(Value::as_bool),
        hits: v.get("hits").and_then(Value::as_f64),
    }
}

#[test]
fn same_inputs_same_requests_and_results_as_the_js_client() {
    let fancy = json!({ "BlastOutput2": [{ "report": { "program": "blastp", "search_target": { "db": "nr" }, "results": { "search": { "query_len": 30, "hits": [
        { "len": 500, "description": [{ "id": "gnl|x|1", "title": "t", "sciname": "E. coli", "taxid": 562 }], "hsps": [
            { "bit_score": 55.5, "score": 100, "evalue": 0, "identity": 20, "positive": 25, "gaps": 2, "align_len": 30, "query_from": 1, "query_to": 30, "hit_from": 40, "hit_to": 10, "hit_strand": "Minus", "qseq": "AC", "hseq": "AG", "midline": "| " },
            { "bit_score": 1.5, "evalue": 3.2e-7, "gaps": 0, "query_strand": "Minus" }] },
        { "description": [] }, { "len": 0 }] } } } }] });
    let scenarios = json!([
        { "put": "RID = ABC\nRTOE = 5", "readyAfter": 4, "ready": "Status=READY\nThereAreHits=yes", "results": RESULTS, "query": { "seq": "ATGCATGCATGC", "program": "blastn" } },
        { "put": "xx RID  =  Q9 \nRTOE=300", "readyAfter": 2, "ready": "Status=READY\nThereAreHits=yes", "results": fancy.to_string(), "query": { "seq": "mkvl aagivg*", "program": "blastp", "database": "swissprot", "hits": 7 }, "email": "me@x.org" },
        { "put": "RID = Z\nRTOE = 1", "readyAfter": 3, "ready": "Status=READY\nThereAreHits=no", "results": "", "query": { "seq": "ATGCATGCATGCATGCATGCATGCATGCATGCATGC", "megablast": false } },
        { "put": "RID = Z\nRTOE = 1", "readyAfter": 3, "ready": "Status=FAILED", "results": "", "query": { "seq": "ATGCATGCATGC" } },
        { "put": "RID = Z\nRTOE = 1", "readyAfter": 3, "ready": "weird", "results": "", "query": { "seq": "ATGCATGCATGC" } },
        { "put": "RID = Z\nRTOE = 1", "readyAfter": 1000, "ready": "", "results": "", "query": { "seq": "ATGCATGCATGC" } },
        { "put": "nothing", "readyAfter": 1, "ready": "", "results": "", "query": { "seq": "ATGCATGCATGC" } },
        { "put": "RID = Z", "readyAfter": 1, "ready": "", "results": "", "query": { "seq": "ATGCATGCATGC" }, "status": 500 },
        { "put": "RID = Z\nRTOE = 2", "readyAfter": 2, "ready": "Status=READY\nThereAreHits=yes", "results": "{}", "query": { "seq": "ATGCATGCATGC" } },
    ]);
    let cleans = json!([
        { "seq": "ATGCATGCATGC", "program": "evil", "database": "../x" }, { "seq": "ACGT" }, { "seq": "ACGTACGT", "hits": 0 }, { "seq": "ACGTACGT", "hits": 2.5 },
        { "seq": "ACGTACGT", "hits": -4 }, { "seq": "ACGTACGT", "hits": 1e9 }, { "seq": "acgt acgt\n12", "program": "tblastx" }, { "seq": "ACGTACGT", "program": "blastx", "database": "pdbaa" },
        { "seq": "ACGTACGT", "megablast": false }, { "seq": "ACGTACGT", "megablast": null }, { "seq": "" },
    ]);
    let parses = json!([ serde_json::from_str::<Value>(RESULTS).unwrap(), fancy, {}, { "BlastOutput2": [] }, { "BlastOutput2": [{ "report": {} }] },
        { "BlastOutput2": [{ "report": { "results": { "search": { "hits": [] } } } }] } ]);
    let Some(js) = node("search", JS_RUN, &json!({ "scenarios": scenarios, "cleans": cleans, "parses": parses })) else { return };

    for (i, sc) in scenarios.as_array().unwrap().iter().enumerate() {
        let clock = Rc::new(FakeClock::default());
        let log: Rc<RefCell<Vec<(i64, bool)>>> = Rc::new(RefCell::new(vec![]));
        let (sc2, clock2, log2) = (sc.clone(), clock.clone(), log.clone());
        let t = FakeTransport::new(move |req, n| {
            let body = String::from_utf8_lossy(req.body.as_deref().unwrap_or(b"")).to_string();
            log2.borrow_mut().push((clock2.t.get(), req.method == clonebio_net::transport::Method::Post));
            let text = if body.contains("CMD=Put") { sc2["put"].as_str().unwrap() } else if req.url.contains("SearchInfo") { if (n as i64) < sc2["readyAfter"].as_i64().unwrap() { "Status=WAITING" } else { sc2["ready"].as_str().unwrap() } } else { sc2["results"].as_str().unwrap() };
            Ok(Response { status: sc2["status"].as_u64().unwrap_or(200) as u16, body: text.as_bytes().to_vec() })
        });
        let mut c = Client::new(&t, &*clock);
        if let Some(e) = sc["email"].as_str() { c.email = e.into() }
        let mut stages = vec![];
        let r = c.run(&query_from(&sc["query"]), &mut |p| stages.push(json!({ "stage": p.stage, "rid": p.rid, "seconds": p.seconds })), &|| false);
        let j = &js["out"][i];
        match &r {
            Ok(o) => assert_same(&o.to_json(), &j["r"]["ok"], &format!("scenario {i} outcome")),
            Err(e) => assert_eq!(Some(e.as_str()), j["r"]["error"].as_str(), "scenario {i} error"),
        }
        let calls = t.calls.borrow();
        let jc = j["calls"].as_array().unwrap();
        assert_eq!(calls.len(), jc.len(), "scenario {i} request count");
        for (k, (rc, jcall)) in calls.iter().zip(jc).enumerate() {
            let body = rc.body.as_ref().map(|b| String::from_utf8_lossy(b).to_string()).unwrap_or_default();
            assert_eq!(body, jcall["body"].as_str().unwrap(), "scenario {i} call {k} body");
            assert_eq!(rc.url, jcall["url"].as_str().unwrap(), "scenario {i} call {k} url");
            assert_eq!(log.borrow()[k].0, jcall["t"].as_i64().unwrap(), "scenario {i} call {k} time");
            assert_eq!(log.borrow()[k].1, jcall["post"].as_bool().unwrap());
        }
        // stages: JS includes undefined fields as missing
        let js_stages: Vec<Value> = j["stages"].as_array().unwrap().iter().map(|s| json!({ "stage": s["stage"], "rid": s.get("rid").cloned().unwrap_or(Value::Null), "seconds": s.get("seconds").cloned().unwrap_or(Value::Null) })).collect();
        assert_same(&Value::Array(stages), &Value::Array(js_stages), &format!("scenario {i} stages"));
    }
    for (i, c) in cleans.as_array().unwrap().iter().enumerate() {
        let j = &js["cleaned"][i];
        match blast::clean(&query_from(c)) {
            Ok(k) => assert_same(&k.to_json(), &j["ok"], &format!("clean {i}")),
            Err(e) => assert_eq!(Some(e.as_str()), j["error"].as_str(), "clean {i}"),
        }
    }
    for (i, p) in parses.as_array().unwrap().iter().enumerate() {
        let j = &js["parsed"][i];
        match blast::parse_results(p) {
            Ok(k) => assert_same(&k.to_json(), &j["ok"], &format!("parse {i}")),
            Err(e) => assert_eq!(Some(e.as_str()), j["error"].as_str(), "parse {i}"),
        }
    }
}
