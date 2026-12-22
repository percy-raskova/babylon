//! Nested tooltips, in the manner of Victoria 3.
//!
//! An entity with a [`TooltipAnchor`] opens a box when the pointer rests on it.
//! The box locks when the pointer stays on it or its anchor, or at once on a
//! middle click; a locked box shows the selected frame, and an anchor inside it
//! opens the next box. The stack is at most [`TooltipTiming::max_layers`] deep:
//! an anchor inside the last box carries [`AnchorReach::Page`] and a click on it
//! writes [`TooltipPageRequested`]. A click on an anchor in any box writes the
//! same message, so a player can always go straight to the page.
//!
//! The kit knows nothing of what a key stands for. When a box opens it writes
//! [`TooltipBodyRequested`] with the box's body; the application fills the body
//! in the same update, after [`TooltipSystems::Step`].
//!
//! A box never covers the anchor it opened from while a side of the anchor has
//! room for it: it opens under the anchor, else above it, else beside it, one
//! small step away, so the pointer reaches the box before the close delay ends.
//! Its size is known only after layout, so a box is hidden until two updates
//! measure the same size. Where no side has room, the box stands over its
//! anchor, and a click on the box where a covered link lies asks for that link's
//! page.
//!
//! A box is a UI root: it is drawn on the default UI camera. Give its root a
//! target camera on `Added<TooltipBox>` where an application has several.

mod stack;
#[cfg(test)]
mod tests;
mod widget;

pub use stack::{
    AnchorPlace, Change, Hover, HoveredAnchor, Layer, LayerPhase, TooltipStack, TooltipTiming,
};
pub(crate) use widget::{place_tooltips, request_page_on_click, step_tooltips};
pub use widget::{
    tooltip_line, AnchorReach, TooltipAnchor, TooltipBodyRequested, TooltipBox, TooltipKey,
    TooltipPageRequested, TooltipSettings, TooltipState, TooltipSystems,
};
