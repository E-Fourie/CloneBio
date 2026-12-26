# Regression corpus

Every fixed bug leaves one minimal input here (frozen since the Electron app was removed in 2.0.0; the JavaScript checks that used to read `index.json` are in git history on `main`).

- The `formats/` files and the `abif/` file are read by `parity_formats_core.rs` (`real_files_match_js`), together with the committed pinned outputs. `bam/` is read by `clonebio-net/tests/bam.rs`; `updates/` holds an input kept for reference (its old JavaScript test is gone; no Rust test reads it).
- To add one: put the smallest input that shows the bug in `<area>/<id>-<slug>.<ext>` (aim for 2 KB, never over 50 KB; `<id>` is the issue number or the fix commit's short hash; a bug found by the fuzzer uses `fuzz-<target>`), add `<id>-<slug>.why.md` with three lines (`Symptom:`, `Root cause:`, `Fix:`), and add a Rust test named after the bug in the crate that owns the code.
- `index.json` records each file's SHA-256; update it by hand (`shasum -a 256 <file>`) when you add one.
