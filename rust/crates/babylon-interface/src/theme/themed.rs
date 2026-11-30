//! Themed components: colour tokens that one system paints into Bevy components.

use bevy::ecs::change_detection::DetectChanges;
use bevy::prelude::{
    BackgroundColor, BorderColor, Color, Component, Outline, Query, Ref, Res, TextColor, Val,
};
use bevy::ui::{BackgroundGradient, BoxShadow, ColorStop, LinearGradient};

use super::{ColorToken, Theme};

/// The background colour of a node, as a token.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct ThemedBackground(pub ColorToken);

/// The border colour of a node, one token for each side.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct ThemedBorder {
    /// The top side.
    pub top: ColorToken,
    /// The right side.
    pub right: ColorToken,
    /// The bottom side.
    pub bottom: ColorToken,
    /// The left side.
    pub left: ColorToken,
}

impl ThemedBorder {
    /// The same token on every side.
    #[must_use]
    pub const fn all(token: ColorToken) -> Self {
        Self {
            top: token,
            right: token,
            bottom: token,
            left: token,
        }
    }

    /// A bevel: `light` on the top and left, `dark` on the bottom and right.
    #[must_use]
    pub const fn bevel(light: ColorToken, dark: ColorToken) -> Self {
        Self {
            top: light,
            right: dark,
            bottom: dark,
            left: light,
        }
    }
}

/// The colour of a text node, as a token.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct ThemedText(pub ColorToken);

/// A hard shadow: no blur and no spread, `offset` pixels down and right.
#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub struct ThemedShadow {
    /// The shadow colour.
    pub token: ColorToken,
    /// How many pixels the shadow lies down and to the right.
    pub offset: f32,
}

/// The colour of a node's outline, as a token.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct ThemedOutline(pub ColorToken);

/// A chrome bar of `height` pixels, painted as five hard bands.
#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub struct ChromeBar {
    /// The bar's height in pixels.
    pub height: f32,
}

/// A rule of five equal hard bands, `Crimson` to `Gold`, painted from the
/// theme's [`Theme::ramp_bands`].
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct ThemedRamp;

/// The pixel rows of a chrome bar, top to bottom: each band's token and the
/// pixel where it starts and ends. A hard band is two stops at one pixel.
fn chrome_bands(height: f32) -> [(ColorToken, f32, f32); 5] {
    [
        (ColorToken::Chrome1, 0.0, 2.0),
        (ColorToken::Chrome2, 2.0, height - 6.0),
        (ColorToken::Chrome4, height - 6.0, height - 5.0),
        (ColorToken::Chrome3, height - 5.0, height - 2.0),
        (ColorToken::Shadow, height - 2.0, height),
    ]
}

/// The gradient stops of a chrome bar: two stops for each band.
pub(super) fn chrome_bar_stops(theme: Theme, height: f32) -> Vec<ColorStop> {
    chrome_bands(height)
        .into_iter()
        .flat_map(|(token, start, end)| {
            let color = theme.color(token);
            [
                ColorStop::new(color, Val::Px(start)),
                ColorStop::new(color, Val::Px(end)),
            ]
        })
        .collect()
}

fn chrome_bar_gradient(theme: Theme, height: f32) -> BackgroundGradient {
    LinearGradient::to_bottom(chrome_bar_stops(theme, height)).into()
}

/// Five equal hard bands: each band is two stops at one percentage.
fn ramp_gradient(theme: Theme) -> BackgroundGradient {
    let stops: Vec<ColorStop> = theme
        .ramp_bands()
        .into_iter()
        .zip(0_u8..)
        .flat_map(|(color, band)| {
            let start = f32::from(band) * 20.0;
            [
                ColorStop::percent(color, start),
                ColorStop::percent(color, start + 20.0),
            ]
        })
        .collect();
    LinearGradient::to_right(stops).into()
}

fn border_color(theme: Theme, border: ThemedBorder) -> BorderColor {
    BorderColor {
        top: theme.color(border.top),
        right: theme.color(border.right),
        bottom: theme.color(border.bottom),
        left: theme.color(border.left),
    }
}

fn hard_shadow(color: Color, offset: f32) -> BoxShadow {
    BoxShadow::new(
        color,
        Val::Px(offset),
        Val::Px(offset),
        Val::Px(0.0),
        Val::Px(0.0),
    )
}

/// A background painted for `theme`, with its themed component.
#[must_use]
pub fn background(theme: &Theme, token: ColorToken) -> (BackgroundColor, ThemedBackground) {
    (BackgroundColor(theme.color(token)), ThemedBackground(token))
}

/// A border painted for `theme`, with its themed component.
#[must_use]
pub fn border(theme: &Theme, border: ThemedBorder) -> (BorderColor, ThemedBorder) {
    (border_color(*theme, border), border)
}

/// A hard shadow painted for `theme`, with its themed component.
#[must_use]
pub fn shadow(theme: &Theme, token: ColorToken, offset: f32) -> (BoxShadow, ThemedShadow) {
    (
        hard_shadow(theme.color(token), offset),
        ThemedShadow { token, offset },
    )
}

/// An outline of `width` and `offset` pixels painted for `theme`, with its
/// themed component.
#[must_use]
pub fn outline(
    theme: &Theme,
    token: ColorToken,
    width: f32,
    offset: f32,
) -> (Outline, ThemedOutline) {
    (
        Outline {
            width: Val::Px(width),
            offset: Val::Px(offset),
            color: theme.color(token),
        },
        ThemedOutline(token),
    )
}

/// A chrome bar of `height` pixels painted for `theme`, with its component.
#[must_use]
pub fn chrome_bar(theme: &Theme, height: f32) -> (BackgroundGradient, ChromeBar) {
    (chrome_bar_gradient(*theme, height), ChromeBar { height })
}

/// A ramp rule painted for `theme`, with its themed component.
#[must_use]
pub fn ramp(theme: &Theme) -> (BackgroundGradient, ThemedRamp) {
    (ramp_gradient(*theme), ThemedRamp)
}

/// Repaints every ramp rule when it was added or the [`Theme`] resource changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub fn apply_ramp(theme: Res<Theme>, mut ramps: Query<(Ref<ThemedRamp>, &mut BackgroundGradient)>) {
    let changed = theme.is_changed();
    for (themed, mut painted) in &mut ramps {
        if changed || themed.is_changed() {
            *painted = ramp_gradient(*theme);
        }
    }
}

/// Paints every themed entity whose themed component was added or changed,
/// and every themed entity when the [`Theme`] resource changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub fn apply_theme(
    theme: Res<Theme>,
    mut backgrounds: Query<(Ref<ThemedBackground>, &mut BackgroundColor)>,
    mut borders: Query<(Ref<ThemedBorder>, &mut BorderColor)>,
    mut texts: Query<(Ref<ThemedText>, &mut TextColor)>,
    mut shadows: Query<(Ref<ThemedShadow>, &mut BoxShadow)>,
    mut outlines: Query<(Ref<ThemedOutline>, &mut Outline)>,
    mut bars: Query<(Ref<ChromeBar>, &mut BackgroundGradient)>,
) {
    let changed = theme.is_changed();
    for (themed, mut painted) in &mut backgrounds {
        if changed || themed.is_changed() {
            painted.0 = theme.color(themed.0);
        }
    }
    for (themed, mut painted) in &mut borders {
        if changed || themed.is_changed() {
            *painted = border_color(*theme, *themed);
        }
    }
    for (themed, mut painted) in &mut texts {
        if changed || themed.is_changed() {
            painted.0 = theme.color(themed.0);
        }
    }
    for (themed, mut painted) in &mut shadows {
        if changed || themed.is_changed() {
            *painted = hard_shadow(theme.color(themed.token), themed.offset);
        }
    }
    for (themed, mut painted) in &mut outlines {
        if changed || themed.is_changed() {
            painted.color = theme.color(themed.0);
        }
    }
    for (themed, mut painted) in &mut bars {
        if changed || themed.is_changed() {
            *painted = chrome_bar_gradient(*theme, themed.height);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{
        App, BackgroundColor, BorderColor, Color, Entity, Outline, TextColor, Update, Val, World,
    };
    use bevy::ui::{BackgroundGradient, BoxShadow, Gradient};

    use super::{
        apply_theme, background, border, chrome_bar, chrome_bar_stops, outline, shadow,
        ThemedBackground, ThemedBorder, ThemedText,
    };
    use crate::theme::{ColorToken, Theme};

    fn painted_app(theme: Theme) -> App {
        let mut app = App::new();
        app.insert_resource(theme);
        app.add_systems(Update, apply_theme);
        app
    }

    fn background_of(world: &World, entity: Entity) -> Color {
        world
            .entity(entity)
            .get::<BackgroundColor>()
            .map(|painted| painted.0)
            .unwrap_or_default()
    }

    #[test]
    fn apply_theme_paints_a_themed_entity_on_add() {
        let mut app = painted_app(Theme::observer());
        let entity = app
            .world_mut()
            .spawn((
                BackgroundColor(Color::NONE),
                ThemedBackground(ColorToken::Plate),
            ))
            .id();
        app.update();
        assert_eq!(
            background_of(app.world(), entity),
            Theme::observer().color(ColorToken::Plate)
        );
    }

    #[test]
    fn apply_theme_repaints_every_entity_when_the_theme_changes() {
        let play = Theme::play();
        let tokens = [ColorToken::Plate, ColorToken::Field, ColorToken::Gold];
        let mut app = painted_app(play);
        let ids: Vec<Entity> = tokens
            .into_iter()
            .map(|token| app.world_mut().spawn(background(&play, token)).id())
            .collect();
        app.update();
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        let observer = Theme::observer();
        for (entity, token) in ids.into_iter().zip(tokens) {
            assert_eq!(background_of(app.world(), entity), observer.color(token));
        }
        assert_ne!(
            observer.color(ColorToken::Plate),
            play.color(ColorToken::Plate)
        );
    }

    #[test]
    fn bevel_is_light_on_top_and_left_dark_on_bottom_and_right() {
        let themed = ThemedBorder::bevel(ColorToken::Chrome1, ColorToken::Chrome3);
        assert_eq!(themed.top, ColorToken::Chrome1);
        assert_eq!(themed.left, ColorToken::Chrome1);
        assert_eq!(themed.bottom, ColorToken::Chrome3);
        assert_eq!(themed.right, ColorToken::Chrome3);
        let theme = Theme::play();
        let (painted, _): (BorderColor, _) = border(&theme, themed);
        assert_eq!(painted.top, theme.color(ColorToken::Chrome1));
        assert_eq!(painted.right, theme.color(ColorToken::Chrome3));
    }

    #[test]
    fn a_28px_chrome_bar_has_hard_bands_at_the_specified_pixels() {
        let theme = Theme::play();
        let points: Vec<f32> = chrome_bar_stops(theme, 28.0)
            .iter()
            .map(|stop| match stop.point {
                Val::Px(px) => px,
                other => panic!("stop is not in pixels: {other:?}"),
            })
            .collect();
        assert_eq!(
            points,
            [0.0, 2.0, 2.0, 22.0, 22.0, 23.0, 23.0, 26.0, 26.0, 28.0]
        );
        let (gradient, _): (BackgroundGradient, _) = chrome_bar(&theme, 28.0);
        assert_eq!(gradient.0.len(), 1);
    }

    const BAR_TOKENS: [ColorToken; 5] = [
        ColorToken::Chrome1,
        ColorToken::Chrome2,
        ColorToken::Chrome4,
        ColorToken::Chrome3,
        ColorToken::Shadow,
    ];

    #[test]
    fn chrome_bar_stop_colours_follow_the_band_order() {
        let theme = Theme::play();
        let stops = chrome_bar_stops(theme, 28.0);
        for (band, token) in BAR_TOKENS.into_iter().enumerate() {
            let expected = theme.color(token);
            assert_eq!(stops[band * 2].color, expected, "band {band} start");
            assert_eq!(stops[band * 2 + 1].color, expected, "band {band} end");
        }
    }

    #[test]
    fn a_shadow_is_hard_with_no_spread_and_no_blur() {
        let theme = Theme::play();
        let (painted, themed) = shadow(&theme, ColorToken::Shadow, 6.0);
        let style = painted.0[0];
        assert_eq!(style.x_offset, Val::Px(6.0));
        assert_eq!(style.y_offset, Val::Px(6.0));
        assert_eq!(style.spread_radius, Val::Px(0.0));
        assert_eq!(style.blur_radius, Val::Px(0.0));
        assert_eq!(style.color, theme.color(ColorToken::Shadow));
        assert!((themed.offset - 6.0).abs() < f32::EPSILON);
    }

    fn first_gradient_colors(world: &World, entity: Entity) -> Vec<Color> {
        let gradient = world.entity(entity).get::<BackgroundGradient>();
        match gradient.and_then(|painted| painted.0.first()) {
            Some(Gradient::Linear(linear)) => linear.stops.iter().map(|stop| stop.color).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_theme_switch_repaints_every_target() {
        let play = Theme::play();
        let mut app = painted_app(play);
        let bevel = ThemedBorder::bevel(ColorToken::Chrome1, ColorToken::Chrome3);
        let border_entity = app.world_mut().spawn(border(&play, bevel)).id();
        let text_entity = app
            .world_mut()
            .spawn((
                TextColor(play.color(ColorToken::Ink)),
                ThemedText(ColorToken::Ink),
            ))
            .id();
        let shadow_entity = app
            .world_mut()
            .spawn(shadow(&play, ColorToken::Shadow, 6.0))
            .id();
        let outline_entity = app
            .world_mut()
            .spawn(outline(&play, ColorToken::Gold, 2.0, 1.0))
            .id();
        let bar_entity = app.world_mut().spawn(chrome_bar(&play, 28.0)).id();
        app.update();
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();

        let observer = Theme::observer();
        let world = app.world();
        let painted = world.entity(border_entity).get::<BorderColor>();
        assert_eq!(
            painted.map(|b| b.top),
            Some(observer.color(ColorToken::Chrome1))
        );
        assert_eq!(
            painted.map(|b| b.left),
            Some(observer.color(ColorToken::Chrome1))
        );
        assert_eq!(
            painted.map(|b| b.bottom),
            Some(observer.color(ColorToken::Chrome3))
        );
        assert_eq!(
            painted.map(|b| b.right),
            Some(observer.color(ColorToken::Chrome3))
        );
        assert_eq!(
            world.entity(text_entity).get::<TextColor>().map(|c| c.0),
            Some(observer.color(ColorToken::Ink))
        );
        let shadow_style = world
            .entity(shadow_entity)
            .get::<BoxShadow>()
            .map(|s| s.0[0]);
        assert_eq!(
            shadow_style.map(|s| s.color),
            Some(observer.color(ColorToken::Shadow))
        );
        assert_eq!(shadow_style.map(|s| s.spread_radius), Some(Val::Px(0.0)));
        assert_eq!(shadow_style.map(|s| s.blur_radius), Some(Val::Px(0.0)));
        assert_eq!(
            world
                .entity(outline_entity)
                .get::<Outline>()
                .map(|o| o.color),
            Some(observer.color(ColorToken::Gold))
        );
        let stops = first_gradient_colors(world, bar_entity);
        assert_eq!(stops.len(), 10);
        for (band, token) in BAR_TOKENS.into_iter().enumerate() {
            assert_eq!(stops[band * 2], observer.color(token), "band {band}");
        }
        assert_ne!(
            observer.color(ColorToken::Chrome2),
            play.color(ColorToken::Chrome2)
        );
    }

    #[test]
    fn a_changed_themed_component_repaints_only_its_own_entity() {
        let theme = Theme::play();
        let mut app = painted_app(theme);
        let changed = app
            .world_mut()
            .spawn(background(&theme, ColorToken::Plate))
            .id();
        let sibling = app
            .world_mut()
            .spawn(background(&theme, ColorToken::Plate))
            .id();
        app.update();
        for entity in [changed, sibling] {
            if let Some(mut painted) = app
                .world_mut()
                .entity_mut(entity)
                .get_mut::<BackgroundColor>()
            {
                painted.0 = Color::NONE;
            }
        }
        if let Some(mut themed) = app
            .world_mut()
            .entity_mut(changed)
            .get_mut::<ThemedBackground>()
        {
            themed.0 = ColorToken::Gold;
        }
        app.update();
        assert_eq!(
            background_of(app.world(), changed),
            theme.color(ColorToken::Gold)
        );
        assert_eq!(background_of(app.world(), sibling), Color::NONE);
    }
}
