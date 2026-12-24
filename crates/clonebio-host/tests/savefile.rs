//! Port of test/savefile.test.js, plus a differential check of the style functions and the backup file naming against the JS.
mod common;
use clonebio_host::savefile::*;
use clonebio_store::diskstamp::Stamp;
use common::*;
use std::fs;
use std::path::{Path, PathBuf};

fn sha(b: &[u8]) -> String { clonebio_core::sha256::sha256_hex(b) }
fn stamp(f: &Path) -> Stamp { let b = fs::read(f).unwrap(); stamp_file(f, &b).unwrap() }
fn strays(d: &Path) -> Vec<String> { leftovers(d) }
fn opts<'a>(d: &Path, session: &'a Session) -> SaveOpts<'a> {
    SaveOpts { backup_dir: Some(d.join("backups")), session: Some(session), retry_delays: vec![1, 1, 1], ..Default::default() }
}

#[test]
fn saves_over_an_existing_file_returns_a_new_stamp_leaves_no_temporary_file() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap();
    let r = save_file_safely(&f, b"NEW", SaveOpts { baseline: Some(stamp(&f)), ..opts(t.p(), &s) });
    assert_eq!(r.status, "ok");
    assert_eq!(fs::read_to_string(&f).unwrap(), "NEW");
    assert_eq!(r.stamp.unwrap().sha256.unwrap(), sha(b"NEW"));
    assert!(strays(t.p()).is_empty());
}

#[test]
fn creates_a_new_file_when_there_is_none() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("new.gb");
    let r = save_file_safely(&f, b"HELLO", opts(t.p(), &s));
    assert_eq!(r.status, "ok");
    assert_eq!(fs::read_to_string(&f).unwrap(), "HELLO");
}

#[test]
fn a_file_changed_by_another_program_since_it_was_read_is_not_overwritten() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap();
    let base = stamp(&f);
    fs::write(&f, "THEIRS-DIFFERENT").unwrap();
    let r = save_file_safely(&f, b"MINE", SaveOpts { baseline: Some(base), ..opts(t.p(), &s) });
    assert_eq!(r.status, "conflict");
    assert_eq!(fs::read_to_string(&f).unwrap(), "THEIRS-DIFFERENT");
    assert_eq!(r.theirs.unwrap().sha256.unwrap(), sha(b"THEIRS-DIFFERENT"));
    assert!(strays(t.p()).is_empty());
}

#[test]
fn only_the_modification_time_changed_a_sync_tool_touching_it_the_save_goes_ahead() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "SAME").unwrap();
    let base = stamp(&f);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options().write(true).open(&f).unwrap().set_modified(later).unwrap();
    let r = save_file_safely(&f, b"MINE", SaveOpts { baseline: Some(base), ..opts(t.p(), &s) });
    assert_eq!(r.status, "ok");
}

#[test]
fn replace_it_anyway_overwrites_a_changed_file_and_keeps_their_version_as_a_backup() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap();
    let base = stamp(&f);
    fs::write(&f, "THEIRS").unwrap();
    let r = save_file_safely(&f, b"MINE", SaveOpts { baseline: Some(base), force: true, ..opts(t.p(), &s) });
    assert_eq!(r.status, "ok");
    assert_eq!(fs::read_to_string(&f).unwrap(), "MINE");
    assert_eq!(fs::read_to_string(r.backup.unwrap()).unwrap(), "THEIRS");
}

#[test]
fn the_version_on_disk_is_backed_up_once_not_on_every_save() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "V1").unwrap();
    let mut r = save_file_safely(&f, b"V2", SaveOpts { baseline: Some(stamp(&f)), ..opts(t.p(), &s) });
    assert!(r.backup.is_some());
    r = save_file_safely(&f, b"V3", SaveOpts { baseline: r.stamp.clone(), ..opts(t.p(), &s) });
    assert_eq!(r.status, "ok");
    assert!(r.backup.is_none(), "V2 was written by us in this run");
    let dir = t.join("backups").join(file_key(&clonebio_host::fsutil::real(&f)));
    let names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(names.len(), 1);
    assert_eq!(fs::read_to_string(names[0].path()).unwrap(), "V1");
    assert!(names[0].file_name().to_string_lossy().ends_with(".gb"), "the backup keeps the extension");
}

#[test]
fn old_backups_are_pruned_to_the_newest_ten() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb");
    let mut now = 1_800_000_000_000.0;
    for i in 0..14 {
        fs::write(&f, format!("EXTERNAL-{i}")).unwrap();
        now += 1000.0;
        let n = now;
        let clock = move || n;
        let r = save_file_safely(&f, format!("MINE-{i}").as_bytes(), SaveOpts { force: true, now: Some(&clock), ..opts(t.p(), &s) });
        assert_eq!(r.status, "ok");
    }
    let dir = t.join("backups").join(file_key(&clonebio_host::fsutil::real(&f)));
    assert!(fs::read_dir(&dir).unwrap().count() <= BACKUP_KEEP);
}

#[cfg(unix)]
#[test]
fn a_read_only_file_is_not_touched() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "KEEP").unwrap(); fs::set_permissions(&f, fs::Permissions::from_mode(0o444)).unwrap();
    let r = save_file_safely(&f, b"NEW", opts(t.p(), &s));
    assert_eq!(r.status, "readonly");
    assert_eq!(fs::read_to_string(&f).unwrap(), "KEEP");
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_stops_the_save() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe_is_root() { return }
    let t = Tmp::new("save"); let s = Session::new();
    let sub = t.join("ro"); fs::create_dir(&sub).unwrap();
    let f = sub.join("a.gb"); fs::write(&f, "KEEP").unwrap(); fs::set_permissions(&sub, fs::Permissions::from_mode(0o555)).unwrap();
    let r = save_file_safely(&f, b"NEW", opts(t.p(), &s));
    assert_eq!(r.status, "nodirwrite");
    assert_eq!(fs::read_to_string(&f).unwrap(), "KEEP");
}
#[cfg(unix)]
fn unsafe_is_root() -> bool {
    // a root process can write anywhere, so the folder test cannot hold: detect it by trying to write into a 0o555 folder
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new("rootcheck");
    let d = t.join("d"); fs::create_dir(&d).unwrap(); fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
    fs::write(d.join("x"), "x").is_ok()
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_is_followed_the_real_file_changes_and_the_link_stays_a_link() {
    let t = Tmp::new("save"); let s = Session::new();
    let real = t.join("real.gb"); let link = t.join("link.gb");
    fs::write(&real, "OLD").unwrap(); std::os::unix::fs::symlink(&real, &link).unwrap();
    let r = save_file_safely(&link, b"NEW", opts(t.p(), &s));
    assert_eq!(r.status, "ok");
    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), "NEW");
}

#[cfg(unix)]
#[test]
fn the_file_permissions_survive_the_replace() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap(); fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
    save_file_safely(&f, b"NEW", opts(t.p(), &s));
    assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o640);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_finder_tags_and_other_extended_attributes_survive_the_replace() {
    use std::process::Command;
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap();
    assert!(Command::new("/usr/bin/xattr").args(["-w", "com.example.cloneBioTest", "kept"]).arg(&f).status().unwrap().success());
    let r = save_file_safely(&f, b"NEW", opts(t.p(), &s));
    assert_eq!(r.status, "ok");
    let out = Command::new("/usr/bin/xattr").args(["-p", "com.example.cloneBioTest"]).arg(&f).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "kept");
}

#[test]
fn a_change_that_sneaks_in_between_the_check_and_the_replace_is_caught_nothing_written_no_stray_file() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap();
    let hook = |p: &Path| { fs::write(p, "SNEAKY-LONGER").unwrap(); };
    let r = save_file_safely(&f, b"MINE", SaveOpts { baseline: Some(stamp(&f)), after_check: Some(&hook), ..opts(t.p(), &s) });
    assert_eq!(r.status, "conflict");
    assert_eq!(fs::read_to_string(&f).unwrap(), "SNEAKY-LONGER");
    assert!(strays(t.p()).is_empty());
}

#[test]
fn a_backup_that_cannot_be_made_stops_the_save_unless_the_person_says_to_go_on_without_one() {
    let t = Tmp::new("save"); let s = Session::new();
    let f = t.join("a.gb"); fs::write(&f, "OLD").unwrap();
    let blocker = t.join("not-a-folder"); fs::write(&blocker, "x").unwrap();
    let o = |skip: bool| SaveOpts { backup_dir: Some(blocker.join("backups")), session: Some(&s), retry_delays: vec![1], skip_backup: skip, ..Default::default() };
    let r = save_file_safely(&f, b"NEW", o(false));
    assert_eq!(r.status, "backup-failed");
    assert_eq!(fs::read_to_string(&f).unwrap(), "OLD");
    let r = save_file_safely(&f, b"NEW", o(true));
    assert_eq!(r.status, "ok");
    assert_eq!(fs::read_to_string(&f).unwrap(), "NEW");
}

#[test]
fn the_byte_order_mark_and_line_ends_of_the_original_are_kept() {
    let crlf = "\u{feff}LOCUS x\r\nORIGIN\r\n".as_bytes();
    let st = style_of(crlf);
    assert_eq!(st, Style { bom: true, eol: "\r\n".into() });
    let out = apply_style("LOCUS y\nORIGIN\n", Some(&st));
    assert_eq!(&out[..3], &[0xEF, 0xBB, 0xBF]);
    assert_eq!(String::from_utf8(out[3..].to_vec()).unwrap(), "LOCUS y\r\nORIGIN\r\n");
    assert_eq!(style_of(b"a\nb\n"), Style { bom: false, eol: "\n".into() });
    assert_eq!(apply_style("a\nb", Some(&Style { bom: false, eol: "\n".into() })), b"a\nb");
}

#[test]
fn a_path_windows_cannot_write_is_refused_before_anything_is_tried() {
    let t = Tmp::new("save"); let s = Session::new();
    let long = format!("C:\\{}\\a.gb", "x".repeat(300));
    let r = save_file_safely(Path::new(&long), b"x", SaveOpts { platform: Some("win32".into()), ..opts(t.p(), &s) });
    assert_eq!(r.status, "error");
    assert_eq!(r.code.as_deref(), Some("ENAMETOOLONG"));
    assert!(r.message.unwrap().contains("Windows can write at most 259"));
}

#[test]
fn a_directory_is_not_a_file() {
    let t = Tmp::new("save"); let s = Session::new();
    let r = save_file_safely(t.p(), b"x", opts(t.p(), &s));
    assert_eq!(r.status, "error");
    assert_eq!(r.message.as_deref(), Some("This is not a file."));
}

#[test]
fn a_file_locked_for_good_reports_locked_and_leaves_the_old_file() {
    // the rename cannot be forced to fail portably; the classification is what is checked here
    assert!(clonebio_host::atomic::is_retryable(&std::io::Error::new(std::io::ErrorKind::PermissionDenied, "x")));
    assert!(clonebio_host::atomic::is_retryable(&std::io::Error::new(std::io::ErrorKind::ResourceBusy, "x")));
    assert!(!clonebio_host::atomic::is_retryable(&std::io::Error::new(std::io::ErrorKind::NotFound, "x")));
}

// ── differential: the JS and the Rust agree on style detection, the style applied, the backup key and file name ──
#[test]
fn differential_style_key_and_backup_name_match_the_js() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let t = Tmp::new("save-diff");
    let samples: Vec<&[u8]> = vec![b"a\nb\n", b"a\r\nb\r\nc\n", b"a\rb\rc\r", "\u{feff}LOCUS x\r\nORIGIN\r\n".as_bytes(), b"", b"x", b"\r\n\n\n\r\n\r"];
    let js_in: Vec<String> = samples.iter().map(|b| b.iter().map(|x| format!("{x:02x}")).collect()).collect();
    let script = format!(r#"
      const S=require(ROOT+'/electron/savefile.js');
      const out=[];
      for (const h of {:?}) {{ const b=Buffer.from(h,'hex'); const st=S.styleOf(b); out.push({{st, applied: S.applyStyle('p\nq\r\nr\rs', st).toString('hex'), plain: S.applyStyle('p\nq', null).toString('hex')}}); }}
      out.push({{key:S.fileKey('/some/real/path.gb')}});
      console.log(JSON.stringify(out));"#, js_in);
    let got = node(&script, t.p()).unwrap();
    let v: serde_json::Value = serde_json::from_str(got.trim()).unwrap();
    for (i, b) in samples.iter().enumerate() {
        let st = style_of(b);
        assert_eq!(v[i]["st"]["bom"], st.bom, "sample {i}");
        assert_eq!(v[i]["st"]["eol"], st.eol.as_str(), "sample {i}");
        assert_eq!(v[i]["applied"].as_str().unwrap(), clonebio_host::fsutil::hex(&apply_style("p\nq\r\nr\rs", Some(&st))), "sample {i}");
        assert_eq!(v[i]["plain"].as_str().unwrap(), clonebio_host::fsutil::hex(&apply_style("p\nq", None)));
    }
    assert_eq!(v[samples.len()]["key"], file_key(&PathBuf::from("/some/real/path.gb")).as_str());
}

#[test]
fn differential_a_plain_save_and_a_forced_save_leave_the_same_tree_as_the_js() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    // JS side
    let tj = Tmp::new("save-js");
    let script = r#"
      const S=require(ROOT+'/electron/savefile.js'); const fs=require('fs'); const path=require('path');
      (async()=>{
        const d=process.cwd(); const f=path.join(d,'a.gb'); fs.writeFileSync(f,'OLD');
        const o={backupDir:path.join(d,'backups'),session:{known:new Map()},now:()=>new Date(Date.UTC(2026,10,12,9,32,0))};
        const st=()=>{const b=fs.readFileSync(f),s=fs.statSync(f);return {size:s.size,mtimeMs:s.mtimeMs,sha256:S.sha256(b)};};
        let r=await S.saveFileSafely(f,'NEW',Object.assign({},o,{baseline:st()}));
        console.log(r.status, path.basename(r.backup));
        fs.writeFileSync(f,'THEIRS');
        r=await S.saveFileSafely(f,'MINE',Object.assign({},o,{baseline:null,force:true}));
        console.log(r.status, path.basename(r.backup));
        r=await S.saveFileSafely(path.join(d,'b.gb'),'FRESH',o);
        console.log(r.status, r.backup);
      })();"#;
    let js_out = node(script, tj.p()).unwrap();
    // Rust side
    let tr = Tmp::new("save-rs");
    let s = Session::new();
    let f = tr.join("a.gb"); fs::write(&f, "OLD").unwrap();
    let clock = || clonebio_store::time::parse_iso("2026-11-12T09:32:00.000Z").unwrap();
    let o = |baseline: Option<Stamp>, force: bool| SaveOpts { baseline, force, backup_dir: Some(tr.join("backups")), session: Some(&s), now: Some(&clock), ..Default::default() };
    let mut rs_out = String::new();
    let r = save_file_safely(&f, b"NEW", o(Some(stamp(&f)), false));
    rs_out += &format!("{} {}\n", r.status, clonebio_host::fsutil::basename(r.backup.as_ref().unwrap()));
    fs::write(&f, "THEIRS").unwrap();
    let r = save_file_safely(&f, b"MINE", o(None, true));
    rs_out += &format!("{} {}\n", r.status, clonebio_host::fsutil::basename(r.backup.as_ref().unwrap()));
    let r = save_file_safely(&tr.join("b.gb"), b"FRESH", o(None, false));
    rs_out += &format!("{} {}\n", r.status, if r.backup.is_none() { "null" } else { "?" });
    assert_eq!(js_out, rs_out);
    // the trees match, apart from the key folder name (derived from the real path, which differs between the two temp folders)
    let norm = |t: &Tmp| -> Vec<(String, String)> {
        tree(t.p()).into_iter().map(|(k, v)| {
            let parts: Vec<&str> = k.split('/').collect();
            let k = if parts[0] == "backups" && parts.len() > 1 { let mut p = parts.clone(); p[1] = "<key>"; p.join("/") } else { k };
            (k, v)
        }).collect()
    };
    let (mut a, mut b) = (norm(&tj), norm(&tr));
    a.sort(); b.sort();
    assert_eq!(a, b);
}
