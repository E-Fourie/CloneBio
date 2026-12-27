//! The sequence workbench's drawing and editing views: the plasmid map, the sequence rows, and the edit, annotation and insert windows.
//!
//! * [`editor`]     document + undo history + selection + edit plans (no drawing; all logic is `clonebio_core`)
//! * [`scene_paint`] paints a core `Scene` with egui
//! * [`map_view`]   `map-view.js`
//! * [`sequence_view`] `sequence-view.js`
//! * [`dialogs`]    `edit-dialog.js`, `feature-dialog.js`, `insert-dialog.js`
//! * [`workbench`]  a `View` that puts them together (map / map and sequence / sequence) for tabs of kind `Sequence`
pub mod demo;
pub mod dialogs;
pub mod editor;
pub mod live_map;
pub mod map_view;
pub mod scene_paint;
pub mod sequence_view;
pub mod stage;
pub mod workbench;

use editor::Range;

/// An enzyme site to mark (`setSites`): where each strand is cut, the recognition stretch, and how many sites the enzyme has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Site {
    pub name: String,
    /// Other enzymes that cut the same place, shown after the name.
    pub others: Vec<String>,
    /// Boundary (number of bases before the cut) on the top and the bottom strand.
    pub cut_top: i64,
    pub cut_bottom: i64,
    /// The recognition stretch `[from, to)`, shaded across both strands while the site is lit.
    pub from: Option<i64>,
    pub to: i64,
    pub count: usize,
    pub unique: bool,
}
impl Site {
    /// The name as written in the labels: `siteName` of map-view.js.
    pub fn label(&self) -> String { if self.others.is_empty() { self.name.clone() } else { format!("{} {}", self.name, self.others.join(" ")) } }
}

/// What the person typed or did to the text.
#[derive(Clone, Debug, PartialEq)]
pub enum EditAction { Insert(String), Paste(String), Delete(i32), Cut, Copy }

/// What a pane tells its owner (`onSelect`, `onEdit`, `onEditFeature` of the JS views).
#[derive(Clone, Debug, PartialEq)]
pub enum PaneEvent {
    /// A new selection or caret; `None` clears it.
    Select(Option<Range>),
    /// A feature was clicked: its id, the range to select and whether Shift was held.
    Feature { id: i64, range: Range, shift: bool },
    /// An enzyme name was clicked.
    Site { pos: i64, name: String, shift: bool },
    EditFeature(i64),
    /// Left or Right on the map: the previous (-1) or next (1) annotation.
    Step(i64),
    Edit(EditAction),
}

/// One aligned read as the panes draw it (`tracks.fromRows` plus a name): `cells[i]` is the read's base at reference base i.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ReadTrack { pub name: String, pub covered: (usize, usize), pub cells: Vec<char>, pub ins: Vec<usize> }
