//! The client's state tree: which screen, title page, launch mode, overlay and popover shows.
//!
//! One `Navigate` message carries each intent to move in the tree. One reducer
//! allows or refuses it. Nothing outside this module writes a `NextState`
//! (rule UI-02 of `docs/agents/client-interface.md`).

mod god_mode;
mod intent;
mod place;
mod plugin;
mod reach;
mod reducer;
mod snapshot;
mod state;
mod table;
mod view;

#[cfg(test)]
mod perspective_tests;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
pub(crate) mod support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;
#[cfg(test)]
mod workspace_tests;

pub use god_mode::GodMode;
pub use intent::{Navigate, PopoverKind, TitlePage};
pub use place::Place;
pub use plugin::NavigationPlugin;
pub use reach::Reach;
pub use reducer::{NavigationRefusals, NavigationSet, Refusal};
pub use snapshot::NavigationSnapshot;
pub use state::{
    CirculationRail, ClassesPlate, ClassesRail, Comparing, Launch, MapLevel, MapRail, MarketPlate,
    MarketRail, OrganizerInspector, Overlay, Perspective, Popover, ProductionRail, Screen,
    TitleMenu, Workspace, WorldLive,
};
pub use view::Navigation;
