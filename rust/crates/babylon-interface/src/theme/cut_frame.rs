//! The pixels of a cut part's frame and shadow, drawn from tokens.
//!
//! A cut part loses its top-left and bottom-right corners. This module draws
//! the smallest image that nine-slices to any size: the four corners and a
//! one-pixel stretch band. It is pure: it takes a spec and a theme id and
//! returns bytes, with no Bevy world and no asset.

use std::fmt::{Display, Error as FormatError, Formatter};

use super::{themed, ColorToken, ThemeId, STROKE_HEAVY};

/// The largest cut length a spec accepts, in pixels. It keeps every sum in the
/// drawing inside `u16`.
const LONGEST_CUT: u16 = 4096;

/// The face of a cut frame: what fills the part inside its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CutFace {
    /// One flat fill colour.
    Fill(ColorToken),
    /// The chrome bar's bands, laid between the top and the bottom frame.
    Chrome,
}

/// The whole pixels of a length that comes from a generated constant.
///
/// # Panics
///
/// Panics when `length` is not a whole, non-negative number of pixels no
/// larger than [`LONGEST_CUT`].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range and whole-number checks above the cast make it exact"
)]
fn whole_pixels(length: f32, what: &str) -> u16 {
    assert!(
        length.is_finite()
            && length >= 0.0
            && length <= f32::from(LONGEST_CUT)
            && length.fract() == 0.0,
        "a cut frame {what} is a whole number of pixels from 0 to {LONGEST_CUT}: got {length}"
    );
    length as u16
}

/// The slice border, in pixels, of every cut image of a cut length: the cut
/// plus the heaviest stroke, so a heavy frame and both diagonals stay inside
/// the corners.
fn border_for(cut: u16) -> u16 {
    cut + whole_pixels(STROKE_HEAVY, "heaviest stroke")
}

/// What a cut frame image is drawn from. It is the cache key with the palette,
/// so every length is a whole number of pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CutFrameSpec {
    cut: u16,
    stroke: u16,
    first: ColorToken,
    second: ColorToken,
    face: CutFace,
}

impl CutFrameSpec {
    /// A spec with a cut of `cut` pixels and a frame `stroke` pixels wide.
    /// `first` colours the top and left edges and the top-left diagonal;
    /// `second` the bottom and right edges and the bottom-right diagonal.
    ///
    /// # Panics
    ///
    /// Panics when `cut` or `stroke` is not a whole number of pixels, or when
    /// `stroke` is zero or wider than `STROKE_HEAVY`.
    #[must_use]
    pub fn new(
        cut: f32,
        stroke: f32,
        first: ColorToken,
        second: ColorToken,
        face: CutFace,
    ) -> Self {
        let stroke = whole_pixels(stroke, "stroke");
        assert!(
            stroke >= 1 && stroke <= whole_pixels(STROKE_HEAVY, "heaviest stroke"),
            "a cut frame stroke is from 1 pixel to STROKE_HEAVY: got {stroke}"
        );
        Self {
            cut: whole_pixels(cut, "cut"),
            stroke,
            first,
            second,
            face,
        }
    }

    /// The cut length in pixels.
    #[must_use]
    pub const fn cut(&self) -> u16 {
        self.cut
    }

    /// The frame's width in pixels.
    #[must_use]
    pub const fn stroke(&self) -> u16 {
        self.stroke
    }

    /// The slice border on every side: the cut plus `STROKE_HEAVY`.
    #[must_use]
    pub fn border(&self) -> u16 {
        border_for(self.cut)
    }
}

/// What a cut shadow image is drawn from: only the cut length. The shadow is one
/// colour, [`ColorToken::Shadow`], in the outline of the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CutShadowSpec {
    cut: u16,
}

impl CutShadowSpec {
    /// A shadow for a part with a cut of `cut` pixels.
    ///
    /// # Panics
    ///
    /// Panics when `cut` is not a whole number of pixels.
    #[must_use]
    pub fn new(cut: f32) -> Self {
        Self {
            cut: whole_pixels(cut, "cut"),
        }
    }

    /// The cut length in pixels.
    #[must_use]
    pub const fn cut(&self) -> u16 {
        self.cut
    }

    /// The slice border on every side: the cut plus `STROKE_HEAVY`.
    #[must_use]
    pub fn border(&self) -> u16 {
        border_for(self.cut)
    }
}

/// A drawn image: RGBA bytes, row by row from the top left, with the slice
/// border that nine-slices it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutImage {
    side: u16,
    border: u16,
    rgba: Vec<u8>,
}

impl CutImage {
    /// The image's width in pixels.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.side
    }

    /// The image's height in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.side
    }

    /// The slice border on every side, in pixels.
    #[must_use]
    pub const fn border(&self) -> u16 {
        self.border
    }

    /// The bytes: four per pixel, red, green, blue, alpha, row by row.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Consumes the image and returns its bytes.
    #[must_use]
    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }

    /// The pixel at column `x` and row `y`.
    ///
    /// # Panics
    ///
    /// Panics when the pixel lies outside the image.
    #[must_use]
    pub fn pixel(&self, x: u16, y: u16) -> [u8; 4] {
        assert!(
            x < self.side && y < self.side,
            "pixel ({x}, {y}) is outside a {0}x{0} image",
            self.side
        );
        let start = (usize::from(y) * usize::from(self.side) + usize::from(x)) * 4;
        [
            self.rgba[start],
            self.rgba[start + 1],
            self.rgba[start + 2],
            self.rgba[start + 3],
        ]
    }
}

/// Why a cut frame cannot be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutImageError {
    /// The chrome bands do not all lie inside the top or the bottom border, or
    /// the stretch row does not lie inside the flat band: the caller must use a
    /// larger border.
    ChromeBandsDoNotFit {
        /// The image's slice border in pixels.
        border: u16,
        /// The frame's width in pixels.
        stroke: u16,
    },
}

impl Display for CutImageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> Result<(), FormatError> {
        match self {
            Self::ChromeBandsDoNotFit { border, stroke } => write!(
                formatter,
                "the chrome face's bands do not fit a slice border of {border} pixels with a \
                 {stroke} pixel frame: every band but the flat one must lie inside the top or \
                 the bottom border, so use a larger border"
            ),
        }
    }
}

impl std::error::Error for CutImageError {}

/// The theme's bytes for a token.
fn token_bytes(token: ColorToken, theme: ThemeId) -> [u8; 4] {
    token.rgba(theme)
}

const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];

/// Whether pixel `(x, y)` of a `side` square lies outside the part: in a cut
/// corner.
fn is_outside(x: u16, y: u16, side: u16, cut: u16) -> bool {
    x + y < cut || (side - 1 - x) + (side - 1 - y) < cut
}

/// Draws a frame image in `theme`.
///
/// The image is `2 * border + 1` pixels square, with `border` the spec's slice
/// border. An outside pixel is transparent. A frame pixel takes the first or the
/// second colour; where the two meet, at the top-right and bottom-left corners,
/// the join is a mitre, and a tie goes to the first colour. Every other pixel
/// is the face.
///
/// # Errors
///
/// [`CutImageError::ChromeBandsDoNotFit`] when the spec's face is
/// [`CutFace::Chrome`] and its bands do not fit the border.
pub fn draw_frame(spec: CutFrameSpec, theme: ThemeId) -> Result<CutImage, CutImageError> {
    let border = spec.border();
    let side = 2 * border + 1;
    // The face colour of each row from `stroke` down to the foot's frame.
    let rows = match spec.face {
        CutFace::Fill(token) => {
            vec![token_bytes(token, theme); usize::from(side - 2 * spec.stroke)]
        }
        CutFace::Chrome => chrome_rows(side, border, spec.stroke, theme)?,
    };
    let first = token_bytes(spec.first, theme);
    let second = token_bytes(spec.second, theme);
    let diagonal = spec.cut + spec.stroke + spec.stroke / 2;
    let mut rgba = Vec::with_capacity(usize::from(side) * usize::from(side) * 4);
    for y in 0..side {
        for x in 0..side {
            let pixel = if is_outside(x, y, side, spec.cut) {
                TRANSPARENT
            } else {
                let on_first = x < spec.stroke || y < spec.stroke || x + y < diagonal;
                let on_second = x >= side - spec.stroke
                    || y >= side - spec.stroke
                    || (side - 1 - x) + (side - 1 - y) < diagonal;
                match (on_first, on_second) {
                    (true, true) if mitre_takes_first(x, y, side) => first,
                    (true | false, true) => second,
                    (true, false) => first,
                    (false, false) => rows[usize::from(y - spec.stroke)],
                }
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    Ok(CutImage { side, border, rgba })
}

/// Which colour a pixel takes where both frame colours meet. At the top-right
/// corner it is the first colour when the pixel is nearer the top edge than the
/// right edge, and at the bottom-left corner when it is nearer the left edge
/// than the bottom edge. A tie, and any other meeting, goes to the first colour.
const fn mitre_takes_first(x: u16, y: u16, side: u16) -> bool {
    let half = side / 2;
    if y < half && x >= half {
        y <= side - 1 - x
    } else if y >= half && x < half {
        x <= side - 1 - y
    } else {
        true
    }
}

/// The face colour of each row of a chrome face from `stroke` to `side -
/// stroke`, from the shared band rule.
fn chrome_rows(
    side: u16,
    border: u16,
    stroke: u16,
    theme: ThemeId,
) -> Result<Vec<[u8; 4]>, CutImageError> {
    let misfit = CutImageError::ChromeBandsDoNotFit { border, stroke };
    let bands = themed::chrome_bands(f32::from(side), f32::from(stroke));
    let stretch_row = f32::from(border);
    let [(_, _, top_end), (_, flat_start, flat_end), (_, bottom_start, _), ..] = bands;
    let fits = top_end <= stretch_row
        && flat_start <= stretch_row
        && stretch_row < flat_end
        && bottom_start > stretch_row;
    if !fits {
        return Err(misfit);
    }
    (stroke..side - stroke)
        .map(|row| {
            let at = f32::from(row);
            bands
                .iter()
                .find(|(_, start, end)| *start <= at && at < *end)
                .map(|(token, _, _)| token_bytes(*token, theme))
                .ok_or(misfit)
        })
        .collect()
}

/// Draws a cut shadow image in `theme`: the part's outline in one colour,
/// [`ColorToken::Shadow`], with no frame.
#[must_use]
pub fn draw_shadow(spec: CutShadowSpec, theme: ThemeId) -> CutImage {
    let border = spec.border();
    let side = 2 * border + 1;
    let color = token_bytes(ColorToken::Shadow, theme);
    let mut rgba = Vec::with_capacity(usize::from(side) * usize::from(side) * 4);
    for y in 0..side {
        for x in 0..side {
            let pixel = if is_outside(x, y, side, spec.cut) {
                TRANSPARENT
            } else {
                color
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    CutImage { side, border, rgba }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Color;

    use super::{
        draw_frame, draw_shadow, CutFace, CutFrameSpec, CutImage, CutImageError, CutShadowSpec,
    };
    use crate::theme::{
        themed, ChromeBar, ColorToken, Theme, ThemeId, CUT_LG, CUT_MD, CUT_SM, STROKE_FRAME,
        STROKE_HEAVY,
    };

    const THEMES: [ThemeId; 2] = [ThemeId::Play, ThemeId::Observer];

    fn plate() -> CutFrameSpec {
        CutFrameSpec::new(
            CUT_LG,
            STROKE_FRAME,
            ColorToken::Chrome2,
            ColorToken::Chrome4,
            CutFace::Fill(ColorToken::Plate),
        )
    }

    fn key_fill() -> CutFrameSpec {
        CutFrameSpec::new(
            CUT_SM,
            STROKE_FRAME,
            ColorToken::Chrome1,
            ColorToken::Chrome3,
            CutFace::Fill(ColorToken::Plate),
        )
    }

    fn key_chrome() -> CutFrameSpec {
        CutFrameSpec::new(
            CUT_SM,
            STROKE_FRAME,
            ColorToken::Chrome1,
            ColorToken::Chrome3,
            CutFace::Chrome,
        )
    }

    fn drawn(spec: CutFrameSpec, theme: ThemeId) -> CutImage {
        draw_frame(spec, theme).expect("the spec's bands fit its border")
    }

    #[test]
    fn the_image_is_the_smallest_square_that_holds_the_corners() {
        for spec in [plate(), key_fill(), key_chrome()] {
            let image = drawn(spec, ThemeId::Play);
            let border = spec.cut() + 4;
            assert_eq!(spec.border(), border);
            assert_eq!(image.border(), border);
            assert_eq!(image.width(), 2 * border + 1);
            assert_eq!(image.height(), 2 * border + 1);
            assert_eq!(
                image.rgba().len(),
                usize::from(image.width()) * usize::from(image.height()) * 4
            );
        }
    }

    #[test]
    fn the_cut_corners_are_transparent_and_the_diagonals_are_frame_coloured() {
        for spec in [plate(), key_fill(), key_chrome()] {
            for theme in THEMES {
                let image = drawn(spec, theme);
                let (cut, stroke) = (spec.cut(), spec.stroke());
                let last = image.width() - 1;
                let first = spec.first.rgba(theme);
                let second = spec.second.rgba(theme);
                assert_eq!(image.pixel(0, 0), [0; 4]);
                assert_eq!(image.pixel(cut - 1, 0), [0; 4]);
                assert_eq!(image.pixel(0, cut - 1), [0; 4]);
                assert_eq!(image.pixel(last, last), [0; 4]);
                assert_eq!(image.pixel(last - (cut - 1), last), [0; 4]);
                assert_eq!(image.pixel(last, last - (cut - 1)), [0; 4]);
                assert_eq!(image.pixel(stroke, cut - stroke), first);
                assert_eq!(image.pixel(cut, 0), first);
                assert_eq!(image.pixel(last - stroke, last - (cut - stroke)), second);
                assert_eq!(image.pixel(last - cut, last), second);
            }
        }
    }

    #[test]
    fn the_diagonal_is_as_thick_as_the_edges() {
        let image = drawn(key_fill(), ThemeId::Play);
        let face = ColorToken::Plate.rgba(ThemeId::Play);
        let (cut, stroke) = (6, 2);
        let first = ColorToken::Chrome1.rgba(ThemeId::Play);
        // Along the row of the stretch band, from the left edge: frame, then face.
        let row = image.border();
        assert_eq!(image.pixel(stroke - 1, row), first);
        assert_eq!(image.pixel(stroke, row), face);
        // On the row just under the cut the diagonal covers cut + stroke + 1.
        assert_eq!(image.pixel(cut + stroke, 0), first);
        assert_eq!(image.pixel(cut + stroke + 1, 2), face);
    }

    #[test]
    fn each_edge_has_its_frame_colour() {
        for spec in [plate(), key_fill(), key_chrome()] {
            for theme in THEMES {
                let image = drawn(spec, theme);
                let mid = image.border();
                let last = image.width() - 1;
                let first = spec.first.rgba(theme);
                let second = spec.second.rgba(theme);
                assert_eq!(image.pixel(0, mid), first, "left");
                assert_eq!(image.pixel(mid, 0), first, "top");
                assert_eq!(image.pixel(last, mid), second, "right");
                assert_eq!(image.pixel(mid, last), second, "bottom");
            }
        }
    }

    #[test]
    fn the_joins_are_mitres() {
        for spec in [plate(), key_fill(), key_chrome()] {
            let image = drawn(spec, ThemeId::Play);
            let last = image.width() - 1;
            let first = spec.first.rgba(ThemeId::Play);
            let second = spec.second.rgba(ThemeId::Play);
            // Top-right: the tie and the pixels nearer the top take the first
            // colour; the pixel nearer the right edge takes the second.
            assert_eq!(image.pixel(last, 0), first);
            assert_eq!(image.pixel(last - 1, 0), first);
            assert_eq!(image.pixel(last, 1), second);
            // Bottom-left: nearer the left edge is first, nearer the bottom second.
            assert_eq!(image.pixel(0, last), first);
            assert_eq!(image.pixel(0, last - 1), first);
            assert_eq!(image.pixel(1, last), second);
        }
    }

    #[test]
    fn a_fill_face_fills_the_centre() {
        for spec in [plate(), key_fill()] {
            for theme in THEMES {
                let image = drawn(spec, theme);
                let mid = image.border();
                assert_eq!(image.pixel(mid, mid), ColorToken::Plate.rgba(theme));
            }
        }
    }

    #[test]
    fn every_chrome_row_is_the_colour_the_chrome_bar_gives_that_row() {
        for theme_id in THEMES {
            let theme = if theme_id == ThemeId::Play {
                Theme::play()
            } else {
                Theme::observer()
            };
            let spec = key_chrome();
            let image = drawn(spec, theme_id);
            let height = image.height();
            let stops = themed::chrome_bar_stops(
                theme,
                ChromeBar::new(f32::from(height), f32::from(spec.stroke())),
            );
            let column = image.border();
            for row in spec.stroke()..height - spec.stroke() {
                let expected = stops
                    .chunks(2)
                    .find_map(|pair| {
                        let (bevy::prelude::Val::Px(start), bevy::prelude::Val::Px(end)) =
                            (pair[0].point, pair[1].point)
                        else {
                            return None;
                        };
                        (start <= f32::from(row) && f32::from(row) < end).then_some(pair[0].color)
                    })
                    .expect("the bar covers every row inside the frame");
                let [red, green, blue, alpha] = image.pixel(column, row);
                assert_eq!(
                    Color::srgba_u8(red, green, blue, alpha),
                    expected,
                    "row {row}"
                );
            }
        }
    }

    #[test]
    fn a_heavy_gold_frame_is_stroke_heavy_wide_on_every_side() {
        for theme in THEMES {
            let spec = CutFrameSpec::new(
                CUT_MD,
                STROKE_HEAVY,
                ColorToken::Gold,
                ColorToken::Gold,
                CutFace::Fill(ColorToken::Plate),
            );
            let image = drawn(spec, theme);
            let gold = ColorToken::Gold.rgba(theme);
            let face = ColorToken::Plate.rgba(theme);
            let mid = image.border();
            let last = image.width() - 1;
            let heavy = 4;
            for step in 0..heavy {
                assert_eq!(image.pixel(step, mid), gold, "left {step}");
                assert_eq!(image.pixel(mid, step), gold, "top {step}");
                assert_eq!(image.pixel(last - step, mid), gold, "right {step}");
                assert_eq!(image.pixel(mid, last - step), gold, "bottom {step}");
            }
            assert_eq!(image.pixel(heavy, mid), face);
            assert_eq!(image.pixel(mid, heavy), face);
            assert_eq!(image.pixel(last - heavy, mid), face);
            assert_eq!(image.pixel(mid, last - heavy), face);
        }
    }

    #[test]
    fn the_shadow_has_the_same_outline_in_one_colour() {
        for spec in [plate(), key_fill()] {
            for theme in THEMES {
                let frame = drawn(spec, theme);
                let shade = draw_shadow(CutShadowSpec::new(f32::from(spec.cut())), theme);
                assert_eq!(shade.width(), frame.width());
                assert_eq!(shade.border(), frame.border());
                let colour = ColorToken::Shadow.rgba(theme);
                for y in 0..frame.height() {
                    for x in 0..frame.width() {
                        let outside = frame.pixel(x, y)[3] == 0;
                        let expected = if outside { [0; 4] } else { colour };
                        assert_eq!(shade.pixel(x, y), expected, "({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn chrome_bands_that_do_not_fit_the_border_fail_with_a_message() {
        let spec = CutFrameSpec::new(
            1.0,
            1.0,
            ColorToken::Chrome1,
            ColorToken::Chrome3,
            CutFace::Chrome,
        );
        let error =
            draw_frame(spec, ThemeId::Play).expect_err("the bands cannot fit a border of 5");
        assert_eq!(
            error,
            CutImageError::ChromeBandsDoNotFit {
                border: 5,
                stroke: 1
            }
        );
        assert!(error.to_string().contains("use a larger border"));
    }

    #[test]
    #[should_panic(expected = "whole number of pixels")]
    fn a_fractional_length_panics() {
        let _ = CutShadowSpec::new(2.5);
    }

    #[test]
    fn equal_specs_are_equal_keys() {
        assert_eq!(key_fill(), key_fill());
        assert_ne!(key_fill(), key_chrome());
    }
}
