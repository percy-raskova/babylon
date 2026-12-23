//! The colours of the kit's play theme under the names the map and the dossier use.
#![allow(
    dead_code,
    reason = "the authored palette keeps every named colour available"
)]
use super::observer_theme::play;
use babylon_interface::theme::ColorToken;
use bevy::color::Color;

pub const FIELD: Color = play(ColorToken::Field);
pub const BONE: Color = play(ColorToken::Ink);
pub const CRIMSON: Color = play(ColorToken::Crimson);
pub const GOLD: Color = play(ColorToken::Gold);
pub const DIM: Color = play(ColorToken::Chrome4);
pub const MUTED_DARK: Color = play(ColorToken::Plate);
pub const ROYAL: Color = play(ColorToken::Royal);
pub const GREEN_DARK: Color = play(ColorToken::GreenDark);
