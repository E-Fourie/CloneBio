mod common;
use clonebio_core::hash::sha256_hex;
use clonebio_net::macupdate::{self as u, Env, Host, Info, StdHost};
use clonebio_net::transport::{FakeTransport, NetError, Response};
use common::*;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};

#[test]
fn the_checksum_for_a_file_is_read_from_a_sha256sums_list() {
    let sums = format!("{}  CloneBio-1.0.0-mac-universal.dmg\n{} *CloneBio-1.0.0-win-x64-setup.exe\n", "a".repeat(64), "B".repeat(64));
    assert_eq!(u::hash_for(&sums, "CloneBio-1.0.0-mac-universal.dmg"), Some("a".repeat(64)));
    assert_eq!(u::hash_for(&sums, "CloneBio-1.0.0-win-x64-setup.exe"), Some("b".repeat(64)));
    assert_eq!(u::hash_for(&sums, "other.dmg"), None);
    assert_eq!(u::hash_for(&format!("{}  dist/x.dmg\r\n", "c".repeat(64)), "x.dmg"), Some("c".repeat(64)));
}

#[test]
fn the_app_is_replaced_where_it_runs_or_in_applications_when_it_runs_from_a_disk_image() {
    assert_eq!(u::target_bundle("/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio"), "/Users/x/Applications/CloneBio.app");
    assert_eq!(u::target_bundle("/Volumes/CloneBio 1.0/CloneBio.app/Contents/MacOS/CloneBio"), "/Applications/CloneBio.app");
    assert_eq!(u::target_bundle("/private/var/folders/ab/T/AppTranslocation/X/d/CloneBio.app/Contents/MacOS/CloneBio"), "/Applications/CloneBio.app");
}

#[test]
fn file_names_come_from_the_download_address() {
    assert_eq!(u::file_name("https://github.com/E-Fourie/CloneBio/releases/download/v9.0.0/CloneBio-9.0.0-mac-universal.dmg"), "CloneBio-9.0.0-mac-universal.dmg");
    assert_eq!(u::file_name("https://github.com/x/releases/download/v1/My%20App.dmg?x=1"), "My App.dmg");
}

// ---- the decision logic, with a fake host and a fake network ----

struct FakeHost { writable: bool, spawned: RefCell<Vec<(PathBuf, Vec<String>)>>, quit: Cell<bool> }
impl FakeHost { fn new(writable: bool) -> FakeHost { FakeHost { writable, spawned: Default::default(), quit: Cell::new(false) } } }
impl Host for FakeHost {
    fn is_writable(&self, _: &Path) -> bool { self.writable }
    fn spawn_helper(&self, script: &Path, args: &[String]) -> io::Result<()> {
        assert!(script.exists(), "the script is on disk when it is started");
        self.spawned.borrow_mut().push((script.to_path_buf(), args.to_vec())); Ok(())
    }
    fn quit(&self) { self.quit.set(true) }
}

const DL: &str = "https://github.com/E-Fourie/CloneBio/releases/download/v9.0.0/CloneBio-9.0.0-mac-universal.dmg";
const SUMS: &str = "https://github.com/E-Fourie/CloneBio/releases/download/v9.0.0/SHA256SUMS.txt";
const NAME: &str = "CloneBio-9.0.0-mac-universal.dmg";

fn net(file: &'static [u8], sums_text: String) -> FakeTransport {
    FakeTransport::new(move |req, _| Ok(Response { status: 200, body: if req.url.contains("SHA256SUMS") { sums_text.clone().into_bytes() } else { file.to_vec() } }))
}
fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cb-net-mac-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d
}
fn leftovers(d: &Path) -> usize { std::fs::read_dir(d).unwrap().count() }
fn info() -> Info { Info { download: DL.into(), sums: SUMS.into() } }

#[test]
fn a_matching_download_is_staged_started_and_the_app_asked_to_quit() {
    let d = tmpdir("ok");
    let file: &'static [u8] = b"pretend disk image";
    let t = net(file, format!("{}  {NAME}\n", sha256_hex(file)));
    let h = FakeHost::new(true);
    let env = Env { exe: "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 4242, tmp: d.clone(), noopen: true, transport: &t, host: &h };
    let done = u::install(&info(), &env).unwrap();
    assert!(h.quit.get(), "the app is asked to quit");
    assert_eq!(done.target, "/Users/x/Applications/CloneBio.app");
    assert_eq!(std::fs::read(&done.dmg).unwrap(), file);
    assert_eq!(std::fs::read_to_string(&done.script).unwrap(), u::SCRIPT);
    let s = h.spawned.borrow();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].1, vec!["4242".to_string(), done.dmg.display().to_string(), done.target.clone(), "noopen".into()]);
    // the files that were fetched are exactly the two release files, with the updater's user agent
    let c = t.calls.borrow();
    assert_eq!(c.iter().map(|r| r.url.as_str()).collect::<Vec<_>>(), vec![DL, SUMS]);
    assert!(c.iter().all(|r| r.headers.iter().any(|(k, v)| k == "User-Agent" && v == "CloneBio-updater")));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_download_that_does_not_match_its_checksum_is_not_installed() {
    let d = tmpdir("bad");
    let t = net(b"pretend disk image", format!("{}  {NAME}\n", "f".repeat(64)));
    let h = FakeHost::new(true);
    let env = Env { exe: "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 1, tmp: d.clone(), noopen: true, transport: &t, host: &h };
    let e = u::install(&info(), &env).unwrap_err();
    assert!(e.contains("checksum"), "{e}");
    assert!(h.spawned.borrow().is_empty() && !h.quit.get());
    assert_eq!(leftovers(&d), 0, "the downloaded files do not stay behind");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_release_that_does_not_list_the_file_in_its_checksums_is_not_installed() {
    let d = tmpdir("unlisted");
    let t = net(b"x", format!("{}  something-else.dmg\n", "f".repeat(64)));
    let h = FakeHost::new(true);
    let env = Env { exe: "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 1, tmp: d.clone(), noopen: true, transport: &t, host: &h };
    assert!(u::install(&info(), &env).unwrap_err().contains("checksum"));
    assert!(h.spawned.borrow().is_empty());
    assert_eq!(leftovers(&d), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn files_from_anywhere_but_clonebios_own_release_are_refused_before_any_request() {
    let d = tmpdir("prefix");
    let t = net(b"x", String::new());
    let h = FakeHost::new(true);
    let env = Env { exe: "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 1, tmp: d.clone(), noopen: true, transport: &t, host: &h };
    for (dl, sums) in [("https://evil.example/a.dmg", SUMS), (DL, "https://evil.example/SHA256SUMS.txt")] {
        let e = u::install(&Info { download: dl.into(), sums: sums.into() }, &env).unwrap_err();
        assert!(e.contains("does not have the files"), "{e}");
    }
    assert_eq!(t.call_count(), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_folder_that_cannot_be_written_is_reported_before_downloading() {
    let d = tmpdir("ro");
    let t = net(b"x", String::new());
    let h = FakeHost::new(false);
    let env = Env { exe: "/Volumes/CloneBio 1.0/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 1, tmp: d.clone(), noopen: true, transport: &t, host: &h };
    let e = u::install(&info(), &env).unwrap_err();
    assert!(e.contains("cannot write to /Applications"), "{e}");
    assert_eq!(t.call_count(), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn network_failures_leave_nothing_behind() {
    let d = tmpdir("netfail");
    let h = FakeHost::new(true);
    let mk = |status_dl: u16, status_sums: u16| FakeTransport::new(move |req, _| Ok(Response { status: if req.url.contains("SHA256SUMS") { status_sums } else { status_dl }, body: b"x".to_vec() }));
    for (a, b, want) in [(404, 200, "The download failed (404)"), (200, 500, "checksum file could not be fetched (500)")] {
        let t = mk(a, b);
        let env = Env { exe: "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 1, tmp: d.clone(), noopen: true, transport: &t, host: &h };
        let e = u::install(&info(), &env).unwrap_err();
        assert!(e.contains(want), "{e}");
    }
    let down = FakeTransport::new(|_, _| Err(NetError::TooLarge));
    let env = Env { exe: "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio".into(), pid: 1, tmp: d.clone(), noopen: true, transport: &down, host: &h };
    assert!(u::install(&info(), &env).is_err());
    assert_eq!(leftovers(&d), 0);
    let _ = std::fs::remove_dir_all(&d);
}

// ---- the real thing, on a Mac: a fake old app is replaced by the app inside a disk image, once the checksum matches ----

fn on_mac() -> bool { cfg!(target_os = "macos") && std::process::Command::new("hdiutil").arg("help").output().is_ok() }

struct Fx { root: PathBuf, dmg: PathBuf, exe: String }
fn fixture(tag: &str, version: &str) -> Fx {
    let root = tmpdir(tag);
    let mk = |dir: PathBuf, v: &str| {
        let app = dir.join("CloneBio.app/Contents");
        std::fs::create_dir_all(app.join("MacOS")).unwrap();
        std::fs::write(app.join("VERSION"), v).unwrap();
        std::fs::write(app.join("MacOS/CloneBio"), "#!/bin/sh\n").unwrap();
    };
    mk(root.join("apps"), "old"); mk(root.join("src"), version);
    let dmg = root.join("CloneBio-9.0.0-mac-universal.dmg");
    let ok = std::process::Command::new("hdiutil").args(["create", "-quiet", "-srcfolder"]).arg(root.join("src")).args(["-volname", "CloneBio", "-format", "UDZO"]).arg(&dmg).status().unwrap();
    assert!(ok.success());
    let exe = root.join("apps/CloneBio.app/Contents/MacOS/CloneBio").display().to_string();
    Fx { root, dmg, exe }
}
fn dead_pid() -> u32 { let mut c = std::process::Command::new("true").spawn().unwrap(); c.wait().unwrap(); c.id() }
fn wait_for(f: impl Fn() -> bool) -> bool { for _ in 0..600 { if f() { return true } std::thread::sleep(std::time::Duration::from_millis(100)) } false }

fn run_real(fx: &Fx, sums_text: String) -> Result<u::Installed, String> {
    let bytes: &'static [u8] = Box::leak(std::fs::read(&fx.dmg).unwrap().into_boxed_slice());
    let t = net(bytes, sums_text);
    let quit = std::rc::Rc::new(Cell::new(false));
    let q2 = quit.clone();
    let h = StdHost { on_quit: Box::new(move || q2.set(true)) };
    let env = Env { exe: fx.exe.clone(), pid: dead_pid(), tmp: fx.root.clone(), noopen: true, transport: &t, host: &h };
    let r = u::install(&info(), &env);
    if r.is_ok() { assert!(quit.get(), "the app is asked to quit") }
    r
}

#[test]
fn real_a_matching_download_replaces_the_installed_app() {
    if !on_mac() { eprintln!("skipped: not a Mac"); return }
    let fx = fixture("real-ok", "new");
    let sums = format!("{}  {NAME}\n", u::sha256_file(&fx.dmg).unwrap());
    run_real(&fx, sums).unwrap();
    let v = fx.root.join("apps/CloneBio.app/Contents/VERSION");
    assert!(wait_for(|| std::fs::read_to_string(&v).map(|s| s == "new").unwrap_or(false)), "the new app is in place");
    assert!(wait_for(|| !fx.root.join("apps/CloneBio.app.old").exists()), "the old copy is gone");
    let _ = std::fs::remove_dir_all(&fx.root);
}

#[test]
fn real_a_mismatch_or_an_unlisted_file_is_not_installed() {
    if !on_mac() { eprintln!("skipped: not a Mac"); return }
    let fx = fixture("real-bad", "new");
    assert!(run_real(&fx, format!("{}  {NAME}\n", "f".repeat(64))).unwrap_err().contains("checksum"));
    assert!(run_real(&fx, format!("{}  something-else.dmg\n", "f".repeat(64))).unwrap_err().contains("checksum"));
    assert_eq!(std::fs::read_to_string(fx.root.join("apps/CloneBio.app/Contents/VERSION")).unwrap(), "old");
    let _ = std::fs::remove_dir_all(&fx.root);
}

// ---- differential against main:electron/macupdate.js ----

const JS: &str = r#"
const U = require('./electron/macupdate.js');
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
console.log(JSON.stringify({ hashes: inp.hashes.map(([t, n]) => U.hashFor(t, n)), targets: inp.targets.map(e => U.targetBundle(e)), script: U.SCRIPT, prefix: U.PREFIX }));
"#;

#[test]
fn same_inputs_same_answers_as_the_js_module() {
    let h = "0123456789abcdefABCDEF0123456789abcdefABCDEF0123456789abcdefABCD";
    assert_eq!(h.len(), 64);
    let hashes = vec![
        json!([format!("{h}  a.dmg\n"), "a.dmg"]), json!([format!("{h} *a.dmg\r\n{h}  b.dmg"), "b.dmg"]), json!([format!("{h}  dir/a.dmg"), "a.dmg"]),
        json!([format!("{h}a.dmg"), "a.dmg"]), json!([format!("{}  a.dmg", &h[..63]), "a.dmg"]), json!([format!("{h}\ta.dmg   \n"), "a.dmg"]),
        json!(["", "a.dmg"]), json!([format!("junk\n{h}  x\n{h}  a.dmg\n"), "a.dmg"]), json!([format!("{h}  a.dmg\n{}  a.dmg", "1".repeat(64)), "a.dmg"]),
    ];
    let targets = vec![
        "/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio", "/Applications/CloneBio.app/Contents/MacOS/CloneBio", "/Volumes/CloneBio 1.0/CloneBio.app/Contents/MacOS/CloneBio",
        "/private/var/folders/ab/T/AppTranslocation/X/d/CloneBio.app/Contents/MacOS/CloneBio", "/Users/x/CloneBio/Contents/MacOS/CloneBio", "/CloneBio", "/a/b/c/d/e", "/opt/CloneBio.APP/Contents/MacOS/CloneBio",
        "/Users/x/./Apps/../Applications/CloneBio.app/Contents/MacOS/CloneBio",
    ];
    let Some(js) = node("macupdate", JS, &json!({ "hashes": hashes, "targets": targets })) else { return };
    for (i, hh) in hashes.iter().enumerate() {
        assert_eq!(u::hash_for(hh[0].as_str().unwrap(), hh[1].as_str().unwrap()).as_deref(), js["hashes"][i].as_str(), "hash case {i}");
    }
    for (i, t) in targets.iter().enumerate() { assert_eq!(u::target_bundle(t), js["targets"][i].as_str().unwrap(), "target {t}") }
    assert_eq!(u::SCRIPT, js["script"].as_str().unwrap(), "the helper script is byte for byte the same");
    assert_eq!(u::PREFIX, js["prefix"].as_str().unwrap());
}
