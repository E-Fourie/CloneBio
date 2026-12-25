//! CloneBio's network and binary-format half of the old Electron main process.
//!
//! - [`transport`]: the one door to the internet (a trait, a real `ureq` + rustls implementation, and a fake for tests)
//! - [`blast`]: online BLAST through NCBI's URL API (`main:electron/blast.js`)
//! - [`protein_fetch`]: one protein record from NCBI Entrez (`main:electron/protein-fetch.js`)
//! - [`updates`]: the release check and asset picking (`main:electron/updates.js`)
//! - [`macupdate`]: download, checksum verification and the replace step (`main:electron/macupdate.js`)
//! - [`bam`]: BAM/BGZF reading, coverage and variants (`main:electron/bam.js`, `bam-worker.js`)
//!
//! Nothing here runs by itself: every network call is made by a caller that decided to (a pressed button, or the daily update check).

pub mod bam;
pub mod blast;
pub mod macupdate;
pub mod protein_fetch;
pub mod structure_fetch;
pub mod transport;
pub mod updates;
