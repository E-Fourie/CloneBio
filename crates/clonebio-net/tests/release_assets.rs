//! The release workflow (`.github/workflows/release.yml`, `scripts/release_files.py`) names its files so that BOTH updaters find them:
//! the one in installed Electron 1.x copies (JavaScript, only in git history now) and this crate's. The names below are exactly what the
//! release job uploads; the expectations were also checked against the old JavaScript picker (`pickAsset`/`pickSums`/`hashFor` of
//! `electron/updates.js` and `electron/macupdate.js`) when this was written: it chose the same three files.
use clonebio_net::{macupdate, updates};
use serde_json::{json, Value};

const BASE: &str = "https://github.com/E-Fourie/CloneBio/releases/download/v2.0.0/";
const NAMES: [&str; 6] = [
    "CloneBio-2.0.0-mac-universal.dmg",
    "CloneBio-2.0.0-win-x64-setup.exe",
    "CloneBio-2.0.0-win-x64-portable.exe",
    "CloneBio-2.0.0-win-x64.zip",
    "SHA256SUMS.txt",
    "latest.yml",
];

fn assets() -> Value { json!(NAMES.iter().map(|n| json!({ "name": n, "browser_download_url": format!("{BASE}{n}") })).collect::<Vec<_>>()) }

#[test]
fn the_release_files_are_what_the_updater_picks() {
    let a = assets();
    assert_eq!(updates::pick_asset(Some(&a), "darwin", false).as_deref(), Some(&*format!("{BASE}CloneBio-2.0.0-mac-universal.dmg")));
    assert_eq!(updates::pick_asset(Some(&a), "win32", false).as_deref(), Some(&*format!("{BASE}CloneBio-2.0.0-win-x64-setup.exe")));
    assert_eq!(updates::pick_asset(Some(&a), "win32", true).as_deref(), Some(&*format!("{BASE}CloneBio-2.0.0-win-x64-portable.exe")));
    assert_eq!(updates::pick_sums(Some(&a)).as_deref(), Some(&*format!("{BASE}SHA256SUMS.txt")));
    // exactly one .dmg and one non-portable .exe: the first match is the only match
    assert_eq!(NAMES.iter().filter(|n| n.ends_with(".dmg")).count(), 1);
    assert_eq!(NAMES.iter().filter(|n| n.ends_with(".exe") && !n.contains("portable")).count(), 1);
}

#[test]
fn the_checksum_file_lists_the_files_by_exact_name() {
    // the shape `shasum -a 256` and scripts/release_files.py write: "<hash>  <name>"
    let sums = "87428fc522803d31065e7bce3cf03fe475096631e5e07bbd7a0fde60c4cf25c7  CloneBio-2.0.0-mac-universal.dmg\n0263829989b6fd954f72baaf2fc64bc2e2f01d692d4de72986ea808f6e99813f  CloneBio-2.0.0-win-x64-setup.exe\n";
    assert_eq!(macupdate::hash_for(sums, "CloneBio-2.0.0-mac-universal.dmg").as_deref(), Some("87428fc522803d31065e7bce3cf03fe475096631e5e07bbd7a0fde60c4cf25c7"));
    assert_eq!(macupdate::hash_for(sums, "CloneBio-2.0.0-win-x64-setup.exe").as_deref(), Some("0263829989b6fd954f72baaf2fc64bc2e2f01d692d4de72986ea808f6e99813f"));
    assert_eq!(macupdate::hash_for(sums, "CloneBio-2.0.0-mac-arm64.dmg"), None);
    assert_eq!(macupdate::file_name(&format!("{BASE}CloneBio-2.0.0-mac-universal.dmg")), "CloneBio-2.0.0-mac-universal.dmg");
}
