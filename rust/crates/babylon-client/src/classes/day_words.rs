//! What one row of the day's sheet says of its hours, in words: the row under the pointer, else the one that the keys
//! have reached, else the one of what is picked. The rows themselves have bars and a name alone, so the sheet can be read
//! at a glance (ADR573).
//!
//! The words stand at one place under the sheet, so no row moves as the pointer goes down them.

use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_2,
};
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use super::day::{Row, Sheet};

/// The room that the words keep, whether they are long or short.
const HIGH: f32 = 68.0;

/// The line over them, under which the rows go as they scroll.
const RULE: f32 = 1.0;

/// The part of the sheet that a row takes, by the row's place in [`Sheet::rows`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Hovered)]
pub(super) struct RowOf(pub(super) usize);

/// The pointer is seen over a row, and what lies under it is too.
pub(super) const SEEN: Pickable = Pickable {
    should_block_lower: false,
    is_hoverable: true,
};

/// A line of the words.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Says {
    Name,
    Hours,
    Dollars,
}

/// Lays the empty words under the sheet.
pub(super) fn lay(
    commands: &mut Commands,
    under: Entity,
    (theme, fonts): (&Theme, &InterfaceFonts),
) {
    let place = lay_out::upright(lay_out::file(SPACE_2), HIGH);
    let slot = commands
        .spawn((place, Pickable::IGNORE, ChildOf(under)))
        .id();
    commands.spawn((
        lay_out::high(Node::default(), RULE),
        themed::background(theme, ColorToken::PrintMuted),
        Pickable::IGNORE,
        ChildOf(slot),
    ));
    for (line, style, ink) in [
        (Says::Name, TypeStyle::BodySmStrong, ColorToken::PrintRed),
        (Says::Hours, TypeStyle::BodySm, ColorToken::Print),
        (Says::Dollars, TypeStyle::BodySm, ColorToken::Print),
    ] {
        commands.spawn((
            line,
            text::text(theme, fonts, style, ink, ""),
            ChildOf(slot),
        ));
    }
}

/// Where the player is on the sheet.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Reached<'w, 's> {
    rows: Query<'w, 's, (&'static RowOf, &'static Hovered)>,
    of: Query<'w, 's, &'static RowOf>,
    over: Query<'w, 's, &'static ChildOf>,
    focus: Option<Res<'w, InputFocus>>,
    keys: Option<Res<'w, InputFocusVisible>>,
}

impl Reached<'_, '_> {
    fn by_pointer(&self) -> Option<usize> {
        let mut rows = self.rows.iter();
        rows.find(|(_, hovered)| hovered.get())
            .map(|(row, _)| row.0)
    }

    fn by_keys(&self) -> Option<usize> {
        self.keys.as_ref().filter(|keys| keys.0)?;
        let reached = self.focus.as_ref()?.get()?;
        std::iter::once(reached)
            .chain(self.over.iter_ancestors(reached))
            .find_map(|entity| self.of.get(entity).ok())
            .map(|row| row.0)
    }

    pub(super) fn row(&self) -> Option<usize> {
        self.by_pointer().or_else(|| self.by_keys())
    }
}

/// Writes the words of the row that the player is on.
pub(super) fn write(
    sheet: Option<&Sheet>,
    reached: Option<usize>,
    lines: &mut Query<(&Says, &mut Text)>,
) {
    let row = sheet.and_then(|sheet| {
        let at = reached.unwrap_or(sheet.picked);
        sheet.rows().nth(at)
    });
    let (hours, dollars) = row.map(Row::told).unwrap_or_default();
    for (line, mut words) in lines {
        let next = match line {
            Says::Name => row.map_or("", |row| row.name.as_str()),
            Says::Hours => &hours,
            Says::Dollars => dollars.as_deref().unwrap_or_default(),
        };
        if words.0 != next {
            next.clone_into(&mut words.0);
        }
    }
}
