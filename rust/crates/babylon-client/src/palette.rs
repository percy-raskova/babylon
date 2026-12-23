//! The colours of the kit's play theme under the names the map and the dossier use.
#![allow(
    dead_code,
    reason = "the authored palette keeps every named colour available"
)]
use super::observer_theme as theme;
use babylon_interface::theme::ColorToken;
use bevy::color::Color;

pub const FIELD: Color = theme::play(ColorToken::Field);
pub const BONE: Color = theme::play(ColorToken::Ink);
pub const CRIMSON: Color = theme::play(ColorToken::Crimson);
pub const GOLD: Color = theme::play(ColorToken::Gold);
pub const DIM: Color = theme::play(ColorToken::Chrome4);
pub const MUTED_DARK: Color = theme::play(ColorToken::Plate);
pub const ROYAL: Color = theme::play(ColorToken::Royal);
pub const GREEN_DARK: Color = theme::play(ColorToken::GreenDark);
