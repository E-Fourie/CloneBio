# Building a view on the native UI foundation

Read this before writing a screen. Code is in `crates/clonebio-app/src/`.

```
theme.rs     colours (Palette), sizes (px::*), fonts, shadows, apply()
icons.rs     Icon enum + painter (icons.js ported)
widgets/     Btn, icon_button, chip, dock_tab, segmented, checkbox, radio, TextInput, dropdown, ctx_menu, Dialog, Toasts, tables, scroll_area
view.rs      trait View, enum ViewKind, Placeholder
state.rs     AppCtx (tabs, benches, sidebar, theme, toasts, status)
shell.rs     window layout (you do not edit this to add a view)
palette.rs   command palette (add commands in `items()`)
demo.rs      sample states for screenshots
```

## 1. Write the view

```rust
use clonebio_app::{icons::Icon, theme::{self, pal}, widgets, AppCtx, View};
use clonebio_core::formats::Doc;
use eframe::egui::Ui;

pub struct GelView { lanes: usize, doc: Option<Doc> }

impl View for GelView {
    fn title(&self) -> String { "Simulate Gel".into() }
    fn icon(&self) -> Icon { Icon::Gel }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());                       // the palette: p.panel, p.ink, p.muted, p.accent, p.line ...
        ui.painter().rect_filled(ui.max_rect(), 0.0, p.panel);   // the stage background is yours to paint
        // ... draw. Shared state: ctx.toast("Saved"), ctx.open_doc(doc), ctx.status = "...".into()
    }
}
```

`ui` is the whole stage: from under the top bar to above the dock/status line. `ui.max_rect()` is exactly that rectangle and the
shell has clipped to it. Optional methods: `meta()` (grey "2,657 bp" in the sidebar and top bar), `dirty()` (dot in the sidebar),
`doc()`/`set_doc(Doc)` (receive a document), `dock()` (names of the dock tabs; the shell draws them and the status line; the
sequence workbench returns the seven names, tools return `None`).

Register it, once, where the app is built (`App::new` in `lib.rs`, or `main.rs`):

```rust
ctx.register_view(ViewKind::Gel, |_doc| Box::new(GelView { lanes: 8, doc: None }));
```

Until then tabs of that kind show `Placeholder`. The sidebar Tools buttons and the command palette already open each `ViewKind`.
The documents arrive as `clonebio_core::formats::Doc` (`AppCtx::open_doc(doc)` makes a `ViewKind::Sequence` tab).

Views are drawn on one thread each frame; keep `ui()` cheap and cache anything computed (egui redraws on every input event).
Never keep `&AppCtx` across frames; the shell takes your view out of its tab while `ui` runs so you can use `&mut AppCtx` freely.

## 2. Use the theme, not raw numbers

* Colours: `pal(ui.ctx())` gives the live `Palette` for light or dark. Field names are the CSS variables (`--accent-strong` is `accent_strong`).
  CSS `color-mix(in srgb, var(--ink) 8%, transparent)` is `p.ink_a(8.0)`; `color-mix(accent 28%, transparent)` is `p.accent_a(28.0)`;
  anything else is `theme::mix(a, pct, b)`. Never write a hex colour in a view unless the CSS does (feature colours on the map do).
* Sizes: CSS px = egui points. Copy the numbers from the stylesheet. Constants in `theme::px`.
* Text: `theme::font(13.0)`, `semibold(13.0)`, `bold(15.0)`, `mono(12.0)`. Wrapped text with the CSS line height: `widgets::wrapped(..., line_height)`;
  letter-spaced capitals: `widgets::tracked` or `widgets::section_label`. egui's default row height is NOT the CSS `line-height: 1.5`,
  so for exact vertical rhythm allocate rows yourself (`ui.allocate_exact_size`) and paint, as the widgets do.
* Icons: `icons::icon(ui, Icon::Gear, 17.0, color)` or `icons::paint(painter, rect, icon, color)`. To add an icon, add a variant and its path
  strings in `icons.rs` (copy from `app/js/icons.js`; the parser handles M m L l H h V v C c S s A a Z z).

## 3. Use the widgets

Every widget returns an `egui::Response`; they are painted to the CSS, not egui's defaults.

| Need | Call |
|---|---|
| button / primary / danger / small | `Btn::new("Text").primary().show(ui)`, `.danger()`, `.link()`, `.small()`, `.icon(Icon::Plus)`, `.enabled(false)`, `.on(true)` |
| 30px icon button with tooltip | `icon_button(ui, Icon::Save, "Save")` |
| outlined pill (Find, Display v) | `pill_button(ui, "Display", None, true, open)` |
| enzyme chip with x | `chip(ui, "EcoRI", true, false)` returns `(resp, x_clicked)` |
| dock tab | `dock_tab(ui, "Digest", active)` |
| segmented control | `segmented(ui, &mut idx, &["Map", "Map and sequence", "Sequence"])` |
| tick box / radio | `checkbox(ui, &mut b, "Label")`, `radio(ui, &mut v, this, "Label")` |
| text field | `TextInput::new(&mut s).hint("Find").width(220.0).show(ui)`; `.rows(7).mono()` for a textarea |
| dropdown | `dropdown(ui, "id", &mut sel, &["A", "B"])` returns true when changed |
| right-click menu | `ctx_menu(&resp, \|ui\| { if ctx_item(ui, "Rename", "", true) {..} ctx_sep(ui); })` |
| key cap | `kbd(ui, "Ctrl K")` |
| modal dialog | `Dialog::new("id", "Title").width(560.0).show(ctx, &mut open, \|ui\| {..; dialog_buttons(ui, \|ui\| {..}) })` |
| toast | `ctx.toast("Saved")` |
| table | `table_header(ui, &[120.0, 0.0], &["Name", "Notes"])`, `table_row(ui, &widths, selected, &["a", "b"])` |
| thin scroll bars | `scroll_area(ui, "id", vertical, horizontal, \|ui\| {..})` (use instead of `egui::ScrollArea`) |

Not built yet (not needed by the shell): slider restyle (`input[type=range]`), colour input, the stage bar layout of the workbench,
`details`, the dropzone as a reusable widget (see `shell::dashed_round_rect`). Add to `widgets/` following the CSS rule you are matching and cite it in the doc comment.

Plain egui widgets (`ui.label`, `ui.slider`, `ui.text_edit_*`) still work and pick up the theme (Visuals/Style from `theme::apply`),
but they will not be pixel-exact. Prefer the table above.

## 4. Screenshot and compare

Build with the feature (it never ships):

```
cargo build -p clonebio-app --features screenshots
target/debug/clonebio-app --screenshot out.png [--dark] [--size 1280x850] [--scale 1.09375] [--view workspace]
```

* `--size` is logical points (the Electron window is 1280x850), `--scale` pixels per point. The defaults give a 1400x930 PNG, the size of
  `docs/screenshots/*.png`. Use `--scale 2` to compare with a retina capture of the real app.
* `--view` picks a state from `demo.rs` (`workspace`, `welcome`, `busy`, `palette`). Add your own: put a function in `demo.rs` that
  returns an `AppCtx` with your view registered and open, add its name to `demo::by_name`. The harness exits after writing the file.
* A window flashes on screen for about a second (eframe needs a real GL surface); do not run it over something you are typing into.

Compare with a reference (a docs screenshot, or the real app):

```
python3 scripts/ui-compare.py docs/screenshots/digest.png out.png compare.png [--crop X,Y,W,H]    # reference | native | amplified difference
```

To capture the real Electron app at the same size (needs `node_modules`; works from this repo because the worktree sits inside the checkout):
copy the capture recipe in `docs/rust-rewrite/ui/README.md` ("Capturing the real app").
Compare by looking at the images (the amplified third panel shows every misplaced pixel) and by measuring: the CSS gives exact px
numbers, the screenshot gives pixels / 1.09375 (or / 2 for retina). Fix layout by measuring, not by eye.

Rules for being "identical": same text, same icon, same px sizes, same colours from the palette, same hover/active/disabled states
(`:hover` border accent, disabled opacity .5, focus ring 2px accent). Check both light and dark.

## 5. Things to know

* The CSS `hidden`-attribute trap: an element with `display: grid` ignores `hidden` (the empty pinned grid in the sidebar still takes 12px). When a measurement
  differs from the screenshot, re-read the CSS for such cascades before blaming egui.
* `ui.scope_builder(...)` (used by `shell::at`) advances the parent cursor to the child's used rect. Allocate first, place after.
* Text vertical position: egui centres the galley box; browsers centre the line box. Expect 0-1 px difference; nudge with a constant, never per-screen hacks.
* Do not add dependencies without need; the release binary is about 2.7 MB and the budget matters.
