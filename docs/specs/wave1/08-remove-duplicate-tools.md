# Wave 1, spec 08: one home for each job

The owner saw the same job done in several places (digest DNA, draw a gel). This spec lists every pair of tools that looked alike, says what was decided, and why. The rule: a job has one home; a second place may link to it but may not carry its own copy of the controls or the picture. Nothing was removed that the person could do before.

## Decisions

| # | Places that overlapped | Decision | What the person sees now |
|---|---|---|---|
| 1 | Dock tab "Digest and gel" vs Simulate Gel (gel drawing, ladder, gel percentage, picture, Save picture) | **Merge into Simulate Gel.** One gel renderer. | The dock tab is now **Digest**: enzymes, partial digest, "also put each enzyme alone on the gel", the fragment table. **Show on gel** opens Simulate Gel with the digest in a lane. Ladder, gel percentage, stain and Save picture (PNG, SVG, PDF) are only in Simulate Gel. Sending again from the same sequence updates its lane; it does not add a copy. A sequence's plain starting lane is used first. |
| 2a | Cloning wizards "Diagnostic digest" vs the digest tools | **Keep, it is a different job** (choosing which enzymes tell constructs apart; the Digest tab applies enzymes you already chose). Add **Show on gel** per result row. | Each row of "Enzymes to try" has **Show on gel**: the expected product and each wrong product get a lane with that enzyme set, in Simulate Gel. Pressing another row replaces those lanes. |
| 2b | Restriction cloning's preview vs the gel | **Nothing to remove.** The wizard draws strips of the pieces (which piece is kept, which enzymes cut), not a gel. It has no ladder or bands. | Unchanged. |
| 3a | Primer design wizard vs Primers tab "Design" | **Link, do not merge.** The two use different engines for different constraints: the tab designs a pair for the selected region and adds it to the sequence as annotations (with 5' tails); the wizard takes product-size window, masked regions and variant positions and lists pairs. Merging would drop one set of abilities. | The tab's Design page has **More options in Cloning wizards…** (opens Primer design). The wizard's help says where to add a pair to the sequence. |
| 3b | Mutagenesis wizard vs Primers tab "Mutagenesis" | **Link, do not merge.** Same reason: the tab is for a circular plasmid and a selection; the wizard ranks methods, works on linear DNA and does saturation. | The tab's Mutagenesis page has **More options in Cloning wizards…**. |
| 3c | "New Primer from Selection" (menu, command box, Cmd/Ctrl+R) vs Primers tab "New primer…" | **Already one implementation.** Both open the same primer window. Leave. | Unchanged. |
| 3d | Align dock tab vs Alignment tool vs Sequence > "Align with Other Sequences…" | **Leave; they are links.** The dock tab lines reads up under one reference and draws them on the sequence (it has its own button, "Align open sequences…", that opens the tool); the tool is for pairs, proteins and BAM files; the menu item only opens the tool. | Unchanged. |
| 3e | Protein dock tab vs the calculators at its foot vs Sequence > "Protein Properties and Codons…" | **Leave.** The calculators live inside the Protein tab (one home); the menu item only shows that tab. | Unchanged. |
| 3f | Ligation calculator vs ligation numbers in the Restriction wizard | **Nothing duplicated.** The Restriction wizard shows no molar ratio; the calculator is the only place. | Unchanged. |
| 3g | Menu bar Tools submenu vs sidebar Tools list vs the command box | **Leave on purpose** (mirrors). The command box entry "Show Digest and gel" is renamed "Show Digest". | Menu and sidebar still match. |

## Changed

- `app/js/views/workbench.js`: the Digest tab loses its gel canvas, ladder and percentage boxes and Save picture; adds the Show on gel button; passes the Primers tab a way to open the Cloning wizards.
- `app/js/views/gel-tab.js`: `addDigest` updates a lane from the same sender in place and can add per-enzyme lanes; new `addDigests` for several lanes at once.
- `app/js/views/cloning-tab.js`: Show on gel on each Diagnostic digest row; wizard help points to the Primers tab.
- `app/js/views/primers-pane.js`: links to the wizards from Design and Mutagenesis.
- `app/js/app.js`: `sendToGel` names its sender; `sendLanesToGel` for the wizards; command box label.
- `app/css/views.css`: the unused `.dg-gel` rule is gone. The look of the Digest table is unchanged.
- User guide topics (Digest, Worked examples), the example bench steps in `core/onboarding.js`.
- Test: `test/e2e/scenarios/digest-gel-home.js` (the dock has no gel controls; Show on gel makes one lane; sending again does not add another; the diagnostic row puts lanes on the gel).

## Not changed, and why

- Run records: File > Record Digest as a Run reads the same enzymes and partial setting as before.
- Saved sessions: the old gel settings kept in a bench's digest state are simply no longer read.
