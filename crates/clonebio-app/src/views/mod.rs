//! The native views, one module per view, grouped. Each group has a registration line in `register_all`.
use crate::{state::AppCtx, view::ViewKind};

pub mod align;
pub mod cells;
pub mod crispr;
pub mod design;
pub mod gel;
pub mod gelimage;
pub mod seqview;
pub mod structure;
pub mod tools;
pub mod workbench;

/// Plug every built view into the application state. One line per view or group.
pub fn register_all(ctx: &mut AppCtx) {
    align::register(ctx);
    gel::register(ctx);
    gelimage::register(ctx);
    ctx.register_view(ViewKind::Cells, cells::cellcount::make);
    // The workbench is the Sequence window; seqview's map and sequence panes are to be plugged into its stage (see PLAN.md).
    workbench::register(ctx);
    tools::register(ctx);
    ctx.register_view(ViewKind::Structure, structure::make);
}
