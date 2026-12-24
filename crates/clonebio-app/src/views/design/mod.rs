//! The design group: silent domestication, the codon optimiser, the gene-synthesis check and the Golden Gate overhang presets with the
//! ligase fidelity heatmap (all inside the Cloning wizards), plus the workbench's linter bar, selection HUD and the self-test window.
pub mod demo;
pub mod heatmap;
pub mod hud;
pub mod wizard;
pub use wizard::{request_domestication, DesignState};
