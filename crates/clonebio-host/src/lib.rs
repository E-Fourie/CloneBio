//! CloneBio's host: the filesystem half of what the Electron main process did, as plain Rust. Port of `main:electron/*.js` (except the
//! window, menu and updater code). Everything takes a [`platform::Platform`] (data folders, platform name, environment, clock, ids) so
//! it runs on temporary folders in tests. Native dialogs, message boxes and "open in the browser" are the [`dialogs::Dialogs`] trait,
//! which the window crate implements.
//!
//! The rules that hold everywhere: the files are the library; every write is atomic ([`atomic`]); a person's data is never lost
//! (a backup before a replace, a conflict is never overwritten silently); nothing important lives anywhere but a file.

pub mod app;
pub mod atomic;
pub mod conflicts;
pub mod crash;
pub mod dialogs;
pub mod drafts;
pub mod error;
pub mod extensions;
pub mod folders;
pub mod fsutil;
pub mod identity;
pub mod legacy;
pub mod links;
pub mod platform;
pub mod portable;
pub mod roots;
pub mod savefile;
pub mod sidecar;
pub mod statefiles;
pub mod versions;
pub mod winpath;

pub use error::{HostError, Result};
pub use platform::{Dirs, Platform};
