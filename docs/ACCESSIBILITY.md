# Accessibility of CloneBio: statement and checklist

Last audited: 17 November 2026, on a development Mac, with the automatic checks described below.

## 1 Statement

CloneBio aims to be usable without a mouse, with a screen reader, and without depending on colour. This is a statement of what has been checked and what has not. **CloneBio does not claim to meet any accessibility standard.** Nobody has audited it against one, and a screen reader has not been used on this version.

What is known to work, because it is built that way and checked:

- Every tool opens from a labelled button in the sidebar, from the command palette (Cmd or Ctrl and K) and from the menu.
- Buttons, links and form controls found by the automatic audit have an accessible name (rule A1 below), apart from the list in section 4.
- The map, the rows, the gel and the trace can be reached with the keyboard in the ways listed in the keyboard shortcuts window. Annotations can be reached by key and read as text.
- A colour-safe palette is offered for features (`app/js/core/a11y.js`, checked in `test/a11y.test.js`); nothing in a new control is told by colour alone (for example the plate map shows the role of a well as a word, not only a colour).
- Dialogs are real `dialog` elements that take focus when they open and return it when they close (rule A4, checked for the dialogs the audit opens).
- Results that change as you type (a count, a concentration, a plate fit) are in regions announced by screen readers (`aria-live`).

What is **not** known, or known not to work:

- No screen reader (VoiceOver on Mac, Narrator or NVDA on Windows) has been used on this version. The automatic checks find missing names and roles; they cannot tell whether what is read out makes sense.
- Contrast of every colour pair in both themes has not been measured against the numbers of any standard. The checks in `a11y.js` cover the feature palettes only.
- The gel, the picture editors, the cell counter picture and the trace are drawn on canvases. Their numbers are repeated in tables, but dragging lanes or bands on a picture has no keyboard equivalent yet.
- Text size follows the system setting only where the interface uses relative sizes; the picture editors use fixed sizes.
- Windows high-contrast mode has not been tried.

If something does not work for you, please say so (open an issue on the project page, or write to the address in `README.md`) and describe what you use; that report is worth more than any audit.

## 2 The checks

Automatic checks run inside the real app by `npm run e2e` (scenario `a11y-audit`, with the page code in `test/e2e/a11y-checks.js`). Every tool is opened in turn: a sequence with each of its dock tabs, Simulate Gel, Gel Image Editor, Cell Counter, Plate, Alignment, Cloning wizards, Sanger reads, then Settings, the User Guide and the keyboard shortcuts.

| Rule | What is checked | How |
|---|---|---|
| A1 | Every visible button, link and form control has an accessible name (text, `aria-label`, `aria-labelledby`, a `label`, an `alt`, a `title` as the last resort) | automatic |
| A2 | Every visible canvas large enough to carry information has a name | automatic |
| A3 | Every image has an `alt` attribute | automatic |
| A4 | Every open dialog has a name and holds the focus | automatic |
| A5 | Every tab is in a tab list and says whether it is selected | automatic |
| A6 | Nothing has a positive `tabindex` | automatic |
| A7 | Element ids are unique | automatic |
| A8 | The page has a language | automatic |
| A9 | Every table has a name and header cells | automatic |
| B1 | The whole app can be used with the keyboard alone | by hand, not yet done for every tool |
| B2 | Focus is always visible | by hand, not yet done |
| B3 | A screen reader reads each tool sensibly | not yet done |
| B4 | Contrast of text and controls in light and dark themes | not yet measured |
| B5 | Nothing is told by colour alone | by hand for the new controls; the older ones were not re-checked |
| B6 | Pictures that carry numbers repeat them as text | by hand, for the plate, cell counter and gel tables |

## 3 How to run the audit

```
npm run e2e                    # includes the audit; fails on a finding that is not on the reviewed list
node test/e2e/run.js a11y-audit
A11Y_PRINT=1 node test/e2e/run.js a11y-audit      # prints every finding in the form the list uses
```

The scenario holds a reviewed list of known findings. A new finding fails the run; a finding that has been fixed also fails it until its line is deleted, so the list can only shrink. `test/wave2-slice-c-docs.test.js` checks that this document exists, names every rule the scenario checks, and does not claim conformance.

## 4 Known findings (not yet fixed)

| Finding | Where | Why it is still open |
|---|---|---|
| A2 the gel canvas has no name | Simulate Gel | The gel tab is being reworked by another change; add an `aria-label` that says how many lanes and bands are drawn |
| A7 two maps share the id `map-sel` | Every map | The id should become a class in `map-view.js` |
| A9 dock tables have no name | Cuts, Digest, History, Protein | Each needs a `caption` or `aria-label` |

Fixed in this change: unnamed lane-profile buttons, brightness, gamma, straighten, resolution and margin controls and two canvases in the Gel Image Editor, and two unnamed search boxes in the sequence tabs.
