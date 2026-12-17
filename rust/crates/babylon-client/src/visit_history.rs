//! Client-local, descriptor-only navigation between the existing native reading surfaces.

mod controls;
mod history;
pub(crate) mod position;
mod runtime;

#[cfg(test)]
pub(crate) use controls::NavigationButton;
pub(crate) use controls::{spawn, NavigationAction};
pub(crate) use history::{NavigationHistory, Panel};
pub(crate) use runtime::VisitHistoryPlugin;
