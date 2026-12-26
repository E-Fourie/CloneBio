mod common;
use clonebio_net::transport::{FakeTransport, NetError, Response};
use clonebio_net::updates::{self as up, Action, Check, Env};
use common::*;
use serde_json::{json, Value};

fn reply(status: u16, body: Value) -> FakeTransport { FakeTransport::new(move |_, _| Ok(Response { status, body: body.to_string().into_bytes() })) }
fn env(p: &str) -> Env { Env { platform: p.into(), portable: false } }

#[test]
fn versions_compare_numerically() {
    assert_eq!(up::compare("0.9.0", "0.10.0"), -1);
    assert_eq!(up::compare("v1.2.0", "1.2"), 0);
    assert_eq!(up::compare("2.0.0", "1.9.9"), 1);
}

#[test]
fn a_newer_release_is_offered_with_a_link_on_clonebios_own_github_only() {
    let r = up::check("0.1.0", &reply(200, json!({ "tag_name": "v0.2.0", "html_url": "https://github.com/E-Fourie/CloneBio/releases/tag/v0.2.0", "body": "notes" })), &env("linux"));
    match r { Check::Available { version, notes, .. } => { assert_eq!(version, "0.2.0"); assert_eq!(notes, "notes") } o => panic!("{o:?}") }
    match up::check("0.1.0", &reply(200, json!({ "tag_name": "v0.2.0", "html_url": "https://evil.example/x" })), &env("linux")) {
        Check::Available { url, .. } => assert!(url.starts_with(up::PAGE_PREFIX)), o => panic!("{o:?}"),
    }
}

#[test]
fn the_same_or_an_older_release_means_up_to_date_and_problems_are_reported() {
    assert!(matches!(up::check("0.2.0", &reply(200, json!({ "tag_name": "v0.2.0" })), &env("linux")), Check::Latest { .. }));
    assert!(matches!(up::check("0.1.0", &reply(404, json!({})), &env("linux")), Check::Error { .. }));
    let off = FakeTransport::new(|_, _| Err(NetError::Io("offline".into())));
    assert!(matches!(up::check("0.1.0", &off, &env("linux")), Check::Error { .. }));
}

fn assets() -> Value {
    let base = "https://github.com/E-Fourie/CloneBio/releases/download/v0.2.0/";
    json!([
        { "name": "CloneBio-0.2.0-mac-universal.dmg", "browser_download_url": format!("{base}CloneBio-0.2.0-mac-universal.dmg") },
        { "name": "CloneBio-0.2.0-win-x64-setup.exe", "browser_download_url": format!("{base}CloneBio-0.2.0-win-x64-setup.exe") },
        { "name": "CloneBio-0.2.0-win-x64-portable.exe", "browser_download_url": format!("{base}CloneBio-0.2.0-win-x64-portable.exe") },
        { "name": "x.dmg", "browser_download_url": "https://evil.example/x.dmg" },
    ])
}

#[test]
fn the_download_button_picks_the_right_release_file_and_only_from_clonebios_own_downloads() {
    let a = assets();
    assert!(up::pick_asset(Some(&a), "darwin", false).unwrap().ends_with("mac-universal.dmg"));
    assert!(up::pick_asset(Some(&a), "win32", false).unwrap().ends_with("setup.exe"));
    assert!(up::pick_asset(Some(&a), "win32", true).unwrap().ends_with("portable.exe"));
    assert_eq!(up::pick_asset(Some(&json!([a[3]])), "darwin", false), None);
    assert_eq!(up::pick_asset(None, "linux", false), None);
}

#[test]
fn a_release_outranks_its_own_pre_releases_and_pre_releases_compare_part_by_part() {
    assert_eq!(up::compare("0.3.0-beta.1", "0.3.0"), -1);
    assert_eq!(up::compare("0.3.0", "0.3.0-beta.1"), 1);
    assert_eq!(up::compare("1.0.0-rc.2", "1.0.0-rc.1"), 1);
    assert_eq!(up::compare("1.0.0-rc.1", "1.0.0-rc.1"), 0);
}

#[test]
fn the_check_takes_the_newest_release_betas_included_and_finds_the_dmg_and_its_checksum_file() {
    let base = format!("{}releases/download/", up::PAGE_PREFIX);
    let list = json!([
        { "tag_name": "v0.1.2", "draft": false, "html_url": format!("{}releases/tag/v0.1.2", up::PAGE_PREFIX), "assets": [] },
        { "tag_name": "v0.2.0", "draft": false, "prerelease": true, "html_url": format!("{}releases/tag/v0.2.0", up::PAGE_PREFIX), "body": "n", "assets": [
            { "name": "CloneBio-0.2.0-mac-universal.dmg", "browser_download_url": format!("{base}v0.2.0/CloneBio-0.2.0-mac-universal.dmg") },
            { "name": "SHA256SUMS.txt", "browser_download_url": format!("{base}v0.2.0/SHA256SUMS.txt") }] },
        { "tag_name": "v9.9.9", "draft": true, "assets": [] },
    ]);
    match up::check("0.1.2", &reply(200, list), &env("darwin")) {
        Check::Available { version, download, sums, .. } => {
            assert_eq!(version, "0.2.0");
            assert!(download.unwrap().ends_with(".dmg")); assert!(sums.unwrap().ends_with("SHA256SUMS.txt"));
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn the_daily_check_and_what_the_button_does() {
    assert!(up::check_due(None, 5));
    assert!(!up::check_due(Some(1_000), 1_000 + 3_600_000));
    assert!(up::check_due(Some(1_000), 1_000 + up::CHECK_INTERVAL_MS));
    assert!(up::check_due(Some(10_000), 5)); // the clock went backwards: check again
    assert_eq!(up::plan("darwin", false, true, true, true), Action::Install);
    assert_eq!(up::plan("win32", false, true, true, true), Action::Install);
    assert_eq!(up::plan("win32", true, true, true, true), Action::OpenReleasePage); // portable exe: only the release page
    assert_eq!(up::plan("darwin", false, true, true, false), Action::OpenReleasePage); // no checksum file: never install
    assert_eq!(up::plan("darwin", false, false, true, true), Action::OpenReleasePage);
    assert_eq!(up::plan("linux", false, true, true, true), Action::OpenReleasePage);
}

#[test]
fn the_request_names_the_tool_and_goes_to_the_release_feed_only() {
    let t = reply(200, json!([]));
    let _ = up::check("0.1.0", &t, &env("linux"));
    let c = t.calls.borrow();
    assert_eq!(c[0].url, up::API);
    assert!(c[0].headers.iter().any(|(k, v)| k == "User-Agent" && v == "CloneBio-update-check"));
    assert!(c[0].body.is_none());
}

// ---- differential against main:electron/updates.js ----

const JS: &str = r#"
const up = require('./electron/updates.js');
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
(async () => {
  const compares = inp.pairs.map(([a, b]) => up.compare(a, b));
  const checks = [];
  for (const c of inp.checks) {
    const f = async () => { if (c.throw) throw new Error('offline'); return { status: c.status, ok: c.status >= 200 && c.status < 300, json: async () => { if (c.bad) throw new Error('bad'); return c.body; } }; };
    checks.push(JSON.parse(JSON.stringify(await up.check(c.current, f, c.env))));
  }
  const picks = inp.picks.map(p => [up.pickAsset(p.assets, p.platform, p.portable), up.pickSums(p.assets)]);
  console.log(JSON.stringify({ compares, checks, picks }));
})();
"#;

#[test]
fn same_inputs_same_answers_as_the_js_module() {
    let vers = ["0.9.0", "0.10.0", "v1.2.0", "1.2", "2.0.0", "1.9.9", "0.3.0-beta.1", "0.3.0", "1.0.0-rc.2", "1.0.0-rc.1", "1.0.0-rc", "1.0.0-alpha.beta", "1.0.0-alpha.1", "1.0.0-1", "1.0.0-alpha", "1.0.0+build5", "1.0", "1", "0.0.0", "x.y", "1.2.3.4", "1.2.3-", "V3.1", "10.0.0-b.2", "10.0.0-b.10", "1.0.0-rc.1.1", "01.2", "1.2a.3"];
    let mut pairs = vec![];
    for a in vers { for b in vers { pairs.push(json!([a, b])) } }
    let base = "https://github.com/E-Fourie/CloneBio/releases/download/v0.2.0/";
    let rel = |tag: &str, draft: bool| json!({ "tag_name": tag, "draft": draft, "html_url": format!("https://github.com/E-Fourie/CloneBio/releases/tag/{tag}"), "body": "é".repeat(2000), "assets": [
        { "name": "A-mac.dmg", "browser_download_url": format!("{base}A-mac.dmg") }, { "name": "SHA256SUMS", "browser_download_url": format!("{base}SHA256SUMS") },
        { "name": "p-portable.exe", "browser_download_url": format!("{base}p-portable.exe") }, { "name": "s-setup.exe", "browser_download_url": format!("{base}s-setup.exe") }] });
    let checks = vec![
        json!({ "current": "0.1.0", "status": 200, "body": [rel("v0.2.0", false), rel("v0.3.0-beta.1", false), rel("v9.0.0", true)], "env": { "platform": "darwin" } }),
        json!({ "current": "0.1.0", "status": 200, "body": [rel("v0.2.0", false)], "env": { "platform": "win32", "portable": true } }),
        json!({ "current": "0.1.0", "status": 200, "body": [rel("v0.2.0", false)], "env": { "platform": "win32" } }),
        json!({ "current": "0.1.0", "status": 200, "body": rel("v0.2.0", false), "env": {} }),
        json!({ "current": "0.2.0", "status": 200, "body": rel("v0.2.0", false), "env": {} }),
        json!({ "current": "5.0.0", "status": 200, "body": [rel("v0.2.0", false)], "env": {} }),
        json!({ "current": "0.1.0", "status": 200, "body": [], "env": {} }),
        json!({ "current": "0.1.0", "status": 200, "body": [rel("v0.2.0", true)], "env": {} }),
        json!({ "current": "0.1.0", "status": 200, "body": { "tag_name": "" }, "env": {} }),
        json!({ "current": "0.1.0", "status": 200, "body": { "html_url": "x" }, "env": {} }),
        json!({ "current": "0.1.0", "status": 200, "body": { "tag_name": "v0.2.0" }, "env": {} }),
        json!({ "current": "0.1.0", "status": 404, "body": {}, "env": {} }),
        json!({ "current": "0.1.0", "status": 500, "body": {}, "env": {} }),
        json!({ "current": "0.1.0", "status": 200, "bad": true, "body": {}, "env": {} }),
        json!({ "current": "0.1.0", "throw": true, "env": {} }),
    ];
    let picks = vec![
        json!({ "assets": rel("v1", false)["assets"], "platform": "darwin", "portable": false }),
        json!({ "assets": rel("v1", false)["assets"], "platform": "win32", "portable": true }),
        json!({ "assets": rel("v1", false)["assets"], "platform": "win32", "portable": false }),
        json!({ "assets": rel("v1", false)["assets"], "platform": "linux", "portable": false }),
        json!({ "assets": [{ "name": "SHA256SUMS.txt", "browser_download_url": "https://evil.example/SHA256SUMS.txt" }, { "name": "sha256sums.TXT", "browser_download_url": format!("{base}sums") }], "platform": "darwin" }),
        json!({ "assets": [{ "name": 5, "browser_download_url": format!("{base}a.dmg") }, null, { "name": "b.DMG" }], "platform": "darwin" }),
        json!({ "assets": "nope", "platform": "darwin" }),
    ];
    let Some(js) = node("updates", JS, &json!({ "pairs": pairs, "checks": checks, "picks": picks })) else { return };
    for (i, p) in pairs.iter().enumerate() {
        assert_eq!(up::compare(p[0].as_str().unwrap(), p[1].as_str().unwrap()) as i64, js["compares"][i].as_i64().unwrap(), "compare {p}");
    }
    for (i, c) in checks.iter().enumerate() {
        let t = if c["throw"].as_bool() == Some(true) { FakeTransport::new(|_, _| Err(NetError::Io("offline".into()))) }
            else if c["bad"].as_bool() == Some(true) { FakeTransport::new(|_, _| Ok(Response { status: 200, body: b"not json".to_vec() })) }
            else { let (s, b) = (c["status"].as_u64().unwrap() as u16, c["body"].clone()); FakeTransport::new(move |_, _| Ok(Response { status: s, body: b.to_string().into_bytes() })) };
        let e = Env { platform: c["env"]["platform"].as_str().unwrap_or("").into(), portable: c["env"]["portable"].as_bool().unwrap_or(false) };
        let r = up::check(c["current"].as_str().unwrap(), &t, &e).to_json();
        // JSON.stringify leaves out undefined/null-valued download and sums differently: normalise nulls away
        let strip = |v: &Value| { let mut v = v.clone(); if let Some(o) = v.as_object_mut() { o.retain(|_, x| !x.is_null()) } v };
        assert_same(&strip(&r), &strip(&js["checks"][i]), &format!("check {i}"));
    }
    for (i, p) in picks.iter().enumerate() {
        let a = p.get("assets");
        let got = json!([up::pick_asset(a, p["platform"].as_str().unwrap(), p["portable"].as_bool().unwrap_or(false)), up::pick_sums(a)]);
        assert_same(&got, &js["picks"][i], &format!("pick {i}"));
    }
}
