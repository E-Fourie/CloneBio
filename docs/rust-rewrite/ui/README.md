# Native UI foundation: what exists, how close it looks, what differs

Crate `crates/clonebio-app` (egui via eframe, glow, no webview, no JavaScript). How to build a screen on it: `BUILDING-VIEWS.md`.

## What exists

* `theme`: every variable of `theme.css` (light and dark), radii, sizes, shadows, `apply()` for egui Visuals/Style, fonts, `ThemeMode` (System follows the OS).
* `icons`: all 27 icons of `icons.js` plus the close x and chevron, drawn as vector strokes by a small SVG path parser (no SVG dependency), and the app logo.
* `widgets`: buttons, icon buttons, pills, chips, dock tabs, segmented control, checkbox, radio, text input, dropdown, context menu, key caps, section labels,
  sidebar rows/tools/pinned tiles/bench dots, modal dialog, toasts, table header/rows, thin scroll areas.
* `shell`: custom title bar (macOS keeps traffic lights, Windows/Linux get drawn min/max/close, drag, double-click maximise, 5px resize edges),
  sidebar (brand, command box, pinned tiles, bench name + new, open-items list with context menu and close, Tools, bench dots, bottom actions),
  top bar, stage, dock tabs and status line, welcome page with drop zone and First steps card. Sidebar hide/show (Cmd/Ctrl+S), tab selection,
  bench switching and creating, theme following the OS.
* `palette`: Cmd/Ctrl+K command box with filter, arrows, Enter, Esc, stub command list.
* `view::View`, `state::AppCtx` (depends only on `clonebio_core::formats::Doc`).
* Screenshot harness (feature `screenshots`), `scripts/ui-compare.py`, `d415f88:scripts/ui-capture-real.js` (removed).

## How close (measured against the real Electron app captured at the same size, and against `docs/screenshots/workspace.png`)

Files here: `compare-welcome-light.png` and `compare-workspace-dark.png` (reference | native | difference x4), plus the individual captures
`real-*.png` (Electron, 2560x1694 retina, 1280x847 points) and `native-*.png`.

Sidebar, top bar, welcome page, dock row and status line: **layout matches to within 1-2 css px everywhere I measured** (brand, command box, bench label,
list rows including the 40px stretched single row, Tools label and rows at the 33px pitch, bench dots, bottom icon row, sidebar width 268, bar height 46,
border lines). Colours are the same values (the difference image is black over all flat areas in both themes). Icons: same shapes and stroke widths,
positions match; edges differ only by anti-aliasing. Light/dark switch works from the OS setting.
Things found by measuring that are easy to miss: an empty `.sb-pinned` grid still occupies 12px; a single open item stretches to 40px (`#tabbar min-height`);
the Tools list has no trailing gap.

## What differs, honestly

1. **Font.** The CSS uses `system-ui` (San Francisco on Mac, Segoe UI on Windows). Those cannot be embedded, so the app embeds Inter (OFL) and Hack. Inter is
   slightly wider than SF at the same size (labels end 1-3 px later) and glyph shapes differ. To get SF exactly the app would have to load the system font
   file at run time (egui cannot use SF's variable weights, only its default instance, so semibold/bold would be faked); not done.
2. **Text rendering.** egui rasterises glyphs itself (greyscale anti-aliasing, no subpixel positioning of hinting, slightly different stem darkness than CoreText),
   so text looks a little lighter/thinner than in the browser at the same size. No line-height model: rows are positioned by hand to the CSS line height.
3. **macOS traffic lights** sit at the OS default position (about y=14 px) instead of Electron's (x 16, vertically centred in the 46px bar); winit has no API to move them.
   They are not in the screenshots (the harness captures the GL framebuffer only).
4. **Windows/Linux window buttons** are drawn by the app (46px wide, like Electron's overlay) with a standard look; not tested on Windows or Linux here.
5. **Dialogs.** The real app opens dialogs as separate OS windows (`dialog-windows.js`). `widgets::Dialog` is an in-window modal. egui supports extra OS windows
   (`show_viewport_deferred`), so it can be done per dialog later; not done.
6. **Transitions** (the .12s border fades, sidebar width animation, bench slide) are not implemented; state changes are immediate.
7. **Context menus / tooltips**: egui's popup placement and hover delay, not the browser's; native `title=` tooltips become egui tooltips.
8. **Not yet built:** slider and colour input styling, the bench swipe/"add a bench" card, drag-and-drop of tabs, the folder pane, the update bar, multi-select with
   Shift/Cmd, keyboard arrow navigation of the sidebar list, accessibility (AccessKit is not enabled: `eframe` features are minimal; ACCESSIBILITY.md needs a pass).
9. The sidebar width is fixed at 268 and the narrow-window (under 720px) floating sidebar is not implemented.

## Binary size

`cargo build --release -p clonebio-app` (LTO, strip, opt-level 3 default): **3.95 MB before, 2.74 MB after** (macOS arm64). It shrank because
egui's `default_fonts` (about 800 KB) is replaced by about 165 KB of subset fonts, and the whole shell, widgets and icons add little.
The `screenshots` feature adds the `image` crate (png only) and is never in a release build.

## Capturing the real app (for comparison) - historical

The Electron app and its capture script (`scripts/ui-capture-real.js`) were removed in 2.0.0; to repeat this, check out `main` (the app) and commit `d415f88` of this branch (the script) and run it there. The committed reference pictures in `docs/screenshots/` are Electron captures.

```
ELECTRON=<repo checkout>/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron
$ELECTRON scripts/ui-capture-real.js "$PWD" real.png dark example     # light|dark, welcome|example (opens the gel example)
cargo build -p clonebio-app --features screenshots
target/debug/clonebio-app --screenshot native.png --dark --size 1280x847 --scale 2 --view workspace
python3 scripts/ui-compare.py real.png native.png compare.png
```
The capture is 2560x1694 on a retina screen (use `--scale 2`); on a 1x screen it is 1280x847. The example state differs a little from `--view workspace`,
which has no map or sequence yet, because those are views to be built.
