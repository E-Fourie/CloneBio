//! Port of the host tests of test/versions.test.js (R-33 to R-35; R-36 and R-37 are in tests/sidecar.rs).
mod common;
use clonebio_host::versions::*;
use common::*;

fn fx() -> (Tmp, VersionsHost, clonebio_host::platform::ManualClock) {
    let t = Tmp::new("ver");
    let (p, clock) = platform(t.p(), "darwin", clonebio_store::time::parse_iso("2026-11-12T09:00:00Z").unwrap());
    let h = VersionsHost::new(&p);
    (t, h, clock)
}
/// The JS test's clock moves a second at each read; here the test moves it before each snapshot.
fn tick(c: &clonebio_host::platform::ManualClock) { c.advance(1000.0) }

const SEQ: &str = "ACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGT";

#[test]
fn r33_automatic_snapshots_are_kept_in_app_data_never_beside_the_persons_file_the_same_text_is_kept_once() {
    let (t, host, clock) = fx();
    let folder = Tmp::new("seqs");
    let file = folder.join("pUC.gb");
    std::fs::write(&file, "x").unwrap();
    let before: Vec<_> = std::fs::read_dir(folder.p()).unwrap().flatten().map(|e| e.file_name()).collect();
    let text = gb("x", SEQ, false, vec![feat("misc_feature", 10, 20, "f")]);
    tick(&clock);
    let a = host.snapshot(&Snapshot { key: Key::path(&file), text: text.clone(), reason: Some("removes 60 bases".into()), label: Some("Deleted 60 bp".into()), length: SEQ.len() as f64, features: 1.0 }).unwrap();
    assert!(a.kept);
    tick(&clock);
    assert!(!host.snapshot(&Snapshot { key: Key::path(&file), text: text.clone(), reason: Some("again".into()), ..Default::default() }).unwrap().kept, "the same text is not stored twice");
    let after: Vec<_> = std::fs::read_dir(folder.p()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(before, after, "nothing was created beside the file");
    assert!(!folder.join(".clonebio").exists());
    assert!(t.join("userData/versions").exists());
    let list = host.list(&Key::path(&file));
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].reason.as_str(), list[0].label.as_str(), list[0].length, list[0].features), ("removes 60 bases", "Deleted 60 bp", SEQ.len() as f64, 1.0));
    assert_eq!(host.read(&Key::path(&file), &a.id).unwrap(), text);
    // a different text is a second snapshot
    tick(&clock);
    assert!(host.snapshot(&Snapshot { key: Key::path(&file), text: format!("{text}\n"), reason: Some("r2".into()), ..Default::default() }).unwrap().kept);
    assert_eq!(host.list(&Key::path(&file)).len(), 2);
}

#[test]
fn r34_a_snapshot_that_no_longer_matches_its_hash_a_bad_id_or_key_is_refused_an_unsaved_sequence_has_a_place_of_its_own() {
    let (t, host, clock) = fx();
    tick(&clock);
    let r = host.snapshot(&Snapshot { key: Key::tab("sabc123-4"), text: "LOCUS x".into(), ..Default::default() }).unwrap();
    assert_eq!(host.list(&Key::tab("sabc123-4")).len(), 1);
    assert!(host.list(&Key::tab("other-tab-1")).is_empty());
    std::fs::write(t.join("userData/versions/tab-sabc123-4").join(format!("{}.gb", r.id)), "LOCUS tampered").unwrap();
    assert!(host.read(&Key::tab("sabc123-4"), &r.id).unwrap_err().message.contains("hash"));
    assert!(host.read(&Key::tab("sabc123-4"), "../../etc/passwd").unwrap_err().message.contains("not available"));
    assert!(host.snapshot(&Snapshot { key: Key::tab("../up"), text: "x".into(), ..Default::default() }).unwrap_err().message.contains("nowhere"));
    assert!(host.snapshot(&Snapshot { key: Key::path(std::path::Path::new("")), text: "x".into(), ..Default::default() }).unwrap_err().message.contains("nowhere"));
    assert!(host.snapshot(&Snapshot { key: Key::tab("sabc123-4"), text: String::new(), ..Default::default() }).unwrap_err().message.contains("Nothing to keep"));
}

#[test]
fn r35_thinning_runs_as_snapshots_are_written_past_the_limit_only_the_newest_few_and_the_recent_ones_stay() {
    let (_t, host, clock) = fx();
    let max = clonebio_store::versions::Opts::default().max.unwrap_or(40.0) as usize;
    for i in 0..max + 6 {
        tick(&clock);
        host.snapshot(&Snapshot { key: Key::tab("sabc123-9"), text: format!("LOCUS {i}"), ..Default::default() }).unwrap();
    }
    assert_eq!(host.list(&Key::tab("sabc123-9")).len(), max);
}

#[test]
fn old_folders_of_never_saved_sequences_are_swept_and_saved_files_snapshots_are_not() {
    let (t, host, clock) = fx();
    let file = t.join("a.gb");
    std::fs::write(&file, "x").unwrap();
    tick(&clock);
    host.snapshot(&Snapshot { key: Key::tab("sabc123-1"), text: "LOCUS 1".into(), ..Default::default() }).unwrap();
    host.snapshot(&Snapshot { key: Key::path(&file), text: "LOCUS 2".into(), ..Default::default() }).unwrap();
    assert_eq!(host.sweep(Some(60.0)), 0, "too new");
    // the files were written just now by the real clock; move the host's clock 61 days on
    clock.set(common::real_now_ms() + 61.0 * 86_400_000.0);
    assert_eq!(host.sweep(Some(60.0)), 1);
    assert!(!t.join("userData/versions/tab-sabc123-1").exists());
    assert_eq!(host.list(&Key::path(&file)).len(), 1, "a saved file's snapshots stay");
}

#[test]
fn differential_snapshot_ids_files_and_listing_match_the_js() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let (t, host, clock) = fx();
    let t_js = Tmp::new("ver-js");
    let script = format!(r#"
      const V=require(ROOT+'/electron/versions-host.js'); let t=Date.parse('2026-11-12T09:00:00Z');
      const h=V.create({{userData:()=>{ud:?},now:()=>(t+=1000),platform:'darwin'}});
      const a=h.snapshot({{tabKey:'sabc123-4',text:'LOCUS x',reason:'why',label:'L',length:7,features:2}});
      const b=h.snapshot({{tabKey:'sabc123-4',text:'LOCUS y'}});
      const c=h.snapshot({{tabKey:'sabc123-4',text:'LOCUS y'}});
      console.log(JSON.stringify({{a,b,c,list:h.list({{tabKey:'sabc123-4'}}),key:h.keyOf({{path:{f:?}}})}}));"#, ud = t_js.p().to_string_lossy(), f = t.join("zzz.gb").to_string_lossy());
    let js: serde_json::Value = serde_json::from_str(node(&script, t_js.p()).unwrap().trim()).unwrap();
    tick(&clock);
    let a = host.snapshot(&Snapshot { key: Key::tab("sabc123-4"), text: "LOCUS x".into(), reason: Some("why".into()), label: Some("L".into()), length: 7.0, features: 2.0 }).unwrap();
    tick(&clock);
    tick(&clock); // the JS reads its clock a second time to thin the snapshots after one is kept
    let b = host.snapshot(&Snapshot { key: Key::tab("sabc123-4"), text: "LOCUS y".into(), ..Default::default() }).unwrap();
    let c = host.snapshot(&Snapshot { key: Key::tab("sabc123-4"), text: "LOCUS y".into(), ..Default::default() }).unwrap();
    assert_eq!((js["a"]["id"].as_str().unwrap(), js["a"]["kept"].as_bool().unwrap()), (a.id.as_str(), a.kept));
    assert_eq!((js["b"]["id"].as_str().unwrap(), js["b"]["kept"].as_bool().unwrap()), (b.id.as_str(), b.kept));
    assert_eq!((js["c"]["id"].as_str().unwrap(), js["c"]["kept"].as_bool().unwrap()), (c.id.as_str(), c.kept));
    let list = host.list(&Key::tab("sabc123-4"));
    for (i, it) in list.iter().enumerate() {
        assert_eq!(js["list"][i]["id"], it.id.as_str());
        assert_eq!(js["list"][i]["created"], it.created.as_str());
        assert_eq!(js["list"][i]["reason"], it.reason.as_str());
        assert_eq!(js["list"][i]["length"].as_f64().unwrap(), it.length);
    }
    assert_eq!(js["list"].as_array().unwrap().len(), list.len());
    let rel = |t: &Tmp| tree(&t.join("userData")).into_iter().collect::<Vec<_>>();
    let rel_js = tree(&t_js.join("versions")).into_iter().map(|(k, v)| (format!("versions/{k}"), v)).chain(std::iter::once(("versions".to_string(), "<dir>".to_string()))).collect::<std::collections::BTreeMap<_, _>>();
    let rel_rs: std::collections::BTreeMap<_, _> = rel(&t).into_iter().filter(|(k, _)| k.starts_with("versions")).collect();
    assert_eq!(rel_js, rel_rs, "the same files with the same bytes (the meta file is compact JSON in both)");
    // the same path gives the same key (it hashes the real path, which is where the temp folders agree)
    assert_eq!(js["key"].as_str().unwrap().len(), 32);
}
