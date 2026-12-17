//! Text nodes built from a type style.

use bevy::prelude::{Bundle, Text, TextColor, TextFont};
use bevy::text::{FontSize, FontSource, FontWeight, LetterSpacing, LineHeight};

use super::{ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle};

/// Whether a style is set in upper case.
const fn is_upper_case(style: TypeStyle) -> bool {
    matches!(
        style,
        TypeStyle::Nameplate | TypeStyle::HudLabel | TypeStyle::Micro
    )
}

/// `string` as `style` shows it: upper-cased for `Nameplate`, `HudLabel` and
/// `Micro`, unchanged otherwise. [`text`] uses this one rule.
#[must_use]
pub fn displayed(style: TypeStyle, string: &str) -> String {
    if is_upper_case(style) {
        string.to_uppercase()
    } else {
        string.to_owned()
    }
}

/// A text node in `style` and the colour of `token`, painted for `theme`.
/// `Nameplate`, `HudLabel` and `Micro` are upper-cased here.
#[must_use]
pub fn text(
    theme: &Theme,
    fonts: &InterfaceFonts,
    style: TypeStyle,
    token: ColorToken,
    string: &str,
) -> impl Bundle {
    let spec = style.spec();
    let shown = displayed(style, string);
    (
        Text::new(shown),
        TextFont {
            font: FontSource::Handle(fonts.handle(spec.family)),
            font_size: FontSize::Px(spec.size),
            weight: FontWeight(spec.weight),
            ..TextFont::default()
        },
        LineHeight::Px(spec.line_height),
        LetterSpacing::Px(spec.letter_spacing),
        TextColor(theme.color(token)),
        ThemedText(token),
    )
}

#[cfg(test)]
mod tests {
    use bevy::prelude::TextFont;
    use bevy::prelude::{Text, TextColor, World};
    use bevy::text::{FontSize, FontWeight, LetterSpacing, LineHeight};

    use super::text;
    use crate::theme::{ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle};

    #[test]
    fn a_text_node_carries_the_style_measures_and_its_token() {
        let theme = Theme::play();
        let spec = TypeStyle::Nameplate.spec();
        let mut world = World::new();
        let entity = world
            .spawn(text(
                &theme,
                &InterfaceFonts::default(),
                TypeStyle::Nameplate,
                ColorToken::Gold,
                "x",
            ))
            .id();
        let node = world.entity(entity);
        let font = node.get::<TextFont>();
        assert_eq!(font.map(|f| f.font_size), Some(FontSize::Px(spec.size)));
        assert_eq!(font.map(|f| f.weight), Some(FontWeight(spec.weight)));
        assert_eq!(
            node.get::<LetterSpacing>(),
            Some(&LetterSpacing::Px(spec.letter_spacing))
        );
        assert_eq!(
            node.get::<LineHeight>(),
            Some(&LineHeight::Px(spec.line_height))
        );
        assert_eq!(
            node.get::<ThemedText>(),
            Some(&ThemedText(ColorToken::Gold))
        );
        assert_eq!(
            node.get::<TextColor>().map(|c| c.0),
            Some(theme.color(ColorToken::Gold))
        );
    }

    #[test]
    fn nameplate_hud_label_and_micro_are_upper_cased_but_body_is_not() {
        let theme = Theme::play();
        let fonts = InterfaceFonts::default();
        let mut world = World::new();
        for (style, expected) in [
            (TypeStyle::Nameplate, "PLATE ONE"),
            (TypeStyle::HudLabel, "PLATE ONE"),
            (TypeStyle::Micro, "PLATE ONE"),
            (TypeStyle::Body, "Plate One"),
        ] {
            let entity = world
                .spawn(text(&theme, &fonts, style, ColorToken::Ink, "Plate One"))
                .id();
            let shown = world
                .entity(entity)
                .get::<Text>()
                .map(|text| text.0.clone());
            assert_eq!(shown.as_deref(), Some(expected));
        }
    }
}
