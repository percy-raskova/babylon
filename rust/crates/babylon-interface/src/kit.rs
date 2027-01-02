//! The kit: the interface's widgets, each built from the theme.
//!
//! Keyboard focus follows one rule: a widget carries a `TabIndex` only, and the
//! page root or an overlay's plate owns the `TabGroup`. A key outside a tab
//! group cannot take keyboard focus.

pub mod card;
pub mod card_face;
pub mod card_motion;
pub mod card_table;
pub mod chip;
pub mod columns;
mod cut_part;
pub mod dialog;
pub mod first_focus;
pub mod hud_bar;
pub mod imperial_rent;
pub mod key;
pub mod key_hints;
pub mod link;
pub mod menu_list;
pub mod missing_state;
pub mod plate;
pub mod plugin;
pub mod ramp_rule;
pub mod setting_row;
pub mod table_row;
#[cfg(test)]
pub(crate) mod test_support;
pub mod tooltip;
pub mod view_badge;
pub mod well;

pub use card::{Card, CardBody, CardFooter, CardNameplate, CardSlots, CardSpec};
pub use card_face::{
    CardDrawing, CardFaceSpec, Press, Stroke, CARD_HEIGHT, CARD_STRIP, CARD_WIDTH,
};
pub use card_motion::{CardCue, CardMotion, Gait, Motion, Pose};
pub use chip::Chip;
pub use columns::{Column, Columns};
pub use cut_part::PartState;
pub use dialog::{
    DialogBackdrop, DialogRoot, DialogSeverity, DialogStatus, MenuDialogSlots, MenuDialogSpec,
    StatementDialogSlots, StatementDialogSpec,
};
pub use first_focus::FirstFocus;
pub use hud_bar::{HudBar, HudBarSlots, ViewBadgeSlot};
pub use imperial_rent::{imperial_rent, ImperialRent};
pub use key::{Key, KeyKind};
pub use key_hints::{KeyCap, KeyHint, KeyHints};
pub use link::{Link, LinkChosen};
pub use menu_list::{
    MenuList, MenuListSelection, MenuListSlots, MenuListSpec, MenuRow, MenuRowSpec, RowUnavailable,
};
pub use missing_state::MissingState;
pub use plate::{BodyPadding, Plate, PlateBody, PlateFooter, PlateSlots, PlateSpec};
pub use plugin::KitPlugin;
pub use ramp_rule::RampRule;
pub use table_row::{CellRoom, RowChosen, TableCell, TableRow, TableRowSlots};
pub use tooltip::tooltip_line;
pub use tooltip::{
    AnchorReach, TooltipAnchor, TooltipBodyRequested, TooltipBox, TooltipKey, TooltipPageRequested,
    TooltipSettings, TooltipState, TooltipSystems, TooltipTiming,
};
pub use view_badge::ViewBadge;
pub use well::Well;
