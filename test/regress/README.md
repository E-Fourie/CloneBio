# Regression corpus

Every fixed bug leaves one minimal input here and one test (Wave 0 spec 03, section 11).

1. Put the smallest input that shows the bug in `test/regress/<area>/<id>-<slug>.<ext>` (aim for 2 KB, never over 50 KB). `<id>` is the issue number or the fix commit's short hash; a bug found by the fuzzer uses `fuzz-<target>`.
2. Next to it, `<id>-<slug>.why.md` with three lines: `Symptom:`, `Root cause:`, `Fix:` (the commit, or "not fixed yet").
3. Add an entry (`id`, `file`, `area`) to `index.json`, then run `node scripts/regress-index.js` to fill in the SHA-256.
4. Add a test to `test/regress/<area>.test.js` named `regress <id>: <what was wrong, in plain words>`. A bug that is found but not yet fixed gets the same test marked `todo`, which is removed when the fix lands.
5. `node --test test/regress` checks the index, the sidecars and the test names.

Fuzz findings are minimised first (halve the input while it still fails). Not back-filled: the cell-counter race (needs a unit-level repro of the worker timing) and the narrow-window sidebar (an interface bug; it belongs in the end-to-end suite).
