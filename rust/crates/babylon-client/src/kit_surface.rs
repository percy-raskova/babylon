//! The client's side of using a kit part: declaring a kit tree and installing the kit.
//!
//! Kit parts live in `babylon_interface` and cannot carry a `DeclaredSurface`
//! themselves. A screen that spawns a kit tree puts `KitSurface` on its root, and
//! `KitClientPlugin` gives the tree's text and images their declaration.

mod declare;
mod plugin;
#[cfg(test)]
pub(crate) mod support;

pub use declare::KitSurface;
pub use plugin::KitClientPlugin;
