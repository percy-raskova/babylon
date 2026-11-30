//! The kit: the interface's widgets, each built from the theme.

pub mod card;
pub mod chip;
pub mod hud_bar;
pub mod key;
pub mod key_hints;
pub mod missing_state;
pub mod plate;
pub mod plugin;
pub mod ramp_rule;
#[cfg(test)]
pub(crate) mod test_support;
pub mod view_badge;
pub mod well;

pub use card::{Card, CardBody, CardNameplate, CardSlots};
pub use chip::Chip;
pub use hud_bar::{HudBar, HudBarSlots, ViewBadgeSlot};
pub use key::{Key, KeyKind};
pub use key_hints::{KeyCap, KeyHint, KeyHints};
pub use missing_state::MissingState;
pub use plate::Plate;
pub use plugin::KitPlugin;
pub use ramp_rule::RampRule;
pub use view_badge::ViewBadge;
pub use well::Well;
