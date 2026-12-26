mod common;
use clonebio_net::protein_fetch::{self as pf, MAX_BYTES};
use clonebio_net::transport::{self, FakeTransport, NetError, Request, Response, Transport, UreqTransport};
use common::*;
use serde_json::json;
use std::time::Duration;

#[test]
fn one_accession_one_request_and_the_record_comes_back() {
    let t = FakeTransport::text(|_, _| "LOCUS       NP_000509 ...".into());
    let r = pf::fetch_record("np_000509.1", &t).unwrap();
    assert_eq!(r.accession, "NP_000509.1");
    assert_eq!(r.url, "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?db=protein&id=NP_000509.1&rettype=gp&retmode=text&tool=CloneBio");
    assert!(r.text.starts_with("LOCUS"));
    let c = t.calls.borrow();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].url, r.url);
    assert!(c[0].body.is_none() && c[0].timeout == Duration::from_secs(20));
}

#[test]
fn a_bad_accession_is_refused_before_anything_is_sent() {
    let t = FakeTransport::text(|_, _| String::new());
    assert!(pf::fetch_record("not an accession", &t).is_err());
    assert!(pf::fetch_record("", &t).is_err());
    assert_eq!(t.call_count(), 0);
}

#[test]
fn errors_a_big_record_and_a_slow_server_are_reported_in_plain_words() {
    let e = pf::fetch_record("NP_000509.1", &FakeTransport::new(|_, _| Ok(Response { status: 400, body: vec![] }))).unwrap_err();
    assert!(e.starts_with("NCBI answered with an error (400)."), "{e}");
    let big = FakeTransport::text(|_, _| "x".repeat(MAX_BYTES + 1));
    assert_eq!(pf::fetch_record("NP_000509.1", &big).unwrap_err(), "The record is larger than 2 MB and was not read.");
    let exact = FakeTransport::text(|_, _| "x".repeat(MAX_BYTES));
    assert!(pf::fetch_record("NP_000509.1", &exact).is_ok());
    let slow = FakeTransport::new(|_, _| Err(NetError::Timeout));
    assert_eq!(pf::fetch_record("NP_000509.1", &slow).unwrap_err(), "NCBI did not answer within 20 seconds.");
    let huge = FakeTransport::new(|_, _| Err(NetError::TooLarge));
    assert!(pf::fetch_record("NP_000509.1", &huge).unwrap_err().contains("larger than 2 MB"));
}

#[test]
fn the_real_transport_refuses_other_hosts_and_plain_http_without_connecting() {
    let t = UreqTransport::new();
    for u in ["https://evil.example/x", "http://api.github.com/x", "https://github.com.evil.example/x", "https://user@github.com/x", "ftp://github.com/x"] {
        match t.send(&Request::get(u)) { Err(NetError::Blocked(_)) => {}, o => panic!("{u}: {o:?}") }
    }
    let mut sink = Vec::new();
    assert!(matches!(t.download(&Request::get("https://evil.example/a"), &mut sink), Err(NetError::Blocked(_))));
}

#[test]
fn the_host_list_is_exactly_what_the_app_uses() {
    assert_eq!(transport::ALLOWED_HOSTS.len(), 8);
    for url in [clonebio_core::protein_import::HOST, clonebio_net::blast::HOST, clonebio_net::updates::API, "https://github.com/E-Fourie/CloneBio/releases/download/v1/x.dmg"] {
        transport::check_allowed(url, transport::ALLOWED_HOSTS).unwrap();
    }
    assert_eq!(transport::MAX_REDIRECTS, 5);
}

// ---- differential: the protein request is the same text the JS builds ----

#[test]
fn the_request_url_matches_the_js_module() {
    let accs = ["NP_000509.1", "np_000509", "AAA12345.1", "P68871", "bad", "XP_123456789.12"];
    let js = node("protein-fetch", r#"
      const F = require('./electron/protein-fetch.js'); const I = require('./app/js/core/protein-import.js');
      const accs = JSON.parse(require('fs').readFileSync(0, 'utf8'));
      (async () => {
        const out = [];
        for (const a of accs) { try { const r = await F.fetchRecord(a, async () => ({ ok: true, status: 200, text: async () => 'T' })); out.push({ ok: r }); } catch (e) { out.push({ error: e.message }); } }
        const big = []; for (const n of [F.MAX_BYTES, F.MAX_BYTES + 1]) { try { await F.fetchRecord('NP_000509.1', async () => ({ ok: true, status: 200, text: async () => 'x'.repeat(n) })); big.push('ok'); } catch (e) { big.push(e.message); } }
        let st; try { await F.fetchRecord('NP_000509.1', async () => ({ ok: false, status: 503, text: async () => '' })); } catch (e) { st = e.message; }
        console.log(JSON.stringify({ out, big, st }));
      })();"#, &json!(accs));
    let Some(js) = js else { return };
    for (i, a) in accs.iter().enumerate() {
        let t = FakeTransport::text(|_, _| "T".into());
        match pf::fetch_record(a, &t) {
            Ok(r) => assert_same(&json!({ "text": r.text, "url": r.url, "accession": r.accession }), &js["out"][i]["ok"], a),
            Err(e) => assert_eq!(Some(e.as_str()), js["out"][i]["error"].as_str(), "{a}"),
        }
    }
    let m = |n: usize| pf::fetch_record("NP_000509.1", &FakeTransport::text(move |_, _| "x".repeat(n))).map(|_| "ok".to_string()).unwrap_or_else(|e| e);
    assert_eq!(m(MAX_BYTES), js["big"][0].as_str().unwrap());
    assert_eq!(m(MAX_BYTES + 1), js["big"][1].as_str().unwrap());
    let e = pf::fetch_record("NP_000509.1", &FakeTransport::new(|_, _| Ok(Response { status: 503, body: vec![] }))).unwrap_err();
    assert_eq!(Some(e.as_str()), js["st"].as_str());
}

/// Talks to the real GitHub release feed over TLS (one GET). Run by hand: `cargo test -p clonebio-net -- --ignored live`.
#[test]
#[ignore]
fn live_update_check_over_tls() {
    let t = UreqTransport::new();
    let r = clonebio_net::updates::check("0.0.1", &t, &clonebio_net::updates::Env { platform: "darwin".into(), portable: false });
    eprintln!("{r:?}");
    assert!(!matches!(r, clonebio_net::updates::Check::Error { ref message } if message.contains("Could not reach")), "TLS or network failed");
}
