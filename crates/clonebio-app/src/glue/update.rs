//! Installing an update (`update:install` of `main.js`): on the Mac the release's .dmg replaces the app (`macupdate`), on an installed Windows
//! copy the release's setup file is verified and run, and everywhere else (portable exe, a copy that is not packaged, Linux) the release page
//! opens. A failure is said, with the page as the way out.
use super::{native, Cmd};
use crate::state::AppCtx;
use clonebio_net::{macupdate, transport::UreqTransport, updates::{self, Action, Check}};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};

#[derive(Default)]
pub struct Install { pub busy: bool, pub result: Arc<Mutex<Option<Result<(), String>>>>, pub quit: Arc<AtomicBool> }

/// A build that was installed (a Mac app bundle, a Windows install) rather than run from a build folder.
pub fn packaged() -> bool {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    !exe.contains("/target/debug/") && !exe.contains("/target/release/") || exe.contains(".app/Contents/MacOS")
}

/// A Windows exe that is not an installed copy (the installer puts `Uninstall CloneBio.exe` beside it) is the portable download: it never
/// runs the setup file, it opens the release page. A copy with the `CloneBio.portable` marker is portable too.
pub fn portable(app: &AppCtx) -> bool {
    native(app).is_some_and(|n| n.portable.portable) || (cfg!(windows) && !installed_copy())
}

fn installed_copy() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("Uninstall CloneBio.exe").is_file())).unwrap_or(false)
}

/// What the button of an available update does here.
pub fn action(app: &AppCtx, c: &Check) -> Action {
    let Some(n) = native(app) else { return Action::OpenReleasePage };
    match c { Check::Available { download, sums, .. } => updates::plan(&n.platform.os, portable(app), packaged(), download.is_some(), sums.is_some()), _ => Action::OpenReleasePage }
}

/// "Update now": downloads, checks against the release's checksum list, and installs, off the window's thread.
pub fn start(app: &mut AppCtx, c: &Check) {
    let (Some(n), Check::Available { download: Some(d), sums: Some(s), version, .. }) = (native(app), c) else { return };
    if app.glue.x.install.busy { app.toast("An update is already being installed."); return }
    app.glue.x.install.busy = true;
    app.toast(format!("Downloading CloneBio {version}…"));
    let (res, quit) = (app.glue.x.install.result.clone(), app.glue.x.install.quit.clone());
    let info = macupdate::Info { download: d.clone(), sums: s.clone() };
    let os = n.platform.os.clone();
    let tmp = std::env::temp_dir();
    std::thread::spawn(move || {
        let t = UreqTransport::new();
        let r: Result<(), String> = if os == "darwin" {
            let q = quit.clone();
            let host = macupdate::StdHost { on_quit: Box::new(move || q.store(true, Ordering::SeqCst)) };
            let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            macupdate::install(&info, &macupdate::Env { exe, pid: std::process::id(), tmp, noopen: false, transport: &t, host: &host }).map(|_| ())
        } else {
            macupdate::stage(&info, &tmp, &t).and_then(|st| std::process::Command::new(&st.file).spawn().map(|_| quit.store(true, Ordering::SeqCst)).map_err(|e| e.to_string()))
        };
        *res.lock().unwrap() = Some(r);
    });
}

/// Once a frame: a finished install quits (so the helper can replace the app) or says what went wrong.
pub fn tick(app: &mut AppCtx) {
    let done = app.glue.x.install.result.lock().unwrap().take();
    if let Some(r) = done {
        app.glue.x.install.busy = false;
        if let Err(e) = r { app.toast(format!("The update could not be installed: {e}")); app.glue.update.note = Some("The update could not be installed. Open the release page to get it yourself.".into()); }
    }
    if app.glue.x.install.quit.swap(false, Ordering::SeqCst) { app.glue.queue.push(Cmd::Quit); }
}
