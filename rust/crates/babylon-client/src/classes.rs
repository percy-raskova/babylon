//! The Classes workspace: the class hypergraph of Wayne County (ADR342).
//!
//! [`plugin`] holds the entry to the workspace and the root of its scene. [`mapping`] turns
//! one committed reading into the nodes and the hyperedges to draw. [`scene`] draws them in
//! 3D where the layout of `crate::class_layout` puts them. [`labels`] names each node, or
//! says why no graph shows. [`drawn`] holds the labels back until the renderer has drawn the
//! parts for the first time.

mod drawn;
mod labels;
pub(crate) mod mapping;
mod plugin;
pub(crate) mod scene;

#[cfg(test)]
pub(crate) use plugin::support;
pub(crate) use plugin::ClassesScene;
pub(crate) use plugin::OPEN_LABEL;
pub use plugin::{ClassesCommand, ClassesPlugin};
