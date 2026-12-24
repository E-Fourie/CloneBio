//! Shared application state: tabs, benches, sidebar, theme, toasts. Views get `&mut AppCtx` in `View::ui`.
use crate::{theme::ThemeMode, view::{Placeholder, View, ViewKind}, widgets::Toasts};
use clonebio_core::formats::Doc;
use eframe::egui::Color32;
use std::collections::HashMap;

pub type TabId = u64;

/// A bench (the CSS calls it a space): a named, coloured group of tabs. The sidebar tints itself with the bench colour.
#[derive(Clone, Debug)]
pub struct Bench { pub id: u64, pub name: String, pub color: Color32 }

/// `hsl(h s% l%)` as the stylesheet writes bench colours.
pub fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let (s, l) = (s / 100.0, l / 100.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    Color32::from_rgb(((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8)
}
/// The default bench colour, `--space-c: hsl(172 55% 52%)`.
pub fn default_bench_color() -> Color32 { hsl(172.0, 55.0, 52.0) }

/// One open item. The view is `Option` only so the shell can take it out while it draws (so the view can hold `&mut AppCtx`).
pub struct Tab {
    pub id: TabId,
    pub bench: u64,
    pub pinned: bool,
    pub kind: ViewKind,
    pub view: Option<Box<dyn View>>,
    /// Cached from the view after each draw, so the sidebar can show them without borrowing the view.
    pub title: String,
    pub meta: String,
    pub icon: crate::icons::Icon,
    pub dirty: bool,
}

/// A view constructor, given the document (if any) the tab is opened with.
pub type MakeView = fn(Option<Doc>) -> Box<dyn View>;

pub struct AppCtx {
    pub tabs: Vec<Tab>,
    pub active: Option<TabId>,
    pub benches: Vec<Bench>,
    pub active_bench: u64,
    pub sidebar_open: bool,
    pub theme_mode: ThemeMode,
    /// Resolved from `theme_mode` and the OS each frame.
    pub dark: bool,
    pub toasts: Toasts,
    /// Text of the status line under the stage (`.wb-status`). A view sets it each frame, the shell clears it.
    pub status: String,
    pub palette_open: bool,
    pub folder_open: bool,
    pub next_id: TabId,
    /// Tm reaction conditions and the NCBI contact e-mail (Settings), read by the tool panes.
    pub tm_conditions: serde_json::Value,
    pub ncbi_email: String,
    pub glue: crate::glue::GlueState,
    /// The sidebar's picked tabs and the drag in progress (`sidebar_sel`).
    pub sel: crate::sidebar_sel::SidebarSel,
    makers: HashMap<ViewKind, MakeView>,
    /// The tab last in use on each bench, which comes back when you return to it (`spaceOf(id).last`).
    last_tab: HashMap<u64, TabId>,
}

impl Default for AppCtx {
    fn default() -> Self {
        let mut a = AppCtx {
            tabs: vec![], active: None,
            benches: vec![Bench { id: 1, name: "Bench".into(), color: default_bench_color() }],
            active_bench: 1, sidebar_open: true, theme_mode: ThemeMode::System, dark: false, toasts: Toasts::default(),
            status: String::new(), palette_open: false, folder_open: false, next_id: 1, tm_conditions: serde_json::to_value(clonebio_core::thermo::load_conditions(None)).unwrap_or_default(), ncbi_email: String::new(), glue: Default::default(), sel: Default::default(), makers: HashMap::new(), last_tab: HashMap::new(),
        };
        crate::views::register_all(&mut a);
        a
    }
}

impl AppCtx {
    /// Plug a real view in for a kind. Until you do, tabs of that kind show a [`Placeholder`].
    pub fn register_view(&mut self, kind: ViewKind, make: MakeView) { self.makers.insert(kind, make); }

    pub fn bench(&self) -> &Bench { self.benches.iter().find(|b| b.id == self.active_bench).unwrap_or(&self.benches[0]) }

    /// Open a new tab of `kind` (with a document if you have one) on the current bench and focus it.
    pub fn open(&mut self, kind: ViewKind, doc: Option<Doc>) -> TabId {
        let view: Box<dyn View> = match self.makers.get(&kind) { Some(m) => m(doc), None => Box::new(Placeholder::new(kind, doc)) };
        self.open_view(kind, view)
    }
    /// Open a tab around a view you built yourself (the screenshot scenes use this to open a view in a prepared state).
    pub fn open_view(&mut self, kind: ViewKind, view: Box<dyn View>) -> TabId {
        let id = self.next_id; self.next_id += 1;
        let (title, meta, icon, dirty) = (view.title(), view.meta(), view.icon(), view.dirty());
        self.tabs.push(Tab { id, bench: self.active_bench, pinned: false, kind, view: Some(view), title, meta, icon, dirty });
        self.active = Some(id);
        id
    }
    /// Open a tab of `kind` around a view you built yourself (the screenshot scenes use this to set a view up).
    pub fn open_with_view(&mut self, kind: ViewKind, view: Box<dyn View>) -> TabId {
        let id = self.next_id; self.next_id += 1;
        let (title, meta, icon, dirty) = (view.title(), view.meta(), view.icon(), view.dirty());
        self.tabs.push(Tab { id, bench: self.active_bench, pinned: false, kind, view: Some(view), title, meta, icon, dirty });
        self.active = Some(id);
        id
    }
    /// Open a document as a sequence tab.
    pub fn open_doc(&mut self, doc: Doc) -> TabId { self.open(ViewKind::Sequence, Some(doc)) }
    /// Open (or focus, if already open on this bench) a tool.
    pub fn open_tool(&mut self, kind: ViewKind) {
        if let Some(t) = self.tabs.iter().find(|t| t.kind == kind && t.bench == self.active_bench) { self.active = Some(t.id); } else { self.open(kind, None); }
    }
    pub fn close(&mut self, id: TabId) {
        let here: Vec<TabId> = self.tabs_here().map(|t| t.id).collect();
        let at = here.iter().position(|&x| x == id);
        self.tabs.retain(|t| t.id != id);
        if self.active == Some(id) { self.active = at.and_then(|i| { let rest: Vec<TabId> = self.tabs_here().map(|t| t.id).collect(); rest.get(i.min(rest.len().saturating_sub(1))).copied() }); }
    }
    /// Tabs of the current bench, in sidebar order.
    pub fn tabs_here(&self) -> impl Iterator<Item = &Tab> { self.tabs.iter().filter(|t| t.bench == self.active_bench) }
    pub fn active_tab(&self) -> Option<&Tab> { self.active.and_then(|id| self.tabs.iter().find(|t| t.id == id)) }
    pub fn new_bench(&mut self) {
        self.remember_tab();
        let id = self.benches.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        // `BENCH_COLOURS[(spaces.length * 3 + 7) % 16]` and `'Bench ' + (spaces.length + 1)` of `app.js`
        const COLORS: [(f32, f32, f32); 16] = [(0.0, 62.0, 60.0), (20.0, 70.0, 57.0), (40.0, 78.0, 54.0), (60.0, 62.0, 50.0), (85.0, 45.0, 52.0), (120.0, 36.0, 52.0), (150.0, 42.0, 48.0), (172.0, 55.0, 52.0),
            (190.0, 60.0, 50.0), (205.0, 66.0, 56.0), (225.0, 62.0, 62.0), (245.0, 58.0, 66.0), (265.0, 52.0, 66.0), (290.0, 46.0, 62.0), (310.0, 52.0, 62.0), (330.0, 62.0, 62.0)];
        let c = COLORS[(self.benches.len() * 3 + 7) % 16];
        let name = format!("Bench {}", self.benches.len() + 1);
        self.benches.push(Bench { id, name, color: hsl(c.0, c.1, c.2) });
        self.active_bench = id;
        let first = self.tabs_here().next().map(|t| t.id);
        self.active = first;
    }
    /// Note the tab in use on the bench on show, before leaving it.
    fn remember_tab(&mut self) {
        if let Some(t) = self.active { if self.tabs_here().any(|x| x.id == t) { self.last_tab.insert(self.active_bench, t); } }
    }
    pub fn switch_bench(&mut self, id: u64) {
        if id == self.active_bench { return }
        self.remember_tab();
        self.active_bench = id;
        let last = self.last_tab.get(&id).copied().filter(|l| self.tabs_here().any(|t| t.id == *l));
        self.active = last.or_else(|| self.tabs_here().next().map(|t| t.id));
    }
    /// Show a toast (see `widgets::Toasts`).
    pub fn toast(&mut self, msg: impl Into<String>) { self.toasts.push(msg); }
    pub fn toggle_sidebar(&mut self) { self.sidebar_open = !self.sidebar_open; }
}
