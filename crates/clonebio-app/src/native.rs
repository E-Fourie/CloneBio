//! The desktop half of the application: the operating system's own windows ([`SystemDialogs`], over `rfd` on the Mac and Windows),
//! and [`Native`], which holds what `main:electron/main.js` kept in the main process (the host's file handling, the folder service, the
//! saved arrangement and settings). The views never touch it; the glue in [`crate::glue`] does.
use clonebio_host::{
    app::App as HostApp, conflicts::ConflictsHost, crash::CrashHost, dialogs::{Dialogs, MessageBox, OpenDialog, SaveDialog}, drafts::{DraftHost, TrashFn}, folders::FolderService,
    portable::PathMap, roots::Roots, sidecar::SidecarHost, statefiles::StateFiles, versions::VersionsHost, Dirs, Platform,
};
use clonebio_store::statestore::StateStore;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The system's open, save and message windows. On Linux (not a shipped target) there are none: every question is cancelled.
pub struct SystemDialogs;

fn spawn(cmd: &str, args: &[&str]) -> bool { clonebio_host::fsutil::no_window(std::process::Command::new(cmd).args(args)).spawn().is_ok() }

/// The PowerShell line that sends a file or a folder to the Recycle Bin (a folder needs `DeleteDirectory`, `DeleteFile` refuses it).
pub fn recycle_script(path: &str, is_dir: bool) -> String {
    let call = if is_dir { "DeleteDirectory" } else { "DeleteFile" };
    format!("Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::{call}('{}','OnlyErrorDialogs','SendToRecycleBin')", path.replace('\'', "''"))
}

impl Dialogs for SystemDialogs {
    #[cfg(any(target_os = "macos", windows))]
    fn message_box(&self, b: &MessageBox) -> usize {
        use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
        use clonebio_host::dialogs::BoxKind;
        #[cfg(target_os = "macos")]
        {
            let text = if b.detail.is_empty() { b.message.clone() } else { format!("{}\n\n{}", b.message, b.detail) };
            if let Some(i) = crate::macmenu::alert(matches!(b.kind, BoxKind::Warning), &text, &b.buttons) { return if i < b.buttons.len().max(1) { i } else { b.cancel_id }; }
        }
        let level = match b.kind { BoxKind::Info => MessageLevel::Info, BoxKind::Question => MessageLevel::Info, BoxKind::Warning => MessageLevel::Warning };
        let n = b.buttons.len();
        let buttons = match n {
            0 | 1 => MessageButtons::OkCustom(b.buttons.first().cloned().unwrap_or_else(|| "OK".into())),
            2 => MessageButtons::OkCancelCustom(b.buttons[0].clone(), b.buttons[1].clone()),
            _ => MessageButtons::YesNoCancelCustom(b.buttons[0].clone(), b.buttons[1].clone(), b.buttons[2].clone()),
        };
        let r = MessageDialog::new().set_level(level).set_title("CloneBio").set_description(if b.detail.is_empty() { b.message.clone() } else { format!("{}\n\n{}", b.message, b.detail) }).set_buttons(buttons).show();
        match r {
            MessageDialogResult::Custom(s) => b.buttons.iter().position(|x| *x == s).unwrap_or(b.cancel_id),
            MessageDialogResult::Ok | MessageDialogResult::Yes => 0,
            MessageDialogResult::No => 1,
            _ => b.cancel_id,
        }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    fn message_box(&self, b: &MessageBox) -> usize { b.cancel_id }

    #[cfg(any(target_os = "macos", windows))]
    fn open_dialog(&self, d: &OpenDialog) -> Option<Vec<PathBuf>> {
        let mut f = rfd::FileDialog::new();
        if let Some(t) = &d.title { f = f.set_title(t); }
        // an "All files" entry cannot be shown by the Mac panel (it merges every list into one allowed-types list and `*` matches nothing),
        // so with one present no filter is set at all and everything can be chosen
        if !d.filters.iter().any(|x| x.extensions.iter().any(|e| e == "*")) {
            for x in &d.filters { let e: Vec<&str> = x.extensions.iter().map(|s| s.as_str()).collect(); f = f.add_filter(&x.name, &e); }
        }
        if d.directory { if d.multi { f.pick_folders() } else { f.pick_folder().map(|p| vec![p]) } } else if d.multi { f.pick_files() } else { f.pick_file().map(|p| vec![p]) }
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    fn open_dialog(&self, _: &OpenDialog) -> Option<Vec<PathBuf>> { None }

    #[cfg(any(target_os = "macos", windows))]
    fn save_dialog(&self, d: &SaveDialog) -> Option<PathBuf> {
        let mut f = rfd::FileDialog::new();
        let p = Path::new(&d.default_path);
        if let Some(dir) = p.parent().filter(|x| !x.as_os_str().is_empty()) { f = f.set_directory(dir); }
        if let Some(n) = p.file_name() { f = f.set_file_name(n.to_string_lossy()); }
        for x in &d.filters { let e: Vec<&str> = x.extensions.iter().map(|s| s.as_str()).collect(); f = f.add_filter(&x.name, &e); }
        f.save_file()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    fn save_dialog(&self, _: &SaveDialog) -> Option<PathBuf> { None }

    fn open_external(&self, url: &str) {
        if cfg!(target_os = "macos") { spawn("open", &[url]); } else if cfg!(windows) { spawn("explorer", &[url]); } else { spawn("xdg-open", &[url]); }
    }
    fn show_item_in_folder(&self, p: &Path) {
        let s = p.to_string_lossy().to_string();
        if cfg!(target_os = "macos") { spawn("open", &["-R", &s]); } else if cfg!(windows) { spawn("explorer", &[&format!("/select,{s}")]); } else if let Some(d) = p.parent() { spawn("xdg-open", &[&d.to_string_lossy()]); }
    }
    fn open_path(&self, p: &Path) -> Option<String> {
        let s = p.to_string_lossy().to_string();
        let ok = if cfg!(target_os = "macos") { spawn("open", &[&s]) } else if cfg!(windows) { spawn("explorer", &[&s]) } else { spawn("xdg-open", &[&s]) };
        if ok { None } else { Some("The file could not be opened.".into()) }
    }
    fn trash_item(&self, p: &Path) -> Result<(), String> {
        let s = p.to_string_lossy().replace('"', "\\\"");
        let ok = if cfg!(target_os = "macos") {
            std::process::Command::new("osascript").args(["-e", &format!("tell application \"Finder\" to delete POSIX file \"{s}\"")]).status().map(|x| x.success()).unwrap_or(false)
        } else if cfg!(windows) {
            clonebio_host::fsutil::no_window(std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &recycle_script(&p.to_string_lossy(), p.is_dir())])).status().map(|x| x.success()).unwrap_or(false)
        } else { false };
        if ok { Ok(()) } else { Err("The file could not be moved to the trash.".into()) }
    }
}

type Store = StateStore<StateFiles, Box<dyn FnMut() -> String + Send>, Box<dyn FnMut() -> f64 + Send>>;

/// What the main process held, for this window.
pub struct Native {
    pub platform: Platform,
    pub host: Arc<HostApp>,
    pub dialogs: Arc<dyn Dialogs + Send + Sync>,
    pub folders: Arc<FolderService>,
    pub roots: Roots,
    store: Mutex<Store>,
    /// Unsaved work kept as files, the hidden `.clonebio` folders, the snapshots, sync conflicts and crash reports (see `glue::app_*`).
    pub drafts: Arc<DraftHost>,
    pub sidecar: SidecarHost,
    pub versions: VersionsHost,
    pub conflicts: ConflictsHost,
    pub crash: Arc<CrashHost>,
    /// `CloneBio.portable` beside the exe: where everything is kept (see `portable.rs` of the host).
    pub portable: clonebio_host::portable::State,
    /// What the folder service reported since the last look (`emit`): `(event, payload)`.
    pub events: Arc<Mutex<Vec<(String, Value)>>>,
}

/// `app.getPath('userData')`: `CloneBio` in the usual per-user place.
pub fn system_dirs() -> Dirs {
    // Windows: USERPROFILE is the real home (HOME is only set by Git Bash and the like, and may be a POSIX-style path)
    let home = if cfg!(windows) { std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) } else { std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) }.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let user_data = if cfg!(target_os = "macos") { home.join("Library/Application Support/CloneBio") }
        else if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData").join("Roaming")).join("CloneBio") }
        else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config")).join("CloneBio") };
    Dirs { user_data, documents: home.join("Documents"), home }
}

impl Native {
    /// The real thing for this computer (system dialogs, the usual data folder).
    pub fn system() -> Native {
        // a portable exe with its marker keeps everything beside itself (decided before anything reads the data folder)
        let mut dirs = system_dirs();
        let mut env: std::collections::BTreeMap<String, String> = std::env::vars().collect();
        // the Electron portable launcher set this; the native exe is its own launcher: the folder it sits in decides, and only a
        // `CloneBio.portable` marker there turns portable mode on (`portable::plan`)
        if cfg!(windows) && !env.contains_key("PORTABLE_EXECUTABLE_DIR") {
            if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().into_owned())) { env.insert("PORTABLE_EXECUTABLE_DIR".into(), dir); }
        }
        let state = clonebio_host::portable::apply(&mut dirs, &env);
        let mut p = Platform::system(dirs);
        p.local_offset_min = 0;
        Native::with_portable(p, Arc::new(SystemDialogs), state)
    }

    pub fn new(platform: Platform, dialogs: Arc<dyn Dialogs + Send + Sync>) -> Native { Native::with_portable(platform, dialogs, Default::default()) }

    pub fn with_portable(platform: Platform, dialogs: Arc<dyn Dialogs + Send + Sync>, portable: clonebio_host::portable::State) -> Native {
        let map = if portable.portable { PathMap::new(&portable, &platform.os, None) } else { PathMap::identity() };
        let roots = Roots::for_platform(&platform, map.clone());
        roots.load();
        let events: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let ev = events.clone();
        let device = Arc::new(Mutex::new(String::new()));
        let pf = platform.clone();
        let folders = Arc::new(FolderService::new(&roots, &platform, { let d = device.clone(); move || d.lock().unwrap().clone() }, move |e, v| ev.lock().unwrap().push((e.to_string(), v))));
        let d2 = dialogs.clone();
        let trash: TrashFn = Arc::new(move |p: &Path| d2.trash_item(p));
        let drafts = Arc::new(DraftHost::new(&platform).with_documents(&platform.dirs.documents).with_trash(trash.clone()));
        let host = HostApp::new(&platform, roots.clone(), Some(folders.clone()), drafts.clone(), dialogs.clone(), map.clone());
        host.load_recent();
        let files = StateFiles::new(platform.user_data(), map);
        let (p1, p2) = (pf.clone(), pf);
        let store: Store = StateStore::new(files, Box::new(move || p1.mint_id()), Box::new(move || p2.now_ms()));
        let sidecar = SidecarHost::new(&roots, &platform);
        let versions = VersionsHost::new(&platform);
        let rr = roots.clone();
        let conflicts = ConflictsHost::new(Some(Arc::new(move |p: &Path| rr.allows(p))), trash, Some(host.backup_dir()), host.session.clone());
        let crash = Arc::new(crash_host(&platform, &portable));
        Native { platform, host: Arc::new(host), dialogs, folders, roots, store: Mutex::new(store), drafts, sidecar, versions, conflicts, crash, portable, events }
    }

    /// The saved arrangement and settings (benches, pins, preferences), made fresh when there are none.
    pub fn load_state(&self) -> (Value, Value, Vec<String>) {
        let mut s = self.store.lock().unwrap();
        match s.load() { Ok(l) => (l.device, l.settings, s.take_problems()), Err(e) => (clonebio_store::devicestate::default_device(&mut || self.platform.mint_id()), clonebio_store::devicestate::default_settings(), vec![e]) }
    }
    pub fn save_device(&self, v: Value) -> Result<(), String> { self.store.lock().unwrap().save_device(Some(v)).map(|_| ()) }
    pub fn save_settings(&self, v: Value) -> Result<(), String> { self.store.lock().unwrap().save_settings(Some(v)).map(|_| ()) }
}

static CURRENT: OnceLock<Mutex<Option<Arc<Native>>>> = OnceLock::new();
/// The one `Native` of the running application, for views that need to save (the gel's figure). `None` in tests and screenshots.
pub fn current() -> Option<Arc<Native>> { CURRENT.get_or_init(Default::default).lock().unwrap().clone() }
pub fn set_current(n: Option<Arc<Native>>) { *CURRENT.get_or_init(Default::default).lock().unwrap() = n; }

/// The crash host of this run: reports go to `<app data>/CrashReports`, are written on this computer and are never sent.
fn crash_host(platform: &Platform, portable: &clonebio_host::portable::State) -> CrashHost {
    use clonebio_store::crashreport as cr;
    let base = cr::Query {
        app: Some(cr::App { version: Some(env!("CARGO_PKG_VERSION").into()), packaged: Some(!cfg!(debug_assertions)), portable: Some(portable.portable) }),
        versions: Some(cr::Versions { electron: None, chrome: None, node: None }),
        platform: Some(cr::Platform { os: Some(platform.os.clone()), arch: Some(std::env::consts::ARCH.into()), release: None }),
        scrub: Some(cr::ScrubOpts { app_root: std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_string_lossy().to_string())), home: Some(platform.dirs.home.to_string_lossy().to_string()) }),
        ..Default::default()
    };
    CrashHost::new(&platform.user_data().join("CrashReports"), platform.clock(), base)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recycle_script_picks_file_or_folder_and_doubles_quotes() {
        let f = recycle_script(r"C:\Users\O'Neil\a.gb", false);
        assert!(f.contains("::DeleteFile('C:\\Users\\O''Neil\\a.gb','OnlyErrorDialogs','SendToRecycleBin')"), "{f}");
        assert!(recycle_script(r"C:\x", true).contains("::DeleteDirectory('C:\\x'"));
    }
}
