//! What the pages of the market lay their parts with: a text that a reading writes, a plate, and a chart of closes.

use babylon_interface::kit::columns::{self, Column};
use babylon_interface::kit::plate;
use babylon_interface::kit::{card_table as lay_out, BodyPadding, PartState, PlateSpec};
use babylon_interface::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_4,
};
use bevy::prelude::*;

use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;

/// A figure's chart keeps room for this many closes: two years of them.
const CLOSES_TO_COME: usize = 26;

/// Lays a page's parts.
pub(super) struct Hand<'a, 'w, 's> {
    pub(super) commands: &'a mut Commands<'w, 's>,
    pub(super) theme: &'a Theme,
    pub(super) fonts: &'a InterfaceFonts,
}

impl Hand<'_, '_, '_> {
    /// A text that the reading writes.
    pub(super) fn says(&mut self, under: Entity, style: TypeStyle, says: impl Component) -> Entity {
        self.commands
            .spawn((
                text::text(self.theme, self.fonts, style, ColorToken::Ink, ""),
                says,
                ChildOf(under),
            ))
            .id()
    }

    /// Words that stay.
    pub(super) fn words(
        &mut self,
        under: Entity,
        style: TypeStyle,
        ink: ColorToken,
        words: &str,
    ) -> Entity {
        self.commands
            .spawn((
                text::text(self.theme, self.fonts, style, ink, words),
                ChildOf(under),
            ))
            .id()
    }

    pub(super) fn place(&mut self, under: Entity, node: Node) -> Entity {
        self.commands.spawn((node, ChildOf(under))).id()
    }

    /// A plate that fills `place`, and its body.
    pub(super) fn plate(&mut self, under: Entity, title: &str) -> Entity {
        let slots = plate::plate(
            self.commands,
            self.theme,
            self.fonts,
            PlateSpec {
                title: Some(title),
                state: PartState::Neutral,
                body: BodyPadding::Padded,
                footer: false,
            },
        );
        self.commands
            .entity(slots.root)
            .insert((lay_out::filling(lay_out::file(0.0)), ChildOf(under)));
        slots.body
    }

    /// A figure of the head, under what it is.
    pub(super) fn figure(&mut self, under: Entity, label: &str, says: impl Component) {
        let place = self.place(under, lay_out::file(SPACE_4));
        self.words(place, TypeStyle::Caption, ColorToken::InkMuted, label);
        self.says(place, TypeStyle::CardHeading, says);
    }

    /// The page's own ground, for no camera draws a world here. It covers the window under the bars while `state` holds.
    pub(super) fn ground(&mut self, state: impl States) {
        self.commands.spawn((
            lay_out::backdrop(0.0),
            themed::background(self.theme, ColorToken::Field),
            KitSurface(SurfaceId::Market),
            DespawnOnExit(state),
            GlobalZIndex(-1),
            Pickable::IGNORE,
        ));
    }
}

/// What part `own` is of `whole`, from nothing to all of it.
pub(super) fn part_of(own: i128, whole: i128) -> f32 {
    if own <= 0 || whole <= 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a length on the screen, in thousandths"
    )]
    let thousandths = (1_000 * own.min(whole) / whole) as f32;
    thousandths / 1_000.0
}

/// Sets a bar's inked part to `part` of its length.
pub(super) fn ink_to(node: &mut Mut<Node>, part: f32) {
    let width = percent(100.0 * part);
    if node.width != width {
        node.width = width;
    }
}

/// The columns of a figure's closes, the last one lit.
pub(super) fn closes(figure: impl Iterator<Item = i128>, ink: ColorToken) -> Vec<Column> {
    let figure: Vec<i128> = figure.collect();
    let highest = figure.iter().copied().max().unwrap_or(0);
    let last = figure.len().saturating_sub(1);
    figure
        .iter()
        .enumerate()
        .map(|(at, value)| Column {
            height: part_of(*value, highest),
            ink: if at == last { ColorToken::Gold } else { ink },
        })
        .collect()
}

/// Draws `figure` in `frame`, in place of what the frame held.
pub(super) fn draw(
    commands: &mut Commands,
    theme: Theme,
    frame: Entity,
    held: Option<&Children>,
    figure: &[Column],
) {
    for child in held.into_iter().flatten() {
        commands.entity(*child).despawn();
    }
    if !figure.is_empty() {
        let drawn = columns::columns(commands, &theme, CLOSES_TO_COME, figure);
        commands.entity(frame).add_child(drawn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_stands_on_nothing_and_its_highest_close_is_whole() {
        let drawn = closes([50, 100, 25].into_iter(), ColorToken::Chrome2);
        let heights: Vec<f32> = drawn.iter().map(|column| column.height).collect();
        assert_eq!(heights, [0.5, 1.0, 0.25]);
        assert_eq!(
            drawn.iter().map(|column| column.ink).collect::<Vec<_>>(),
            [ColorToken::Chrome2, ColorToken::Chrome2, ColorToken::Gold]
        );
        assert_eq!(closes(std::iter::empty(), ColorToken::Chrome2).len(), 0);
    }
}
