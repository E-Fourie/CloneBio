//! What `main:electron/main.js` asks of the operating system's own windows, as a trait the window crate implements: message boxes, the
//! open and save dialogs, "open in the web browser", "show in the folder", "open with the system's viewer" and the trash.
//! The host code only calls these; it never draws anything. [`ScriptedDialogs`] answers from a list, for tests.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKind { Info, Question, Warning }

/// `dialog.showMessageBox` (always `noLink`).
#[derive(Debug, Clone)]
pub struct MessageBox {
    pub kind: BoxKind,
    pub message: String,
    pub detail: String,
    pub buttons: Vec<String>,
    pub default_id: usize,
    pub cancel_id: usize,
}
impl MessageBox {
    /// The shape the JS `ask` helpers use: a question with buttons, default the second, cancel the first.
    pub fn ask(kind: BoxKind, message: &str, detail: &str, buttons: &[&str]) -> Self {
        MessageBox { kind, message: message.into(), detail: detail.into(), buttons: buttons.iter().map(|s| s.to_string()).collect(), default_id: 1.min(buttons.len().saturating_sub(1)), cancel_id: 0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileFilter { pub name: String, pub extensions: Vec<String> }

#[derive(Debug, Clone, Default)]
pub struct OpenDialog { pub title: Option<String>, pub directory: bool, pub multi: bool, pub filters: Vec<FileFilter> }

#[derive(Debug, Clone, Default)]
pub struct SaveDialog { pub default_path: String, pub filters: Vec<FileFilter> }

pub trait Dialogs {
    /// The index of the button pressed.
    fn message_box(&self, b: &MessageBox) -> usize;
    /// `None` when cancelled.
    fn open_dialog(&self, d: &OpenDialog) -> Option<Vec<PathBuf>>;
    fn save_dialog(&self, d: &SaveDialog) -> Option<PathBuf>;
    /// `shell.openExternal`. Only called for addresses that [`crate::links`] allowed.
    fn open_external(&self, url: &str);
    /// `shell.showItemInFolder`.
    fn show_item_in_folder(&self, p: &Path);
    /// `shell.openPath`: `None` when it opened, or the system's message.
    fn open_path(&self, p: &Path) -> Option<String>;
    /// `shell.trashItem`.
    fn trash_item(&self, p: &Path) -> Result<(), String>;
}

/// What a [`ScriptedDialogs`] was asked, for assertions.
#[derive(Debug, Clone)]
pub enum Asked { MessageBox(MessageBox), Open(OpenDialog), Save(SaveDialog), External(String), ShowInFolder(PathBuf), OpenPath(PathBuf), Trash(PathBuf) }

/// Answers from queues; the trash really removes the file (as a stand-in for the system's trash) unless `trash_keeps` is set.
#[derive(Default)]
pub struct ScriptedDialogs {
    pub boxes: Mutex<VecDeque<usize>>,
    pub opens: Mutex<VecDeque<Option<Vec<PathBuf>>>>,
    pub saves: Mutex<VecDeque<Option<PathBuf>>>,
    pub log: Mutex<Vec<Asked>>,
    /// Where trashed files go instead of being deleted (so a test can see they were kept).
    pub trash_dir: Mutex<Option<PathBuf>>,
}
impl ScriptedDialogs {
    pub fn new() -> Self { Self::default() }
    pub fn answer_boxes(&self, v: &[usize]) { self.boxes.lock().unwrap().extend(v.iter().copied()) }
    pub fn asked(&self) -> Vec<Asked> { self.log.lock().unwrap().clone() }
}
impl Dialogs for ScriptedDialogs {
    fn message_box(&self, b: &MessageBox) -> usize {
        self.log.lock().unwrap().push(Asked::MessageBox(b.clone()));
        self.boxes.lock().unwrap().pop_front().unwrap_or(b.cancel_id)
    }
    fn open_dialog(&self, d: &OpenDialog) -> Option<Vec<PathBuf>> {
        self.log.lock().unwrap().push(Asked::Open(d.clone()));
        self.opens.lock().unwrap().pop_front().flatten()
    }
    fn save_dialog(&self, d: &SaveDialog) -> Option<PathBuf> {
        self.log.lock().unwrap().push(Asked::Save(d.clone()));
        self.saves.lock().unwrap().pop_front().flatten()
    }
    fn open_external(&self, url: &str) { self.log.lock().unwrap().push(Asked::External(url.into())) }
    fn show_item_in_folder(&self, p: &Path) { self.log.lock().unwrap().push(Asked::ShowInFolder(p.into())) }
    fn open_path(&self, p: &Path) -> Option<String> { self.log.lock().unwrap().push(Asked::OpenPath(p.into())); None }
    fn trash_item(&self, p: &Path) -> Result<(), String> {
        self.log.lock().unwrap().push(Asked::Trash(p.into()));
        if let Some(d) = self.trash_dir.lock().unwrap().clone() {
            let _ = std::fs::create_dir_all(&d);
            let n = p.file_name().map(|n| n.to_os_string()).unwrap_or_default();
            return std::fs::rename(p, d.join(n)).map_err(|e| e.to_string());
        }
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }
}
