//! Deliberate surface, selection, and relationship colors for the observer.
use bevy::prelude::Color;

pub const INK: Color = Color::srgb_u8(17, 21, 27);
pub const PANEL: Color = Color::srgb_u8(32, 41, 50);
pub const PAPER: Color = Color::srgb_u8(241, 234, 217);
pub const YELLOW: Color = Color::srgb_u8(216, 189, 99);
pub const RED: Color = Color::srgb_u8(241, 91, 76);
pub const GRAY: Color = Color::srgb_u8(186, 194, 200);
pub const BLUE: Color = Color::srgb_u8(84, 188, 212);
/// Geographic surface only: this color encodes no economic measurement.
pub const LAND: Color = Color::srgb_u8(56, 66, 74);
/// Outgoing supply, paired with a directional arrow and an explicit label.
pub const COPPER: Color = Color::srgb_u8(234, 161, 108);
/// Household time and invitations, always paired with a text label.
pub const VIOLET: Color = Color::srgb_u8(191, 159, 247);
/// Confirmation and organizer hours, always paired with a text label.
pub const GREEN: Color = Color::srgb_u8(132, 216, 158);
/// Designed geographic blue, sage, ochre and mauve: neighbors differ, no measurement is encoded.
pub const COUNTY_FILLS: [Color; 4] = [
    Color::srgb_u8(76, 111, 137),
    Color::srgb_u8(112, 135, 107),
    Color::srgb_u8(168, 137, 82),
    Color::srgb_u8(145, 108, 137),
];
/// Designed: the five hard bands of agitation readiness, from the least to the most, each
/// always paired with its range in the legend.
pub const READINESS_BANDS: [Color; 5] = [
    Color::srgb_u8(139, 10, 26),
    Color::srgb_u8(220, 20, 60),
    Color::srgb_u8(232, 84, 30),
    Color::srgb_u8(243, 154, 16),
    Color::srgb_u8(255, 215, 0),
];
/// Outline of the county the organizer works in.
pub const COUNTY_FOCUS_OUTLINE: Color = Color::srgb_u8(239, 191, 91);
/// Shade laid over the interface behind a guided step.
pub const SHADE: Color = Color::srgba(0.0, 0.0, 0.0, 0.30);
