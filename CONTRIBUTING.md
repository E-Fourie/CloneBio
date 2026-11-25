# Contributing to CloneBio

Thank you for helping. CloneBio is free software under the Apache License 2.0, and contributions are covered by the licence's own section 5: by sending a change you offer it under the same licence. Please read `docs/ARCHITECTURE.md` first; it is short.

## Ways to help

- Report a problem with a file that does not open or save faithfully (attach a small example if you can share one), a number that looks wrong (say where it comes from, ideally a paper or a datasheet), or something hard to use.
- Improve the User Guide text (`app/js/data/help.js`) or the documents in `docs/`.
- Fix a bug or add a feature that fits what CloneBio is: a free bench tool that works offline and keeps your own files as the library. Features that need an account, a hosted service, machine learning or a structure viewer are out of scope for now.

## Set up

You need Node.js 20 or later and git. On Mac or Windows:

```
git clone https://github.com/E-Fourie/CloneBio.git
cd CloneBio
npm install
npm start
```

`npm start` runs the desktop app. There is no build step; edit a file under `app/` or `electron/` and restart.

## Before you send a change

Run all of these. They are the same checks the project runs on every change.

```
node --test test/            # not plain `node --test`
npm run typecheck
npm run check:names
node scripts/licence-audit.js
npm run e2e                  # the real-app scenarios; needs Electron from npm install
```

- A new behaviour needs a test beside the others in `test/`. A number that comes from a source needs the source and the derivation written above the test (see `test/worked/`).
- Keep core code pure (no page, no files, no clock, no network). The layer rules are in `test/arch/layers.json`; a failing rule is a design question, not something to silence.
- New core files start with `// @ts-check` and are added to `types/typed-files.json`.
- Keep the look of the interface. Add controls in the existing style and with the existing classes. Every control needs a label that a screen reader can read, and nothing may be told by colour alone.
- Users run the desktop app on a Mac or on Windows. The browser build is only a convenience for development.
- A new dependency needs a reason, a licence on the allow list in `licences/inventory.json`, and a passing `node scripts/licence-audit.js`. Prefer a few lines of our own code to a large package.

## The clean-room rule

This matters more than any other. CloneBio is written from published standards, papers and its own code.

- Do not copy code, tables, screens, wording or files from any other program, and do not read another program's source to write ours.
- Cite the published source of every formula and data table next to it.
- Never name another bio-software product in code, comments, tests, commit messages, help text or the interface. `npm run check:names` enforces this. Describe what CloneBio does, not how it compares.
- If you are not sure where a number or a rule came from, do not use it: ask.

## Commits and changes

- One change for one purpose, with a message that says what and why in plain words.
- Do not commit files from your own computer's settings, build output (`dist/`) or anything with personal data.
- Anything that changes what is stored in a person's files or in the hidden `.clonebio` folder needs a short written plan first (in the pull request or an issue), with how an older version will treat it.

## Behaviour

Be kind and specific. Disagree about the work, not the person.
