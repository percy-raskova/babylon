//! The pixels of a cut part's frame and shadow, drawn from tokens.
//!
//! A cut part loses its top-left and bottom-right corners. This module draws
//! the smallest image that nine-slices to any size: the four corners and a
//! one-pixel stretch band. It is pure: it takes a spec and a theme id and
//! returns bytes, with no Bevy world and no asset.

use std::error::Error;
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

/// The slice border of a drawn image on each side, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutSlice {
    /// The left border.
    pub left: u16,
    /// The right border.
    pub right: u16,
    /// The top border.
    pub top: u16,
    /// The bottom border.
    pub bottom: u16,
}

impl CutSlice {
    /// The same border on every side.
    pub(super) const fn all(border: u16) -> Self {
        Self {
            left: border,
            right: border,
            top: border,
            bottom: border,
        }
    }
}

/// A drawn image: RGBA bytes, row by row from the top left, with the slice
/// border that nine-slices it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutImage {
    width: u16,
    height: u16,
    slice: CutSlice,
    rgba: Vec<u8>,
}

impl CutImage {
    /// An image of drawn pixels.
    pub(super) const fn new(width: u16, height: u16, slice: CutSlice, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            slice,
            rgba,
        }
    }

    /// The image's width in pixels.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// The image's height in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// The slice border of a frame or a shadow, the same on every side; for a
    /// tab, its left border. [`CutImage::slice`] gives every side.
    #[must_use]
    pub const fn border(&self) -> u16 {
        self.slice.left
    }

    /// The slice border on each side.
    #[must_use]
    pub const fn slice(&self) -> CutSlice {
        self.slice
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
            x < self.width && y < self.height,
            "pixel ({x}, {y}) is outside a {}x{} image",
            self.width,
            self.height
        );
        let start = (usize::from(y) * usize::from(self.width) + usize::from(x)) * 4;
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

impl Error for CutImageError {}

/// The theme's bytes for a token.
pub(super) fn token_bytes(token: ColorToken, theme: ThemeId) -> [u8; 4] {
    token.rgba(theme)
}

pub(super) const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];

/// Whether pixel `(x, y)` of a `side` square lies outside the part: in a cut
/// corner.
pub(super) fn is_outside(x: u16, y: u16, side: u16, cut: u16) -> bool {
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
    Ok(CutImage {
        width: side,
        height: side,
        slice: CutSlice::all(border),
        rgba,
    })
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
    CutImage {
        width: side,
        height: side,
        slice: CutSlice::all(border),
        rgba,
    }
}

/// What a cut tab image is drawn from: the height, the cut of its top-left
/// corner and its face. The tab has no frame stroke: it is all face. Its right
/// end is a diagonal that leans like "/": the top row runs the full width and
/// each row below is one pixel shorter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CutTabSpec {
    height: u16,
    cut: u16,
    face: CutFace,
}

/// The least height of a chrome tab: the chrome bands need eight rows.
const LEAST_CHROME_TAB: u16 = 8;

impl CutTabSpec {
    /// A tab `height` pixels high with a top-left cut of `cut` pixels.
    ///
    /// # Panics
    ///
    /// Panics when a length is not a whole number of pixels, when `height` is
    /// zero, or when a chrome face is less than eight pixels high.
    #[must_use]
    pub fn new(height: f32, cut: f32, face: CutFace) -> Self {
        let height = whole_pixels(height, "tab height");
        assert!(height >= 1, "a cut tab is at least 1 pixel high");
        assert!(
            face != CutFace::Chrome || height >= LEAST_CHROME_TAB,
            "a chrome tab is at least {LEAST_CHROME_TAB} pixels high: got {height}"
        );
        Self {
            height,
            cut: whole_pixels(cut, "cut"),
            face,
        }
    }

    /// A tab that nests in the top-left corner of a part drawn from `frame`.
    ///
    /// The tab sits inside the part's frame, `frame.stroke()` pixels in from the
    /// left and the top. Its own cut is `frame.cut() - stroke + stroke / 2`, so
    /// the first face pixel of the tab on each row is the first face pixel of
    /// the part beside the part's diagonal frame: the tab covers no frame pixel
    /// and leaves no gap of face between the diagonal and itself.
    ///
    /// # Panics
    ///
    /// Panics when the frame's cut is shorter than its stroke less half of it,
    /// so the tab would have a negative cut, or as [`CutTabSpec::new`] does.
    #[must_use]
    pub fn nested_in(frame: CutFrameSpec, height: f32, face: CutFace) -> Self {
        let stroke = frame.stroke();
        let cut = (frame.cut() + stroke / 2)
            .checked_sub(stroke)
            .unwrap_or_else(|| {
                panic!(
                    "a cut of {} pixels is too short for a tab inside a frame {stroke} pixels wide",
                    frame.cut()
                )
            });
        Self::new(height, f32::from(cut), face)
    }

    /// The height in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// The cut of the top-left corner in pixels.
    #[must_use]
    pub const fn cut(&self) -> u16 {
        self.cut
    }

    /// The face.
    #[must_use]
    pub const fn face(&self) -> CutFace {
        self.face
    }

    /// The slice border of the tab's image: the cut piece on the left and the
    /// diagonal piece, as wide as the tab is high, on the right. The tab is
    /// stretched sideways only.
    #[must_use]
    pub const fn slice(&self) -> CutSlice {
        CutSlice {
            left: self.cut,
            right: self.height,
            top: 0,
            bottom: 0,
        }
    }
}

/// Whether pixel `(x, y)` of a tab image `width` wide lies outside the tab: in
/// the cut top-left corner or beyond the diagonal end.
fn is_outside_tab(x: u16, y: u16, width: u16, cut: u16) -> bool {
    x + y < cut || (width - 1 - x) < y
}

/// Draws a tab image in `theme`.
///
/// The image is `cut + 1 + height` pixels wide: the left piece, one stretch
/// column and the diagonal piece, and `height` rows high. A pixel is outside
/// the tab, and transparent, when `x + y < cut` or `(width - 1 - x) < y`. Every
/// other pixel is the face of its row.
///
/// # Panics
///
/// Never for a spec made by [`CutTabSpec::new`]: its chrome tab is high enough
/// for the bands to cover every row.
#[must_use]
pub fn draw_tab(spec: CutTabSpec, theme: ThemeId) -> CutImage {
    let width = spec.cut + 1 + spec.height;
    let rows: Vec<[u8; 4]> = match spec.face {
        CutFace::Fill(token) => vec![token_bytes(token, theme); usize::from(spec.height)],
        CutFace::Chrome => {
            let bands = themed::chrome_bands(f32::from(spec.height), 0.0);
            (0..spec.height)
                .map(|row| {
                    let at = f32::from(row);
                    bands
                        .iter()
                        .find(|(_, start, end)| *start <= at && at < *end)
                        .map(|(token, _, _)| token_bytes(*token, theme))
                        .expect("the chrome bands cover every row of a tab at least 8 high")
                })
                .collect()
        }
    };
    let mut rgba = Vec::with_capacity(usize::from(width) * usize::from(spec.height) * 4);
    for y in 0..spec.height {
        for x in 0..width {
            let pixel = if is_outside_tab(x, y, width, spec.cut) {
                TRANSPARENT
            } else {
                rows[usize::from(y)]
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    CutImage {
        width,
        height: spec.height,
        slice: spec.slice(),
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{Color, Val};

    use super::{
        CutFace, CutFrameSpec, CutImage, CutImageError, CutShadowSpec, CutSlice, CutTabSpec,
    };
    use crate::theme::cut_frame;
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
        cut_frame::draw_frame(spec, theme).expect("the spec's bands fit its border")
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
                        let (Val::Px(start), Val::Px(end)) = (pair[0].point, pair[1].point) else {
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
                let shade =
                    cut_frame::draw_shadow(CutShadowSpec::new(f32::from(spec.cut())), theme);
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
        let error = cut_frame::draw_frame(spec, ThemeId::Play)
            .expect_err("the bands cannot fit a border of 5");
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

    fn card_frame(stroke: f32, first: ColorToken, second: ColorToken) -> CutFrameSpec {
        CutFrameSpec::new(
            CUT_MD,
            stroke,
            first,
            second,
            CutFace::Fill(ColorToken::Plate),
        )
    }

    #[test]
    fn a_tab_image_is_the_left_piece_one_stretch_column_and_the_diagonal_piece() {
        let spec = CutTabSpec::new(28.0, 9.0, CutFace::Chrome);
        let image = cut_frame::draw_tab(spec, ThemeId::Play);
        assert_eq!(image.width(), 9 + 1 + 28);
        assert_eq!(image.height(), 28);
        assert_eq!(
            image.slice(),
            CutSlice {
                left: 9,
                right: 28,
                top: 0,
                bottom: 0
            }
        );
        assert_eq!(spec.slice(), image.slice());
    }

    #[test]
    fn a_tab_is_outside_in_its_cut_corner_and_beyond_its_leaning_diagonal() {
        for spec in [
            CutTabSpec::new(28.0, 9.0, CutFace::Chrome),
            CutTabSpec::new(32.0, 14.0, CutFace::Fill(ColorToken::CrimsonDeep)),
        ] {
            let image = cut_frame::draw_tab(spec, ThemeId::Play);
            let width = image.width();
            for y in 0..image.height() {
                for x in 0..width {
                    let outside = x + y < spec.cut() || (width - 1 - x) < y;
                    assert_eq!(image.pixel(x, y)[3] == 0, outside, "({x}, {y})");
                }
            }
            // The top row runs the full width; each row below is one shorter.
            assert_ne!(image.pixel(width - 1, 0)[3], 0);
            assert_eq!(image.pixel(width - 1, 1)[3], 0);
            assert_ne!(image.pixel(width - 2, 1)[3], 0);
            assert_eq!(image.pixel(width - 2, 2)[3], 0);
        }
    }

    #[test]
    fn a_critical_tab_is_all_crimson_deep() {
        for theme in THEMES {
            let spec = CutTabSpec::new(28.0, 9.0, CutFace::Fill(ColorToken::CrimsonDeep));
            let image = cut_frame::draw_tab(spec, theme);
            for y in 0..image.height() {
                for x in 0..image.width() {
                    let pixel = image.pixel(x, y);
                    if pixel[3] != 0 {
                        assert_eq!(pixel, ColorToken::CrimsonDeep.rgba(theme), "({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn a_chrome_tab_has_the_chrome_bars_bands_on_every_row() {
        for theme_id in THEMES {
            let theme = if theme_id == ThemeId::Play {
                Theme::play()
            } else {
                Theme::observer()
            };
            for height in [28.0_f32, 32.0] {
                let image =
                    cut_frame::draw_tab(CutTabSpec::new(height, 9.0, CutFace::Chrome), theme_id);
                let stops = themed::chrome_bar_stops(theme, ChromeBar::new(height, 0.0));
                let column = image.border();
                for row in 0..image.height() {
                    let expected = stops
                        .chunks(2)
                        .find_map(|pair| {
                            let (Val::Px(start), Val::Px(end)) = (pair[0].point, pair[1].point)
                            else {
                                return None;
                            };
                            (start <= f32::from(row) && f32::from(row) < end)
                                .then_some(pair[0].color)
                        })
                        .expect("the bar covers every row");
                    let [red, green, blue, alpha] = image.pixel(column, row);
                    assert_eq!(
                        Color::srgba_u8(red, green, blue, alpha),
                        expected,
                        "row {row}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_tab_nested_in_a_frame_has_the_cut_that_fits_its_diagonal() {
        let rest = card_frame(2.0, ColorToken::Chrome2, ColorToken::Chrome4);
        let heavy = card_frame(4.0, ColorToken::Gold, ColorToken::Gold);
        let rest_cut = CutTabSpec::nested_in(rest, 28.0, CutFace::Chrome).cut();
        let heavy_cut = CutTabSpec::nested_in(heavy, 28.0, CutFace::Chrome).cut();
        assert!((f32::from(rest_cut) - (CUT_MD - 1.0)).abs() < f32::EPSILON);
        assert!((f32::from(heavy_cut) - (CUT_MD - 2.0)).abs() < f32::EPSILON);
    }

    /// Lays a tab's drawn pixels over a part's drawn frame, `stroke` pixels in
    /// from the left and the top, and checks the top-left corner: every tab pixel
    /// that is not transparent lies on a face pixel of the part, and every face
    /// pixel of the part directly beside the diagonal's frame, in the tab's rows,
    /// is covered by the tab.
    fn assert_the_tab_nests(frame: CutFrameSpec, height: f32, face: CutFace) {
        for theme in THEMES {
            let part = drawn(frame, theme);
            let tab_spec = CutTabSpec::nested_in(frame, height, face);
            let tab = cut_frame::draw_tab(tab_spec, theme);
            let stroke = frame.stroke();
            let stretch = tab_spec.cut();
            let face_colour = ColorToken::Plate.rgba(theme);
            let diagonal = frame.cut() + stroke + stroke / 2;
            // The corner region: the part's slice border, which holds both
            // diagonals' ends, and the tab's rows inside it.
            for y in stroke..part.border() {
                for x in stroke..part.border() {
                    let (tab_x, tab_y) = ((x - stroke).min(stretch), y - stroke);
                    let covered = tab.pixel(tab_x, tab_y)[3] != 0;
                    let on_face = part.pixel(x, y) == face_colour;
                    if covered {
                        assert!(
                            on_face,
                            "the tab covers frame pixel ({x}, {y}), stroke {stroke}"
                        );
                    }
                    if x + y == diagonal {
                        assert!(
                            covered,
                            "a gap of face at ({x}, {y}) beside the diagonal, stroke {stroke}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_tab_nests_in_the_corner_of_a_card_or_a_plate_at_rest_and_when_heavy() {
        for (cut, height) in [(CUT_MD, 28.0), (CUT_LG, 32.0)] {
            for (stroke, first, second) in [
                (STROKE_FRAME, ColorToken::Chrome2, ColorToken::Chrome4),
                (STROKE_HEAVY, ColorToken::Gold, ColorToken::Gold),
                (STROKE_HEAVY, ColorToken::Crimson, ColorToken::Crimson),
            ] {
                let frame =
                    CutFrameSpec::new(cut, stroke, first, second, CutFace::Fill(ColorToken::Plate));
                assert_the_tab_nests(frame, height, CutFace::Chrome);
                assert_the_tab_nests(frame, height, CutFace::Fill(ColorToken::CrimsonDeep));
            }
        }
    }

    #[test]
    #[should_panic(expected = "too short for a tab")]
    fn a_frame_too_short_for_a_tab_panics() {
        let frame = CutFrameSpec::new(
            0.0,
            4.0,
            ColorToken::Gold,
            ColorToken::Gold,
            CutFace::Fill(ColorToken::Plate),
        );
        let _ = CutTabSpec::nested_in(frame, 28.0, CutFace::Chrome);
    }

    #[test]
    #[should_panic(expected = "at least 8 pixels")]
    fn a_chrome_tab_too_low_for_its_bands_panics() {
        let _ = CutTabSpec::new(6.0, 4.0, CutFace::Chrome);
    }
}
