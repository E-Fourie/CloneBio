# Accessibility of CloneBio: statement

Status as of version 2.0.0 (the native app). **CloneBio does not claim to meet any accessibility standard, and nobody has audited version 2 against one.**

## What version 2 is

Version 2 draws its own window with egui; it has no web page, so the web accessibility tree that version 1 (Electron) offered to screen readers is gone. egui publishes an accessibility tree through AccessKit, and CloneBio's build turns that on (`accesskit` feature of `eframe` in `crates/clonebio-app/Cargo.toml`), so VoiceOver, Narrator and NVDA are given a tree. **No screen reader has been tried with it yet.** egui names its standard widgets (buttons, text boxes, checkboxes, menus); the drawn pictures (maps, gel, traces, cell counter) and custom-painted controls have no text alternative of their own, so expect gaps there. Version 1's web tree was richer, so treat this as a partial return, not parity.

## What exists and is known to work

- The whole app can be reached from the keyboard through the command palette (Cmd or Ctrl and K) and the menus, and the shortcuts are listed in the app. Whether every control and every picture can be reached by keyboard alone has not been checked.
- A colour-safe palette is offered for features, the keyboard walks through annotations in reading order, and each annotation can be described in words so nothing is told by colour alone (`crates/clonebio-core/src/a11y.rs`, with tests).
- The command line and the agent server (`clonebio`, `clonebio mcp`) are text only and work with any screen reader; every result is JSON.

## What is not known, or known not to work

- Screen readers: see above. Nothing has been tried.
- Contrast of every colour pair in both themes has not been measured against the numbers of any standard.
- The gel, the picture editors, the cell counter picture and the trace are drawn pictures; dragging lanes or bands has no keyboard equivalent.
- Text size and the system's text-size setting have not been checked.
- Windows high-contrast mode has not been tried.

## What the automatic audit was

Version 1 had an automatic audit that ran inside the web page (names, roles, focus, ids). It does not exist for version 2 and there is no Rust equivalent (`docs/rust-rewrite/TESTING.md`). A real fix means enabling AccessKit, labelling the controls, and then testing with a screen reader on both systems.

If something does not work for you, please say so (open an issue on the project page) and describe what you use; that report is worth more than any audit.
