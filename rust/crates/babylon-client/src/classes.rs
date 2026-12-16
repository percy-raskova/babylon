//! The Classes workspace: the class hypergraph of Wayne County (ADR342).
//!
//! [`plugin`] holds the entry to the workspace and the root of its scene. [`mapping`] turns
//! one committed reading into the nodes and the hyperedges to draw. [`scene`] draws them in
//! 3D where the layout of `crate::class_layout` puts them. [`labels`] names each node, or
//! says why no graph shows. [`drawn`] holds the labels back until the renderer has drawn the
//! parts for the first time. [`tooltip`] gives each label the tooltip of its node, and a class
//! the way to its wiki page.

mod drawn;
mod labels;
pub(crate) mod mapping;
mod plugin;
pub(crate) mod scene;
mod tooltip;

#[cfg(test)]
pub(crate) use plugin::support;
pub use plugin::{ClassesCommand, ClassesPlugin};
pub(crate) use plugin::{ClassesScene, KNOWN_ONLY_REFUSAL};
