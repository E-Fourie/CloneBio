//! Port of main:test/atomic.test.js.
mod common;
use clonebio_host::atomic::*;
use common::*;
use std::io;
use std::path::Path;

#[test]
fn writes_a_new_file_and_replaces_an_existing_one_leaving_no_temporary_file() {
    let t = Tmp::new("atomic");
    let file = t.join("recent.json");
    write_file_atomic(&file, b"[\"a\"]").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "[\"a\"]");
    write_file_atomic(&file, b"[\"b\",\"c\"]").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "[\"b\",\"c\"]");
    assert!(leftovers(t.p()).is_empty());
}

#[test]
fn when_the_final_step_fails_the_old_file_is_untouched_and_the_temporary_file_is_removed() {
    let t = Tmp::new("atomic");
    let file = t.join("theme.json");
    std::fs::write(&file, "OLD").unwrap();
    let mut failing = |_: &Path, _: &Path| -> io::Result<()> { Err(io::Error::new(io::ErrorKind::CrossesDevices, "nope")) };
    let e = write_file_atomic_with(&file, b"NEW", AtomicOpts { rename: Some(&mut failing), ..Default::default() }).unwrap_err();
    assert!(e.to_string().contains("nope"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "OLD");
    assert!(leftovers(t.p()).is_empty());
}

#[test]
fn a_file_held_by_another_program_for_a_moment_is_retried_and_then_written() {
    let t = Tmp::new("atomic");
    let file = t.join("recent.json");
    let mut fails = 3;
    let mut waits: Vec<u64> = vec![];
    let mut locked = |a: &Path, b: &Path| -> io::Result<()> {
        if fails > 0 { fails -= 1; return Err(io::Error::new(io::ErrorKind::ResourceBusy, "busy")) }
        std::fs::rename(a, b)
    };
    let mut wait = |ms: u64| waits.push(ms);
    write_file_atomic_with(&file, b"DONE", AtomicOpts { rename: Some(&mut locked), wait: Some(&mut wait), ..Default::default() }).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "DONE");
    assert_eq!(waits, vec![200, 400, 600], "the wait grows with each attempt, as in the JS");
    assert!(leftovers(t.p()).is_empty());
}

#[test]
fn a_file_that_stays_locked_gives_up_after_the_retries_with_the_old_file_intact() {
    let t = Tmp::new("atomic");
    let file = t.join("recent.json");
    std::fs::write(&file, "OLD").unwrap();
    let mut locked = |_: &Path, _: &Path| -> io::Result<()> { Err(io::Error::new(io::ErrorKind::PermissionDenied, "locked")) };
    let mut count = 0;
    let mut wait = |_: u64| count += 1;
    let e = write_file_atomic_with(&file, b"NEW", AtomicOpts { retries: 2, rename: Some(&mut locked), wait: Some(&mut wait), ..Default::default() }).unwrap_err();
    assert!(e.to_string().contains("locked"));
    assert_eq!(count, 2);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "OLD");
    assert!(leftovers(t.p()).is_empty());
}

#[test]
fn an_error_that_is_not_a_lock_is_not_retried() {
    let t = Tmp::new("atomic");
    let file = t.join("x.json");
    let mut tries = 0;
    let mut other = |_: &Path, _: &Path| -> io::Result<()> { tries += 1; Err(io::Error::other("disk full")) };
    assert!(write_file_atomic_with(&file, b"N", AtomicOpts { rename: Some(&mut other), ..Default::default() }).is_err());
    assert_eq!(tries, 1);
}

/// The child half of the kill test: writes the same file again and again until it is killed.
#[test]
fn kill_child_writer() {
    let Ok(file) = std::env::var("CB_ATOMIC_CHILD") else { return };
    let new = format!("{{\"v\":\"new\",\"pad\":\"{}\"}}", "y".repeat(200000));
    println!("go");
    loop { write_file_atomic(Path::new(&file), new.as_bytes()).unwrap(); }
}

#[test]
fn a_kill_at_any_instant_during_a_write_leaves_the_old_or_the_new_complete_file() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let t = Tmp::new("atomic-kill");
    let file = t.join("device-state.json");
    let old = format!("{{\"v\":\"old\",\"pad\":\"{}\"}}", "x".repeat(200000));
    let new = format!("{{\"v\":\"new\",\"pad\":\"{}\"}}", "y".repeat(200000));
    std::fs::write(&file, &old).unwrap();
    let me = std::env::current_exe().unwrap();
    for i in 0..12u64 {
        let mut child = Command::new(&me).args(["kill_child_writer", "--exact", "--nocapture", "--test-threads=1"]).env("CB_ATOMIC_CHILD", &file).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        // the harness prints "test name ... " first, so the marker ends the line
        while !line.trim().ends_with("go") { line.clear(); if out.read_line(&mut line).unwrap() == 0 { break } }
        std::thread::sleep(std::time::Duration::from_millis(5 + i * 7));
        let _ = child.kill();
        let _ = child.wait();
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(now == old || now == new, "the file is whole after a kill (round {i})");
        serde_json::from_str::<serde_json::Value>(&now).unwrap();
    }
    for e in std::fs::read_dir(t.p()).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        assert!(n == "device-state.json" || n.ends_with(".tmp"), "{n}");
    }
}
