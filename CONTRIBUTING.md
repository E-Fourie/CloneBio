# Contributing to CloneBio

Thank you for helping. CloneBio is free software under the Apache License 2.0, and contributions are covered by the licence's own section 5: by sending a change you offer it under the same licence. Please read `docs/ARCHITECTURE.md` first; it is short.

## Ways to help

- Report a problem with a file that does not open or save faithfully (attach a small example if you can share one), a number that looks wrong (say where it comes from, ideally a paper or a datasheet), or something hard to use.
- Improve the User Guide text (`crates/clonebio-app/src/help_data.rs`) or the documents in `docs/`.
- Fix a bug or add a feature that fits what CloneBio is: a free bench tool that works offline and keeps your own files as the library. Features that need an account, a hosted service or machine learning are out of scope for now.

## Set up

You need a current stable Rust ([rustup](https://rustup.rs)), Python 3 and git. On Mac or Windows:

```
git clone https://github.com/E-Fourie/CloneBio.git
cd CloneBio
cargo run -p clonebio-app --release
```

The app is the `clonebio-app` crate; the science is in `clonebio-core` (no windows, no files, no network), the command line and agent server in `clonebio-cli`. `docs/ARCHITECTURE.md` is the map.

## Before you send a change

Run all of these. They are the same checks the project runs on every change.

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/scan_names.py                 # the name guard, below
python3 scripts/gen-rust-notices.py --check   # after a dependency change: run without --check to regenerate
```

- A new behaviour needs a test beside the others (`crates/*/tests/`). A number that comes from a source needs the source and the derivation written above the test. Committed fixtures (`crates/clonebio-core/tests/`) are frozen: the contract is their content; see `docs/rust-rewrite/TESTING.md`.
- Keep `clonebio-core` pure (no windows, no files, no clock, no network).
- Keep the look of the interface. Add controls in the existing style. Every control needs a label that a screen reader can read, and nothing may be told by colour alone.
- Users run the desktop app on a Mac or on Windows.
- A new dependency needs a reason and a licence compatible with Apache-2.0; it must appear in `THIRD-PARTY-NOTICES-RUST.txt` (regenerate with `scripts/gen-rust-notices.py`). Prefer a few lines of our own code to a large crate.

## The clean-room rule

This matters more than any other. CloneBio is written from published standards, papers and its own code.

- Do not copy code, tables, screens, wording or files from any other program, and do not read another program's source to write ours.
- Cite the published source of every formula and data table next to it.
- Never name another bio-software product in code, comments, tests, commit messages, help text or the interface. `python3 scripts/scan_names.py` enforces this. Describe what CloneBio does, not how it compares.
- If you are not sure where a number or a rule came from, do not use it: ask.

## Commits and changes

- One change for one purpose, with a message that says what and why in plain words.
- Do not commit files from your own computer's settings, build output (`dist/`) or anything with personal data.
- Anything that changes what is stored in a person's files or in the hidden `.clonebio` folder needs a short written plan first (in the pull request or an issue), with how an older version will treat it.

## Behaviour

Be kind and specific. Disagree about the work, not the person.
