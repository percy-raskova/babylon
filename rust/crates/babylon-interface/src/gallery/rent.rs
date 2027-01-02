//! The `rent` page: Φ, the sign of imperial rent, as it burns in five made-up readings and at the sizes it is used at.

use bevy::prelude::{
    AlignItems, ChildSpawnerCommands, Commands, Entity, FlexDirection, FlexWrap, JustifyContent,
    Node, UiRect, Val,
};

use crate::kit::{self, ImperialRent};
use crate::theme::{text, ColorToken, InterfaceFonts, Theme, ThemedBackground, TypeStyle};

/// The side of a large sign.
const LARGE: f32 = 380.0;
/// The sides of the small ones: over the home map, beside a figure, on a card and in a line of news.
const SMALL: [f32; 4] = [220.0, 96.0, 48.0, 32.0];

/// A made-up county, in millions of hours.
const fn made_up(worked: u64, worth: u64, lost: f32) -> ImperialRent {
    ImperialRent {
        worked,
        worth,
        bright: 1.0 - lost,
        lost,
    }
}

const FLOWS: ImperialRent = made_up(200, 420, 0.0);
const BREAKS: ImperialRent = made_up(180, 240, 0.73);
const CAUGHT: ImperialRent = made_up(200, 68, 0.0);
const EMPTY: ImperialRent = made_up(0, 0, 0.0);

fn row(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(gap),
        ..Node::default()
    }
}

fn told(
    row: &mut ChildSpawnerCommands,
    (theme, fonts): (&Theme, &InterfaceFonts),
    (reading, side): (ImperialRent, f32),
    words: &str,
) {
    row.spawn(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..Node::default()
    })
    .with_children(|place| {
        place.spawn(kit::imperial_rent(reading, side));
        place.spawn(text::text(
            theme,
            fonts,
            TypeStyle::Body,
            ColorToken::Ink,
            words,
        ));
    });
}

/// Spawns the page.
pub(super) fn spawn(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(24.0)),
                ..Node::default()
            },
            ThemedBackground(ColorToken::Field),
            bevy::prelude::BackgroundColor(theme.color(ColorToken::Field)),
        ))
        .with_children(|page| {
            page.spawn(row(24.0)).with_children(|large| {
                for (reading, words) in [
                    (FLOWS, "The rent flows. Made-up numbers."),
                    (BREAKS, "Four regions have broken free. Made-up numbers."),
                ] {
                    told(large, (&theme, fonts), (reading, LARGE), words);
                }
            });
            page.spawn(row(16.0)).with_children(|small| {
                for side in SMALL {
                    small.spawn(kit::imperial_rent(FLOWS, side));
                }
                for (reading, words) in [(CAUGHT, "Where it takes"), (EMPTY, "No hours")] {
                    told(small, (&theme, fonts), (reading, 160.0), words);
                }
                for side in &SMALL[1..] {
                    small.spawn(kit::imperial_rent(BREAKS, *side));
                }
            });
        })
        .id()
}
