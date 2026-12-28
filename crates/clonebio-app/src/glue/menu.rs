//! The menu table of `main:electron/main.js` (`buildMenu`): labels, shortcuts and the command each runs. One table makes both the in-window
//! menu bar (opened from the logo in the sidebar, or with Alt) and the keyboard shortcuts, so the two cannot disagree.
use super::{Cmd, GlueState};
use crate::{state::AppCtx, views::workbench::Tab};
use eframe::egui::{self, Context, Key, Modifiers, Rect};

/// A shortcut: `CmdOrCtrl` plus the extras, or Ctrl alone (tab switching).
#[derive(Clone, Copy, Debug)]
pub struct Accel { pub key: Key, pub shift: bool, pub alt: bool, pub ctrl_only: bool, pub bare: bool }
const fn a(key: Key) -> Option<Accel> { Some(Accel { key, shift: false, alt: false, ctrl_only: false, bare: false }) }
const fn sh(key: Key) -> Option<Accel> { Some(Accel { key, shift: true, alt: false, ctrl_only: false, bare: false }) }
#[allow(dead_code)] // not called today; kept as part of the module's helper set
const fn alt(key: Key) -> Option<Accel> { Some(Accel { key, shift: false, alt: true, ctrl_only: false, bare: false }) }
const fn ctrl(key: Key, shift: bool) -> Option<Accel> { Some(Accel { key, shift, alt: false, ctrl_only: true, bare: false }) }
const fn bare(key: Key) -> Option<Accel> { Some(Accel { key, shift: false, alt: false, ctrl_only: false, bare: true }) }

impl Accel {
    pub fn modifiers(&self) -> Modifiers {
        let mut m = if self.bare { Modifiers::NONE } else if self.ctrl_only { Modifiers::CTRL } else { Modifiers::COMMAND };
        if self.shift { m.shift = true; }
        if self.alt { m.alt = true; }
        m
    }
    pub fn text(&self) -> String { self.text_for(cfg!(target_os = "macos")) }
    /// The shortcut the way Windows and Linux write it (`Ctrl+Shift+N`), which the bundled fonts can all draw. The in-window menu uses it.
    pub fn win_text(&self) -> String { self.text_for(false) }
    fn text_for(&self, mac: bool) -> String {
        let key = match self.key { Key::Comma => ",".to_string(), Key::Slash => "/".into(), Key::OpenBracket => "[".into(), Key::CloseBracket => "]".into(), k => format!("{k:?}").replace("Num", "") };
        let mut s = String::new();
        if mac {
            if self.ctrl_only { s += "⌃"; }
            if self.alt { s += "⌥"; }
            if self.shift { s += "⇧"; }
            if !self.ctrl_only && !self.bare { s += "⌘"; }
            s + &key
        } else {
            if self.ctrl_only || !self.bare { s += "Ctrl+"; }
            if self.alt { s += "Alt+"; }
            if self.shift { s += "Shift+"; }
            s + &key
        }
    }
}

pub enum Entry { Item(&'static str, Cmd, Option<Accel>, bool), Sep, Sub(&'static str, Vec<Entry>), Recent, /// A system item of the Mac menu bar (`hide`, `hide-others`, `show-all`); not drawn in the in-window menu.
    Role(&'static str) }
/// `Item(label, command, shortcut, handled_here)`: a shortcut not handled here is drawn by the view that owns the keyboard (editing keys).
use Entry::*;

pub fn menus() -> Vec<(&'static str, Vec<Entry>)> {
    let mac = cfg!(target_os = "macos");
    let mut file = vec![
        Item("New Sequence", Cmd::New, a(Key::N), true), Item("New Protein Sequence", Cmd::NewProtein, sh(Key::N), true),
        Item("Open Folder…", Cmd::OpenFolder, sh(Key::O), true), Item("Open…", Cmd::Open, a(Key::O), true), Recent, Sep,
        Item("Save", Cmd::Save, a(Key::S), true), Item("Save As…", Cmd::SaveAs, sh(Key::S), true), Item("Export as FASTA…", Cmd::ExportFasta, sh(Key::E), true),
        Item("Save Open Sequences as One GFF3 File…", Cmd::Ext("save-all-gff3"), None, false), Item("Save Map as PNG…", Cmd::Ext("save-map-png"), None, false),
        Item("Save Map as SVG…", Cmd::Ext("export-map-svg"), None, false), Item("Save Map as PDF…", Cmd::Ext("export-map-pdf"), None, false),
        Item("Save Sequence Rows as SVG…", Cmd::Ext("export-rows-svg"), None, false), Item("Save Sequence Rows as PDF…", Cmd::Ext("export-rows-pdf"), None, false),
        Item("Print Sequence Rows…", Cmd::Ext("print-rows"), None, false), Sep,
        Item("Attach File to Sequence…", Cmd::Ext("attach-file"), None, false), Item("Add Note to Sequence…", Cmd::Ext("add-note"), None, false),
        Item("Record Digest as a Run", Cmd::Ext("record-run"), None, false), Item("Sidecar Report…", Cmd::Ext("sidecar-report"), None, false), Item("Resolve Sync Conflict…", Cmd::Ext("resolve-conflict"), None, false), Sep,
        Sub("Export", super::ExportKind::ALL.iter().map(|k| Item(k.label(), Cmd::Export(*k), None, true)).collect()), Sep,
        Item("Close Tab", Cmd::CloseTab, a(Key::W), true),
    ];
    if !mac { file.extend([Sep, Item("Settings…", Cmd::Settings, a(Key::Comma), true), Sep, Item("Quit", Cmd::Quit, None, false)]); }
    let mut v = vec![];
    if mac { v.push(("CloneBio", vec![Item("About CloneBio", Cmd::About, None, false), Sep, Item("Settings…", Cmd::Settings, a(Key::Comma), true), Sep, Role("hide"), Role("hide-others"), Role("show-all"), Sep, Item("Quit CloneBio", Cmd::Quit, a(Key::Q), true)])); }
    v.push(("File", file));
    v.push(("Edit", vec![
        Item("Undo", Cmd::Undo, a(Key::Z), false), Item("Redo", Cmd::Redo, if mac { sh(Key::Z) } else { a(Key::Y) }, false),
        Item("Insert Bases…", Cmd::InsertBases, a(Key::I), true), Sep,
        Item("Cut", Cmd::Cut, a(Key::X), false), Item("Copy", Cmd::Copy, a(Key::C), false),
        Item("Copy Reverse Complement", Cmd::CopyRc, sh(Key::C), true), Item("Copy as 1-Letter Amino Acids", Cmd::CopyAa1, None, false), Item("Copy as 3-Letter Amino Acids", Cmd::CopyAa3, None, false),
        Item("Paste", Cmd::Paste, a(Key::V), false),
        Item("Select All", Cmd::SelectAll, a(Key::A), false), Sep, Item("Find…", Cmd::Find, a(Key::F), false),
    ]));
    v.push(("Sequence", vec![
        Item("Find Known Features", Cmd::DetectFeatures, sh(Key::D), true), Item("New Annotation from Selection…", Cmd::NewAnnotation, a(Key::T), true),
        Item("New Primer from Selection…", Cmd::NewPrimer, a(Key::R), false), Sep,
        Item("Make Circular / Linear", Cmd::ToggleTopology, None, false), Item("Digest with Enzymes…", Cmd::DockTab(Tab::Digest), None, false),
        Item("Protein Properties and Codons…", Cmd::DockTab(Tab::Protein), None, false), Item("Compare with Another Sequence…", Cmd::DockTab(Tab::Transfer), None, false),
        Item("Align with Other Sequences…", Cmd::NewAlignment, None, false), Item("Align Reads from a BAM File…", Cmd::NewBam, None, false),
    ]));
    v.push(("Tools", vec![
        Item("Simulate Gel", Cmd::NewGel, sh(Key::G), true), Item("Gel Image Editor", Cmd::NewGelImage, None, false), Item("Cell Counter", Cmd::NewCells, None, false),
        Sub("Cloning Wizards", vec![Item("Restriction cloning", Cmd::Cloning("restriction"), sh(Key::K), true), Item("Golden Gate", Cmd::Cloning("golden"), None, false), Item("Overlap assembly", Cmd::Cloning("overlap"), None, false), Item("TA / blunt", Cmd::Cloning("ends"), None, false), Item("Gateway (BP / LR)", Cmd::Cloning("gateway"), None, false)]),
        Sub("Assay Design", vec![Item("qPCR Primers and Probe…", Cmd::Assay(0), None, false), Item("LAMP Primers…", Cmd::Assay(1), None, false), Item("RNA Folding (MFE)…", Cmd::Assay(2), None, false)]),
        Item("Alignment", Cmd::NewAlignment, sh(Key::A), true), Item("Sanger Reads…", Cmd::NewSanger, None, false), Sep,
        Sub("CRISPR Design", vec![Item("Guide Finder (Cas9, Cas12a)", Cmd::Ext("crispr-guides"), None, false), Item("Cas13 Guides (RNA targeting)…", Cmd::Ext("crispr-cas13"), None, false), Item("Prime Editing pegRNAs…", Cmd::Ext("crispr-prime"), None, false), Item("Sanger Edit Inference (ICE)…", Cmd::Ext("crispr-ice"), None, false), Item("Amplicon NGS Editing Analysis…", Cmd::Ext("crispr-amplicon"), None, false)]),
        Item("BLAST This Sequence…", Cmd::Blast, None, false),
    ]));
    let go: Vec<Entry> = (0..9).map(|i| Item(["Tab 1", "Tab 2", "Tab 3", "Tab 4", "Tab 5", "Tab 6", "Tab 7", "Tab 8", "Tab 9"][i], Cmd::GoTab(i), a([Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9][i]), true)).collect();
    let alt_n = |k: Key| Some(Accel { key: k, shift: false, alt: true, ctrl_only: false, bare: false });
    v.push(("View", vec![
        Item("Next Tab", Cmd::NextTab, ctrl(Key::Tab, false), true), Item("Previous Tab", Cmd::PrevTab, ctrl(Key::Tab, true), true),
        Item("Command Box…", Cmd::Palette, a(Key::K), true), Item("Show or Hide Sidebar", Cmd::ToggleSidebar, a(Key::B), true), Item("New Bench", Cmd::NewBench, None, false), Sep,
        Sub("Go to Tab", go), Sep,
        Sub("Sequence Views", vec![
            Item("Overview (Map)", Cmd::SetLayout(0), alt_n(Key::Num1), true), Item("Map and Sequence", Cmd::SetLayout(1), None, false), Item("Sequence", Cmd::SetLayout(2), alt_n(Key::Num2), true),
            Item("Enzymes", Cmd::DockTab(Tab::Cuts), alt_n(Key::Num3), true), Item("Digest", Cmd::DockTab(Tab::Digest), alt_n(Key::Num4), true), Item("Primers", Cmd::DockTab(Tab::Primers), alt_n(Key::Num5), true),
            Item("Protein", Cmd::DockTab(Tab::Protein), alt_n(Key::Num6), true), Item("Features", Cmd::DockTab(Tab::Features), alt_n(Key::Num7), true), Item("History", Cmd::DockTab(Tab::History), alt_n(Key::Num8), true),
        ]),
        Sub("Show or Hide", vec![
            Item("Enzyme Sites", Cmd::Ext("toggle-enzymes"), None, false), Item("Other Names for the Same Site", Cmd::Ext("toggle-alts"), None, false),
            Item("Annotations on the Map", Cmd::Ext("toggle-annotations"), None, false), Item("Primers on the Map", Cmd::Ext("toggle-primers"), None, false), Sep,
            Item("Amino Acids under Coding Features", Cmd::Ext("toggle-aa"), None, false),
        ]),
    ]));
    v.push(("Window", vec![
        Item("Minimize", Cmd::Minimize, if mac { a(Key::M) } else { None }, false), Item("Zoom", Cmd::Zoom, None, false), Item("Full Screen", Cmd::Fullscreen, if mac { None } else { bare(Key::F11) }, !mac),
    ]));
    v.push(("Help", vec![
        Item("User Guide", Cmd::Help, bare(Key::F1), true), Item("Open Example: Cut and Run a Gel", Cmd::ExampleDigest, None, false), Item("Open Example: Carry Annotations Across", Cmd::ExampleTransfer, None, false),
        Item("Keyboard Shortcuts", Cmd::Shortcuts, a(Key::Slash), true), Item("Run Self-Test…", Cmd::SelfTest, None, false), Item("Check for Updates…", Cmd::CheckUpdates, None, false), Item("License", Cmd::License, None, false),
        Item("Crash Reports…", Cmd::Ext("crash-reports"), None, false), Item("About CloneBio", Cmd::About, None, false),
    ]));
    v
}

fn collect(entries: &[Entry], out: &mut Vec<(Cmd, Accel)>) {
    for e in entries { match e { Item(_, c, Some(ac), true) => out.push((c.clone(), *ac)), Sub(_, es) => collect(es, out), _ => {} } }
}

/// Shortcuts the real app also answers but does not show (`visible: false` in `main:electron/main.js`).
pub fn hidden() -> Vec<(Cmd, Accel)> {
    let shift = |k| Accel { key: k, shift: true, alt: false, ctrl_only: false, bare: false };
    let c = |k| Accel { key: k, shift: false, alt: false, ctrl_only: true, bare: false };
    vec![
        (Cmd::NextTab, shift(Key::CloseBracket)), (Cmd::PrevTab, shift(Key::OpenBracket)), (Cmd::NextTab, c(Key::PageDown)), (Cmd::PrevTab, c(Key::PageUp)),
    ]
}

/// What the menu needs to know to enable and disable its items.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts { pub has_tab: bool, pub has_seq: bool, pub can_undo: bool, pub can_redo: bool, pub many_benches: bool }

pub fn facts(app: &mut AppCtx) -> Facts {
    let has_tab = app.active.is_some();
    let wb = super::with_workbench(app, |w| (w.model.can_undo(), w.model.can_redo()));
    Facts { has_tab, has_seq: wb.is_some(), can_undo: wb.is_some_and(|x| x.0), can_redo: wb.is_some_and(|x| x.1), many_benches: app.benches.len() > 1 }
}

/// Whether a menu item can be used now (a Save with nothing to save is greyed). Editing items stay on: a text box may have the keyboard.
pub fn enabled(cmd: &Cmd, f: &Facts, typing: bool) -> bool {
    use Cmd::*;
    match cmd {
        Save | SaveAs | ExportFasta | Export(_) => f.has_seq,
        // with nothing open, Close hides the app on a Mac (as the red button does) and closes the window elsewhere
        CloseTab => true,
        NextTab | PrevTab => f.has_tab,
        InsertBases | CopyRc | CopyAa1 | CopyAa3 | Find | DetectFeatures | NewAnnotation | NewPrimer | ToggleTopology | Blast | SetLayout(_) | DockTab(_) => f.has_seq,
        Ext(n) if n.starts_with("crispr-") => f.has_seq,
        Undo => typing || f.can_undo,
        Redo => typing || f.can_redo,
        SelectAll => typing || f.has_seq,
        GoTab(_) => f.has_tab,
        _ => true,
    }
}

/// The editing commands go to whoever has the keyboard, the way the key would have: as events for a text box or the sequence view. On the
/// Mac the menu bar takes Cmd+C and the others before the window sees them, so the menu has to send them on.
/// Returns false when the command is not an editing one (or the view should do it: no text box, no event needed).
pub fn inject(ctx: &Context, cmd: &Cmd, clipboard: impl FnOnce() -> String) -> bool {
    use egui::Event;
    let typing = crate::views::workbench::typing_in_a_box(ctx);
    let key = |k: Key, shift: bool| {
        let m = Modifiers { command: true, shift, ..Modifiers::NONE };
        ctx.input_mut(|i| { i.events.push(Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: m }); i.events.push(Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers: m }); });
    };
    match cmd {
        Cmd::Copy => { ctx.input_mut(|i| i.events.push(Event::Copy)); true }
        Cmd::Cut => { ctx.input_mut(|i| i.events.push(Event::Cut)); true }
        Cmd::Paste => { let t = clipboard(); if !t.is_empty() { ctx.input_mut(|i| i.events.push(Event::Paste(t))); } else { crate::views::gelimage::clip::request_paste(); } true }
        Cmd::Undo if typing => { key(Key::Z, false); true }
        Cmd::Redo if typing => { key(Key::Z, true); true }
        Cmd::SelectAll if typing => { key(Key::A, false); true }
        Cmd::Minimize => { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); true }
        Cmd::Zoom => { let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m)); true }
        Cmd::Fullscreen => { let f = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!f)); true }
        _ => false,
    }
}

/// The system clipboard as text (the Mac menu's Paste; egui has no way to read it itself).
pub fn system_clipboard() -> String {
    use std::process::Command;
    let run = |c: &mut Command| c.output().ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok());
    if cfg!(target_os = "macos") { run(&mut Command::new("pbpaste")).unwrap_or_default() }
    else if cfg!(windows) { run(clonebio_host::fsutil::no_window(Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", "Get-Clipboard -Raw"]))).map(|t| t.strip_suffix("\r\n").or(t.strip_suffix('\n')).map(str::to_string).unwrap_or(t)).unwrap_or_default() }
    else { run(Command::new("wl-paste").arg("--no-newline")).or_else(|| run(Command::new("xclip").args(["-selection", "clipboard", "-o"]))).or_else(|| run(Command::new("xsel").args(["--clipboard", "--output"]))).unwrap_or_default() }
}

pub fn native_menu() -> bool { #[cfg(target_os = "macos")] { crate::macmenu::active() } #[cfg(not(target_os = "macos"))] { false } }

/// The keyboard: every shortcut of the table that is handled here. Shifted ones are tried first so `Ctrl+Shift+S` is not taken for `Ctrl+S`.
pub fn keys(ctx: &Context, app: &mut AppCtx) {
    let mut all = vec![];
    for (_, es) in menus() { collect(&es, &mut all); }
    all.extend(hidden());
    all.sort_by_key(|(_, a)| std::cmp::Reverse((a.shift as u8) + (a.alt as u8)));
    // a text box owns the plain keys; shortcuts with a modifier still work in it, except the ones a text box also uses
    let typing = crate::views::workbench::typing_in_a_box(ctx);
    // The system menu bar answers its own shortcuts before the window is ever told about the key (AppKit gives `performKeyEquivalent`
    // first refusal), so a Cmd key that still arrives here is one the menu did not take: either an item it has greyed out, or no menu
    // bar at all. Greyed items stay inert; everything else is answered here, which is what keeps the shortcuts working if the menu bar
    // ever fails to install. Handling them in both places cannot fire twice, because only one of the two is ever given the key.
    let native = native_menu();
    let greyed = native.then(|| facts(app));
    let mut seen = std::collections::HashSet::new();
    for (cmd, ac) in all {
        if typing && !(ac.bare || ac.ctrl_only || ac.alt || ac.shift || matches!(cmd, Cmd::Palette | Cmd::Open | Cmd::Save | Cmd::SaveAs | Cmd::New | Cmd::CloseTab | Cmd::Settings | Cmd::Shortcuts)) { continue }
        if !seen.insert(format!("{:?}{:?}", ac.key, ac.modifiers())) { continue }
        if let Some(f) = &greyed { if !enabled(&cmd, f, typing) { continue } }
        if ctx.input_mut(|i| i.consume_key(ac.modifiers(), ac.key)) { app.glue.queue.push(cmd); }
    }
    // F10 puts the keyboard on the in-window menu bar
    if !native_menu() && !cfg!(target_os = "macos") && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F10)) { bar_toggle(ctx); }
}


// ------------------------------------------------------------------------------------------------------------------------------
// The in-window menu bar (Windows and Linux; on a Mac the system menu bar is the only one). A persistent strip under the window's top
// edge, as Electron draws it there; the drop-down hangs directly under its title, is opaque, and sits above everything else.

/// Set by the screenshot harness so the bar can be looked at on a Mac.
pub static FORCE_BAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set by tests that check pixel positions measured on a Mac, where there is no in-window bar: with it set the bar is never drawn, so
/// those positions mean the same on Windows and Linux (where the 28px strip would push everything below it down).
pub static NO_BAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Height of the strip.
pub const BAR_H: f32 = 28.0;
const ROW_H: f32 = 26.0;

/// Whether the in-window bar is drawn at all.
pub fn bar_wanted() -> bool { !NO_BAR.load(std::sync::atomic::Ordering::Relaxed) && (FORCE_BAR.load(std::sync::atomic::Ordering::Relaxed) || (!cfg!(target_os = "macos") && !native_menu())) }

#[derive(Clone, Default)]
struct St { open: Option<usize>, sel: Option<usize>, sub: bool, sub_sel: Option<usize>, alt_down: bool, alt_used: bool }
fn st_id() -> egui::Id { egui::Id::new("clonebio-menubar") }
fn st_get(ctx: &Context) -> St { ctx.data(|d| d.get_temp::<St>(st_id())).unwrap_or_default() }
fn st_put(ctx: &Context, s: St) { ctx.data_mut(|d| d.insert_temp(st_id(), s)); }
fn bar_toggle(ctx: &Context) { let mut s = st_get(ctx); if s.open.is_some() { s = St { alt_down: s.alt_down, alt_used: s.alt_used, ..St::default() }; } else { s.open = Some(0); s.sel = None; } st_put(ctx, s); }

/// Screenshot harness: open menu `k`, with row `sub` selected and its flyout out.
pub fn harness_open(ctx: &Context, k: usize, sub: Option<usize>) { let k = k + cfg!(target_os = "macos") as usize; /* skip the Mac-only app menu: 0 is File */ st_put(ctx, St { open: Some(k), sel: sub, sub: sub.is_some(), sub_sel: None, ..St::default() }); }

/// One drawn row of a list.
#[derive(Clone)]
struct Row { label: String, cmd: Option<Cmd>, accel: String, enabled: bool, sub: Vec<Row>, is_sub: bool, sep: bool }
impl Row {
    fn sep() -> Row { Row { label: String::new(), cmd: None, accel: String::new(), enabled: false, sub: vec![], is_sub: false, sep: true } }
    fn live(&self) -> bool { !self.sep && self.enabled }
}

fn rows(es: &[Entry], f: &Facts, typing: bool, recent: &[String]) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    for e in es {
        match e {
            Sep => { if out.last().is_some_and(|r| !r.sep) { out.push(Row::sep()); } }
            Item(label, cmd, ac, _) => out.push(Row { label: label.to_string(), cmd: Some(cmd.clone()), accel: ac.map(|a| a.win_text()).unwrap_or_default(), enabled: enabled(cmd, f, typing), sub: vec![], is_sub: false, sep: false }),
            Sub(label, es) => out.push(Row { label: label.to_string(), cmd: None, accel: String::new(), enabled: true, sub: rows(es, f, typing, recent), is_sub: true, sep: false }),
            Role(_) => {}
            Recent => {
                let mut sub = vec![];
                if recent.is_empty() { sub.push(Row { label: "No Recent Files".into(), cmd: None, accel: String::new(), enabled: false, sub: vec![], is_sub: false, sep: false }); }
                else {
                    for (i, p) in recent.iter().enumerate() {
                        let name = std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        sub.push(Row { label: name, cmd: Some(Cmd::OpenRecent(i)), accel: String::new(), enabled: true, sub: vec![], is_sub: false, sep: false });
                    }
                    sub.push(Row::sep());
                    sub.push(Row { label: "Clear Menu".into(), cmd: Some(Cmd::ClearRecent), accel: String::new(), enabled: true, sub: vec![], is_sub: false, sep: false });
                }
                out.push(Row { label: "Open Recent".into(), cmd: None, accel: String::new(), enabled: true, sub, is_sub: true, sep: false });
            }
        }
    }
    while out.last().is_some_and(|r| r.sep) { out.pop(); }
    out
}

/// A filled right-pointing triangle (the submenu arrow), drawn, because the bundled fonts have no arrow glyph.
fn arrow(painter: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    crate::icons::round_fill(painter, &[egui::pos2(c.x - 2.5, c.y - 4.0), egui::pos2(c.x - 2.5, c.y + 4.0), egui::pos2(c.x + 3.0, c.y)], color, 0.6);
}

fn mnemonic(name: &str) -> Option<Key> {
    Some(match name.chars().next()?.to_ascii_uppercase() { 'F' => Key::F, 'E' => Key::E, 'S' => Key::S, 'T' => Key::T, 'V' => Key::V, 'W' => Key::W, 'H' => Key::H, _ => return None })
}

/// Draw one list in its own opaque area at `pos`. Returns its rectangle, the row clicked, and the row the pointer is on.
fn list(ctx: &Context, id: &str, pos: egui::Pos2, rs: &[Row], sel: Option<usize>, p: &crate::theme::Palette) -> (Rect, Option<usize>, Option<(usize, Rect)>) {
    use crate::theme;
    let probe = ctx.fonts_mut(|f| {
        let mut w = |t: &str, font: egui::FontId| f.layout_no_wrap(crate::widgets::glyphs(t), font, egui::Color32::WHITE).size().x;
        rs.iter().filter(|r| !r.sep).map(|r| (w(&r.label, theme::font(13.0))) + if r.accel.is_empty() { 0.0 } else { 28.0 + w(&r.accel, theme::font(12.0)) } + if r.is_sub { 18.0 } else { 0.0 }).fold(0.0f32, f32::max)
    });
    let width = (probe + 2.0 * 14.0 + 8.0).max(190.0).ceil();
    let height: f32 = 8.0 + rs.iter().map(|r| if r.sep { 9.0 } else { ROW_H }).sum::<f32>();
    let rect = Rect::from_min_size(pos, egui::vec2(width, height));
    let (mut clicked, mut hovered) = (None, None);
    egui::Area::new(egui::Id::new(("menu-list", id))).order(egui::Order::Tooltip).fixed_pos(pos).interactable(true).show(ctx, |ui| {
        ui.set_clip_rect(rect.expand(40.0));
        ui.painter().add(theme::shadow_menu().as_shape(rect, egui::CornerRadius::same(8)));
        ui.painter().rect(rect, egui::CornerRadius::same(8), p.panel, egui::Stroke::new(1.0_f32, p.ctl_line), egui::StrokeKind::Inside);
        let mut y = rect.min.y + 4.0;
        for (i, r) in rs.iter().enumerate() {
            if r.sep { let yy = (y + 4.5).round(); ui.painter().line_segment([egui::pos2(rect.min.x + 8.0, yy), egui::pos2(rect.max.x - 8.0, yy)], egui::Stroke::new(1.0_f32, p.line)); y += 9.0; continue }
            let rr = Rect::from_min_size(egui::pos2(rect.min.x + 4.0, y), egui::vec2(width - 8.0, ROW_H));
            let resp = ui.interact(rr, egui::Id::new(("menu-row", id, i)), if r.enabled { egui::Sense::click() } else { egui::Sense::hover() });
            if resp.hovered() { hovered = Some((i, rr)); }
            if r.enabled && resp.clicked() && !r.is_sub { clicked = Some(i); }
            if r.enabled && (sel == Some(i) || resp.hovered()) { ui.painter().rect_filled(rr, egui::CornerRadius::same(5), theme::mix(p.ink, 10.0, p.panel)); }
            let ink = if r.enabled { p.ink } else { theme::mix(p.muted, 60.0, p.panel) };
            let g = crate::widgets::text_galley(ui.painter(), &r.label, theme::font(13.0), ink);
            ui.painter().galley(egui::pos2(rr.min.x + 10.0, (rr.center().y - g.size().y / 2.0).round()), g, egui::Color32::PLACEHOLDER);
            if r.is_sub { arrow(ui.painter(), egui::pos2(rr.max.x - 12.0, rr.center().y), ink); }
            else if !r.accel.is_empty() {
                let g = crate::widgets::text_galley(ui.painter(), &r.accel, theme::font(12.0), if r.enabled { p.muted } else { theme::mix(p.muted, 60.0, p.panel) });
                ui.painter().galley(egui::pos2((rr.max.x - 10.0 - g.size().x).round(), (rr.center().y - g.size().y / 2.0).round()), g, egui::Color32::PLACEHOLDER);
            }
            y += ROW_H;
        }
    });
    (rect, clicked, hovered)
}

/// The menu bar strip and whatever drop-down is open. Call before the panels so the strip takes the top of the window.
pub fn bar(ctx: &Context, app: &mut AppCtx, p: &'static crate::theme::Palette) {
    use crate::theme;
    if !bar_wanted() { return }
    let f = facts(app);
    let typing = crate::views::workbench::typing_in_a_box(ctx);
    let recent: Vec<String> = app.glue.native.as_ref().map(|n| n.host.recent().into_iter().filter(|q| std::path::Path::new(q).exists()).collect()).unwrap_or_default();
    let all = menus();
    let mut st = st_get(ctx);
    let modal = app.glue.modal.is_some();
    // Alt: a tap of Alt alone takes the bar; Alt with a letter opens that menu
    let (alt, keyed) = ctx.input(|i| (i.modifiers.alt, i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))));
    if alt && !st.alt_down { st.alt_used = false; }
    if alt && keyed { st.alt_used = true; }
    if !alt && st.alt_down && !st.alt_used && !modal { if st.open.is_some() { st = St::default(); } else { st.open = Some(0); st.sel = None; st.sub = false; } }
    st.alt_down = alt;
    if !modal {
        for (k, (name, _)) in all.iter().enumerate() {
            if let Some(key) = mnemonic(name) { if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, key)) { st.open = Some(k); st.sel = None; st.sub = false; st.alt_used = true; } }
        }
    }
    let show_marks = alt || st.open.is_some();
    // the strip
    let mut title_rects: Vec<Rect> = vec![];
    egui::TopBottomPanel::top("menubar").exact_height(BAR_H).show_separator_line(false).frame(egui::Frame::NONE.fill(p.bar)).show(ctx, |ui| {
        let r = ui.max_rect();
        ui.painter().line_segment([egui::pos2(r.min.x, r.max.y - 0.5), egui::pos2(r.max.x, r.max.y - 0.5)], egui::Stroke::new(1.0_f32, p.line));
        let drag = ui.interact(r, egui::Id::new("menubar-drag"), egui::Sense::click_and_drag());
        if drag.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
        if drag.double_clicked() { let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m)); }
        let mut x = r.min.x + 6.0;
        for (k, (name, _)) in all.iter().enumerate() {
            let g = crate::widgets::text_galley(ui.painter(), name, theme::font(13.0), p.ink);
            let tr = Rect::from_min_size(egui::pos2(x, r.min.y + 2.0), egui::vec2((g.size().x + 20.0).round(), BAR_H - 5.0));
            let resp = ui.interact(tr, egui::Id::new(("menubar-title", k)), egui::Sense::click());
            let on = st.open == Some(k);
            if resp.clicked() { if on { st = St { alt_down: st.alt_down, alt_used: st.alt_used, ..St::default() }; } else { st.open = Some(k); st.sel = None; st.sub = false; } }
            else if resp.hovered() && st.open.is_some() && !on && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) { st.open = Some(k); st.sel = None; st.sub = false; }
            let on = st.open == Some(k);
            if on || resp.hovered() { ui.painter().rect_filled(tr, egui::CornerRadius::same(5), theme::mix(p.ink, if on { 14.0 } else { 8.0 }, p.bar)); }
            let gp = egui::pos2((tr.min.x + 10.0).round(), (tr.center().y - g.size().y / 2.0).round());
            if show_marks {
                if let Some(c) = name.chars().next() {
                    let cw = crate::widgets::text_galley(ui.painter(), &c.to_string(), theme::font(13.0), p.ink).size().x;
                    let yy = gp.y + g.size().y - 1.0;
                    ui.painter().line_segment([egui::pos2(gp.x, yy), egui::pos2(gp.x + cw, yy)], egui::Stroke::new(1.0_f32, p.ink));
                }
            }
            ui.painter().galley(gp, g, egui::Color32::PLACEHOLDER);
            title_rects.push(tr);
            x = tr.max.x;
        }
    });
    let Some(k) = st.open else { st_put(ctx, st); return };
    let top = &all[k].1;
    let main = rows(top, &f, typing, &recent);
    let anchor = egui::pos2(title_rects[k].min.x, title_rects[k].max.y + 3.0);
    // keyboard
    if !modal {
        let cur: Vec<Row> = if st.sub { st.sel.and_then(|i| main.get(i)).map(|r| r.sub.clone()).unwrap_or_default() } else { main.clone() };
        let cur_sel = if st.sub { st.sub_sel } else { st.sel };
        let step = |from: Option<usize>, d: i32| -> Option<usize> {
            let n = cur.len() as i32; if n == 0 { return None }
            let mut i = from.map_or(if d > 0 { -1 } else { n }, |v| v as i32);
            for _ in 0..n { i = (i + d).rem_euclid(n); if cur[i as usize].live() { return Some(i as usize) } }
            None
        };
        let (down, up, left, right, enter, esc) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowLeft), i.consume_key(Modifiers::NONE, Key::ArrowRight), i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape)));
        let n = all.len();
        if down { let s = step(cur_sel, 1); if st.sub { st.sub_sel = s; } else { st.sel = s; } }
        if up { let s = step(cur_sel, -1); if st.sub { st.sub_sel = s; } else { st.sel = s; } }
        if left { if st.sub { st.sub = false; st.sub_sel = None; } else { st.open = Some((k + n - 1) % n); st.sel = None; } }
        if right {
            if !st.sub && st.sel.and_then(|i| main.get(i)).is_some_and(|r| r.is_sub && r.enabled) { st.sub = true; st.sub_sel = main[st.sel.unwrap()].sub.iter().position(|r| r.live()); }
            else if !st.sub { st.open = Some((k + 1) % n); st.sel = None; }
        }
        if esc { if st.sub { st.sub = false; st.sub_sel = None; } else { st = St { alt_down: st.alt_down, alt_used: st.alt_used, ..St::default() }; } }
        if enter {
            let target = if st.sub { st.sel.and_then(|i| main.get(i)).and_then(|r| cur_sel.and_then(|j| r.sub.get(j))) } else { cur_sel.and_then(|i| main.get(i)) };
            if let Some(r) = target.cloned() {
                if r.is_sub && r.enabled { st.sub = true; st.sub_sel = r.sub.iter().position(|x| x.live()); }
                else if r.live() { if let Some(c) = r.cmd { app.glue.queue.push(c); } st = St { alt_down: st.alt_down, alt_used: st.alt_used, ..St::default() }; }
            }
        }
    }
    let Some(k) = st.open else { st_put(ctx, st); return };
    if k >= all.len() { st_put(ctx, St::default()); return }
    let main = rows(&all[k].1, &f, typing, &recent);
    let anchor = if title_rects.get(k).is_some() { egui::pos2(title_rects[k].min.x, title_rects[k].max.y + 3.0) } else { anchor };
    let mut rects = vec![Rect::from_min_max(title_rects[k].min, title_rects[k].max)];
    let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    let (r0, c0, h0) = list(ctx, "main", anchor, &main, st.sel, p);
    rects.push(r0);
    let mut chosen: Option<Row> = c0.and_then(|i| main.get(i).cloned());
    if let Some((i, rr)) = h0 {
        if moved { st.sel = Some(i); if main[i].is_sub && main[i].enabled { if !st.sub { st.sub_sel = None; } st.sub = true; } else { st.sub = false; st.sub_sel = None; } }
        let _ = rr;
    }
    if st.sub {
        if let Some(i) = st.sel {
            if let Some(row) = main.get(i).filter(|r| r.is_sub) {
                // the flyout starts at the right edge of the list, level with its row
                let mut y = r0.min.y + 4.0; for r in &main[..i] { y += if r.sep { 9.0 } else { ROW_H }; }
                let (r1, c1, h1) = list(ctx, "sub", egui::pos2(r0.max.x - 2.0, y - 4.0), &row.sub, st.sub_sel, p);
                rects.push(r1);
                if let Some(j) = c1 { chosen = row.sub.get(j).cloned(); }
                if let Some((j, _)) = h1 { if moved { st.sub_sel = Some(j); } }
            }
        }
    }
    // a click anywhere else, or on a command, closes the menu
    let outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|q| !rects.iter().any(|r| r.expand(1.0).contains(q)));
    let reset = St { alt_down: st.alt_down, alt_used: st.alt_used, ..St::default() };
    if let Some(r) = chosen { if let Some(c) = r.cmd { app.glue.queue.push(c); } st_put(ctx, reset); }
    else if outside { st_put(ctx, reset); }
    else { st_put(ctx, st); }
    ctx.request_repaint();
}

#[allow(dead_code)]
fn _unused(_: &GlueState) {}
