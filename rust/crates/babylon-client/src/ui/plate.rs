//! The boards that hold a screen's parts, drawn as the kit draws them.
//!
//! A screen built by hand and a screen built from the kit stand on the same three things: a plate, a
//! plate through which the map shows, and a printed sheet.

use babylon_interface::theme::{
    cut_images, ColorToken, CutFace, CutFrameSpec, CUT_LG, CUT_MD, STROKE_FRAME,
};
use bevy::prelude::Bundle;

fn cut(size: f32, first: ColorToken, second: ColorToken, face: ColorToken) -> CutFrameSpec {
    CutFrameSpec::new(size, STROKE_FRAME, first, second, CutFace::Fill(face))
}

/// How a plate is cut. Its face is solid: what it lies over does not show through.
pub(crate) fn solid() -> CutFrameSpec {
    cut(
        CUT_LG,
        ColorToken::Chrome3,
        ColorToken::Chrome4,
        ColorToken::Plate,
    )
}

/// The plate a screen's part stands on.
pub(crate) fn plate() -> impl Bundle {
    cut_images::frame(solid())
}

/// A small plate that lies over the map, so what is under it still reads.
pub(crate) fn glass() -> impl Bundle {
    cut_images::frame(cut(
        CUT_MD,
        ColorToken::Chrome3,
        ColorToken::Chrome4,
        ColorToken::PlateGlass,
    ))
}

/// A printed sheet laid on the table.
pub(crate) fn sheet() -> impl Bundle {
    cut_images::frame(cut(
        CUT_LG,
        ColorToken::Chrome1,
        ColorToken::PaperShade,
        ColorToken::Paper,
    ))
}
