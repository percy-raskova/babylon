//! The design tokens as Rust constants.

mod card_prints;
mod cut_block;
mod cut_frame;
pub mod cut_images;
mod fonts;
mod generated;
mod palette;
mod plugin;
pub mod text;
pub mod themed;

pub use card_prints::{
    CardBack, CardPrints, CardStock, Glyph, PrintedGlyph, PrintedStock, SheetLight, ToothPrint,
};
pub use cut_block::{draw_block, CutBlockSpec, Rise};
pub use cut_frame::{
    draw_frame, draw_shadow, draw_tab, CutFace, CutFrameSpec, CutImage, CutImageError,
    CutShadowSpec, CutSlice, CutTabSpec,
};
pub use cut_images::{CutImages, ThemedCutBlock, ThemedCutFrame, ThemedCutShadow, ThemedCutTab};
pub use fonts::InterfaceFonts;
pub use generated::*;
pub use palette::Theme;
pub use plugin::{InterfaceSystems, InterfaceThemePlugin};
pub use themed::{
    ChromeBar, ThemedBackground, ThemedBorder, ThemedOutline, ThemedRamp, ThemedShadow, ThemedText,
};

#[cfg(test)]
mod tests {
    use super::{ColorToken, ThemeId, TypeStyle};

    #[test]
    fn color_tokens_have_unique_names() {
        let mut names: Vec<&str> = ColorToken::ALL.iter().map(|token| token.name()).collect();
        names.sort_unstable();
        let total = names.len();
        names.dedup();
        assert_eq!(names.len(), total);
    }

    #[test]
    fn field_in_play_is_the_charcoal_table() {
        assert_eq!(ColorToken::Field.rgba(ThemeId::Play), [20, 16, 14, 255]);
    }

    #[test]
    fn plate_glass_is_translucent() {
        assert_eq!(ColorToken::PlateGlass.rgba(ThemeId::Play)[3], 237);
    }

    #[test]
    fn well_equals_field_in_both_themes() {
        for theme in [ThemeId::Play, ThemeId::Observer] {
            assert_eq!(ColorToken::Well.rgba(theme), ColorToken::Field.rgba(theme));
        }
    }

    #[test]
    fn nameplate_spacing_is_em_times_size() {
        let spec = TypeStyle::Nameplate.spec();
        assert!((spec.size - 15.0).abs() < 0.001);
        assert!((spec.letter_spacing - 2.1).abs() < 0.001);
    }
}
