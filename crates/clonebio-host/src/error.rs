//! One error type for the host. The JS throws `Error`s with a message and sometimes a `code` (from the system), a `reason` or a
//! `status`; those three ride along here so the caller can branch on them exactly as the JS callers do.

use std::fmt;
use std::io;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HostError {
    pub message: String,
    /// The system's error name where the JS has one (`ENOENT`, `EPERM`, `EBUSY`, `EACCES`, `ENAMETOOLONG`...).
    pub code: Option<String>,
    /// `readonly`, `failed` or `newer` (the sidecar).
    pub reason: Option<String>,
    /// A save outcome carried by an error (conflicts-host).
    pub status: Option<String>,
}

pub type Result<T> = std::result::Result<T, HostError>;

impl HostError {
    pub fn new(message: impl Into<String>) -> Self { HostError { message: message.into(), ..Default::default() } }
    pub fn with_reason(message: impl Into<String>, reason: &str) -> Self { HostError { message: message.into(), reason: Some(reason.into()), ..Default::default() } }
    pub fn with_status(message: impl Into<String>, status: &str) -> Self { HostError { message: message.into(), status: Some(status.into()), ..Default::default() } }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.message) }
}
impl std::error::Error for HostError {}

/// The Node-style name of an I/O error, as far as the standard library tells.
pub fn io_code(e: &io::Error) -> Option<&'static str> {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => Some("ENOENT"),
        PermissionDenied => Some("EACCES"),
        AlreadyExists => Some("EEXIST"),
        ResourceBusy => Some("EBUSY"),
        ReadOnlyFilesystem => Some("EROFS"),
        CrossesDevices => Some("EXDEV"),
        InvalidFilename => Some("ENAMETOOLONG"),
        NotADirectory => Some("ENOTDIR"),
        IsADirectory => Some("EISDIR"),
        DirectoryNotEmpty => Some("ENOTEMPTY"),
        _ => match e.raw_os_error() {
            // Windows: sharing and lock violations are what a virus scanner or a sync tool causes
            Some(32) | Some(33) if cfg!(windows) => Some("EBUSY"),
            Some(5) if cfg!(windows) => Some("EPERM"),
            Some(1) if cfg!(unix) => Some("EPERM"),
            _ => None,
        },
    }
}

impl From<io::Error> for HostError {
    fn from(e: io::Error) -> Self { HostError { message: e.to_string(), code: io_code(&e).map(str::to_string), ..Default::default() } }
}
impl From<String> for HostError {
    fn from(s: String) -> Self { HostError::new(s) }
}
impl From<&str> for HostError {
    fn from(s: &str) -> Self { HostError::new(s) }
}
