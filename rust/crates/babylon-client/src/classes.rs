//! The Classes workspace: the class hypergraph of Wayne County (ADR342).
//!
//! `plugin` holds the entry to the workspace and the root of its scene. `mapping` turns
//! one committed reading into the nodes and the hyperedges to draw. `scene` draws them in
//! 3D where the layout of `crate::class_layout` puts them, with the widths, colours, particles,
//! tendrils, webs and breath that `visuals` maps from the reading's figures and `living`
//! draws. `labels` names each node, or says why no graph shows. `drawn` holds the labels
//! back until the renderer has drawn the parts for the first time. `tooltip` gives each label
//! the tooltip of its node, and a class the way to its wiki page.

mod callouts;
pub(crate) mod day;
mod day_sheet;
mod day_words;
mod drawn;
mod homes;
pub(crate) mod labels;
mod living;
pub(crate) mod mapping;
mod members_band;
mod plugin;
mod ropes;
pub(crate) mod scene;
pub(crate) mod standing;
mod survival;
pub(crate) mod things;
mod ties;
mod ties_read;
mod tooltip;
pub(crate) mod topology;
mod topology_card;
mod visuals;
mod web;
pub(crate) mod wells;
mod with_us;

pub(crate) use labels::{overlay, pinned, set_box};
#[cfg(test)]
pub(crate) use plugin::support;
pub(crate) use plugin::ClassesScene;
pub(crate) use plugin::OPEN_LABEL;
pub use plugin::{ClassesCommand, ClassesPlugin};
