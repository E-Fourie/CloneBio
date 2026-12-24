//! Port of test/links.test.js, plus the dialog flow of main.js `openLink` and a differential run against `new URL`.
mod common;
use clonebio_host::dialogs::{Asked, ScriptedDialogs};
use clonebio_host::links::*;

#[test]
fn listed_hosts_open_at_once() {
    for u in ["https://github.com/E-Fourie/CloneBio", "https://www.ncbi.nlm.nih.gov/nuccore/J01749", "https://blast.ncbi.nlm.nih.gov/Blast.cgi", "HTTPS://GITHUB.COM/x"] {
        assert_eq!(classify(u), Kind::Open, "{u}");
    }
}

#[test]
fn other_https_hosts_ask_first_including_look_alikes() {
    for u in ["https://example.org/", "https://github.com.evil.example/", "https://evilgithub.com/", "https://ncbi.nlm.nih.gov.evil.example/"] {
        assert_eq!(classify(u), Kind::Ask, "{u}");
    }
}

#[test]
fn anything_that_is_not_a_clean_https_address_is_refused() {
    for u in ["http://github.com/", "file:///etc/passwd", "javascript:alert(1)", "https://user:pw@github.com/", "https://", ""] {
        assert_eq!(classify(u), Kind::Refuse, "{u:?}");
    }
}

#[test]
fn the_flow_opens_listed_hosts_asks_for_others_and_ignores_refused_addresses() {
    let d = ScriptedDialogs::new();
    open_link("javascript:alert(1)", &d);
    open_link("https://github.com/x", &d);
    assert!(matches!(d.asked().as_slice(), [Asked::External(u)] if u == "https://github.com/x"));
    // another host: Cancel (the default) opens nothing, "Open in browser" opens it
    let d = ScriptedDialogs::new();
    d.answer_boxes(&[0, 1]);
    open_link("https://example.org/a", &d);
    open_link("https://example.org/b", &d);
    let log = d.asked();
    assert_eq!(log.len(), 3);
    match &log[0] { Asked::MessageBox(b) => assert_eq!((b.message.as_str(), b.detail.as_str()), ("Open a link in your web browser?", "example.org\n\nhttps://example.org/a")), _ => panic!() }
    assert!(matches!(&log[2], Asked::External(u) if u == "https://example.org/b"));
}

#[test]
fn differential_classification_matches_the_js() {
    if !common::have_node() { eprintln!("node is not installed: skipped"); return }
    let urls = [
        "https://github.com/E-Fourie/CloneBio", "https://www.ncbi.nlm.nih.gov/nuccore/J01749", "https://blast.ncbi.nlm.nih.gov/Blast.cgi", "HTTPS://GITHUB.COM/x",
        "https://example.org/", "https://github.com.evil.example/", "https://evilgithub.com/", "https://ncbi.nlm.nih.gov.evil.example/", "http://github.com/", "file:///etc/passwd",
        "javascript:alert(1)", "https://user:pw@github.com/", "https://", "", "https://github.com:443/x", "https://github.com:abc/x", "https://github.com:99999/x", "https:///github.com/x",
        "https://@github.com/", "https://:@github.com/", "https://u@github.com/", "https://github.com/\u{0}", "https://github .com/", "https://github.com./", "https://GitHub.com?x=1", "https://github.com#f",
        "https://git\thub.com/", "https://[::1]/x", "https://a<b.com/", "https://github.com\\@evil.com/", "https://evil.com\\@github.com/", "https://x.github.com/", "https://.github.com/",
        "https://sub.ncbi.nlm.nih.gov:8080/p", "https:\\\\github.com/", "https:/github.com/", "https://github.com%2eevil.com/", "https://gıthub.com/", "https://127.0.0.1/", "https://1.2.3/",
    ];
    let list = serde_json::to_string(&urls[..]).unwrap();
    let t = common::Tmp::new("links");
    let out = common::node(&format!("const L=require(ROOT+'/electron/links.js'); console.log(JSON.stringify({list}.map(u=>L.classify(u))));"), t.p()).unwrap();
    let js: Vec<String> = serde_json::from_str(out.trim()).unwrap();
    let mut diffs = vec![];
    for (u, j) in urls.iter().zip(js) {
        let r = match classify(u) { Kind::Open => "open", Kind::Ask => "ask", Kind::Refuse => "refuse" };
        if r != j { diffs.push(format!("{u:?}: rust {r}, js {j}")) }
    }
    assert!(diffs.is_empty(), "{diffs:#?}");
}
