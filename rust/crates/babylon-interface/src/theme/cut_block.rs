//! The pixels of a block: a control that stands proud of its plate, drawn from tokens.
//!
//! A block has the outline of every cut part, and a side below it that shows how far it stands up. The
//! rise is drawn, not laid out: a block that goes down keeps its box, so nothing around it moves and the
//! pointer never falls off it.

use super::cut_frame::{self, CutImage, CutSlice, TRANSPARENT};
use super::{ColorToken, ThemeId};

/// How far a block stands up, in whole pixels. It says the block's state without colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rise {
    /// Down: pressed, or shut.
    Down,
    /// Latched: the choice that is made.
    Latched,
    /// Up, at rest.
    #[default]
    Rest,
    /// Lifted under the pointer.
    Lifted,
}

impl Rise {
    /// The pixels of side that show below the face.
    #[must_use]
    pub const fn pixels(self) -> u16 {
        match self {
            Self::Down => 0,
            Self::Latched => 1,
            Self::Rest => 3,
            Self::Lifted => 4,
        }
    }

    /// How far what is printed on the face moves down from where it rests.
    #[must_use]
    pub fn drop_from_rest(self) -> f32 {
        f32::from(Self::Rest.pixels()) - f32::from(self.pixels())
    }
}

/// The height the box keeps for the rise.
const HEADROOM: u16 = Rise::Lifted.pixels();
/// The cut of a block's corners, the kit's smallest: `CUT_SM` in whole pixels.
const CUT: u16 = 6;
/// The frame of a block: `STROKE_FRAME` in whole pixels.
const STROKE: u16 = 2;

/// What a block is drawn from. It is the cache key with the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CutBlockSpec {
    /// The frame's colour.
    pub edge: ColorToken,
    /// The face.
    pub face: ColorToken,
    /// A second colour printed over the face, and how much of it, in percent.
    pub wash: (ColorToken, u8),
    /// How far the block stands up.
    pub rise: Rise,
}

impl CutBlockSpec {
    /// The slice border on every side.
    #[must_use]
    pub const fn border(&self) -> u16 {
        CUT + STROKE + HEADROOM
    }
}

/// `under` with `percent` of `over` printed on it. The alpha stays that of `under`.
fn printed(under: [u8; 4], over: [u8; 4], percent: u8) -> [u8; 4] {
    let share = u16::from(percent.min(100));
    let mix = |a: u8, b: u8| {
        let sum = u16::from(a) * (100 - share) + u16::from(b) * share;
        u8::try_from(sum / 100).unwrap_or(u8::MAX)
    };
    [
        mix(under[0], over[0]),
        mix(under[1], over[1]),
        mix(under[2], over[2]),
        under[3],
    ]
}

/// Draws a block in `theme`: its face, a lit top line, its frame and the side below.
#[must_use]
pub fn draw_block(spec: CutBlockSpec, theme: ThemeId) -> CutImage {
    let border = spec.border();
    let side = 2 * border + 1;
    // The face is as high as the box less the headroom, and slides down as the block goes down.
    let part = side - HEADROOM;
    let top = HEADROOM - spec.rise.pixels();
    let edge = cut_frame::token_bytes(spec.edge, theme);
    let face = printed(
        cut_frame::token_bytes(spec.face, theme),
        cut_frame::token_bytes(spec.wash.0, theme),
        spec.wash.1,
    );
    let lit = printed(face, cut_frame::token_bytes(ColorToken::Ink, theme), 16);
    let under = printed(edge, cut_frame::token_bytes(ColorToken::Shadow, theme), 72);
    // Whether a pixel lies in the outline of the face moved down by `down`.
    let inside = |x: u16, y: u16, down: u16| {
        y >= down && y - down < part && !outside_part(x, y - down, side, part)
    };
    let mut rgba = Vec::with_capacity(usize::from(side) * usize::from(side) * 4);
    for y in 0..side {
        for x in 0..side {
            let pixel = if inside(x, y, top) {
                face_pixel(x, y - top, (side, part), (edge, face, lit))
            } else if (top..=HEADROOM).any(|down| inside(x, y, down)) {
                under
            } else {
                TRANSPARENT
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    CutImage::new(side, side, CutSlice::all(border), rgba)
}

/// Whether a pixel of the face's box, `width` by `height`, lies in a cut corner.
fn outside_part(x: u16, y: u16, width: u16, height: u16) -> bool {
    if width == height {
        return cut_frame::is_outside(x, y, width, CUT);
    }
    x + y < CUT || (width - 1 - x) + (height - 1 - y) < CUT
}

fn face_pixel(
    x: u16,
    y: u16,
    (width, height): (u16, u16),
    (edge, face, lit): ([u8; 4], [u8; 4], [u8; 4]),
) -> [u8; 4] {
    let diagonal = CUT + STROKE + STROKE / 2;
    let framed = x < STROKE
        || y < STROKE
        || x >= width - STROKE
        || y >= height - STROKE
        || x + y < diagonal
        || (width - 1 - x) + (height - 1 - y) < diagonal;
    if framed {
        edge
    } else if y == STROKE {
        lit
    } else {
        face
    }
}

#[cfg(test)]
mod tests {
    use super::{draw_block, CutBlockSpec, Rise, CUT, STROKE};
    use crate::theme::{ColorToken, ThemeId, CUT_SM, STROKE_FRAME};

    fn block(rise: Rise) -> CutBlockSpec {
        CutBlockSpec {
            edge: ColorToken::Chrome3,
            face: ColorToken::PlateRaised,
            wash: (ColorToken::Gold, 0),
            rise,
        }
    }

    #[test]
    fn a_block_has_the_kits_smallest_cut_and_frame() {
        assert!((f32::from(CUT) - CUT_SM).abs() < f32::EPSILON);
        assert!((f32::from(STROKE) - STROKE_FRAME).abs() < f32::EPSILON);
    }

    #[test]
    fn every_rise_keeps_the_same_box() {
        let sizes: Vec<(u16, u16)> = [Rise::Down, Rise::Latched, Rise::Rest, Rise::Lifted]
            .into_iter()
            .map(|rise| draw_block(block(rise), ThemeId::Play))
            .map(|image| (image.width(), image.height()))
            .collect();
        assert!(sizes.windows(2).all(|pair| pair[0] == pair[1]), "{sizes:?}");
    }

    #[test]
    fn a_block_shows_as_much_side_as_it_rises() {
        for rise in [Rise::Down, Rise::Latched, Rise::Rest, Rise::Lifted] {
            let image = draw_block(block(rise), ThemeId::Play);
            let middle = image.width() / 2;
            let edge = ColorToken::Chrome3.rgba(ThemeId::Play);
            let column: Vec<[u8; 4]> = (0..image.height())
                .map(|y| image.pixel(middle, y))
                .collect();
            let last_edge = column.iter().rposition(|pixel| *pixel == edge);
            let side = last_edge.map_or(0, |at| column.len() - 1 - at);
            assert_eq!(side, usize::from(rise.pixels()), "{rise:?}");
        }
    }

    #[test]
    fn a_wash_prints_over_the_face_and_leaves_the_frame() {
        let plain = draw_block(block(Rise::Rest), ThemeId::Play);
        let washed = draw_block(
            CutBlockSpec {
                wash: (ColorToken::Gold, 40),
                ..block(Rise::Rest)
            },
            ThemeId::Play,
        );
        let middle = plain.width() / 2;
        assert_ne!(plain.pixel(middle, middle), washed.pixel(middle, middle));
        assert_eq!(plain.pixel(0, middle), washed.pixel(0, middle));
    }
}
