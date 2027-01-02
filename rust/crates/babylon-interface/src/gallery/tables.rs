//! The `tables` page: a table with rows to press, a name to press, and a figure over time.

use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::{Commands, Entity, Node, UiRect, Val};

use super::shared;
use crate::kit::{card_table, columns, link, plate, table_row};
use crate::kit::{BodyPadding, CellRoom, Column, PartState, PlateSpec, RowChosen, TableCell};
use crate::theme::{text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle};

/// Rows of the example table: a good, its price and what moved it.
const ROWS: [(&str, &str, &str); 4] = [
    ("Bread", "$3.10", "The mill's crews are out"),
    ("Coal", "$88.40", "Dearer freight"),
    ("Linen", "$12.00", "Nothing moved it"),
    ("Steel", "$641.00", "Two furnaces are cold"),
];

const HEIGHT: f32 = 34.0;

fn cells(words: [&str; 3], ink: ColorToken) -> [TableCell<'_>; 3] {
    let [name, price, why] = words;
    let cell = |room, style, ink, words| TableCell {
        room,
        style,
        ink,
        words,
    };
    [
        cell(CellRoom::Px(120.0), TypeStyle::BodySmStrong, ink, name),
        cell(CellRoom::Px(90.0), TypeStyle::ReadoutXs, ink, price),
        cell(CellRoom::Rest, TypeStyle::BodySm, ColorToken::InkMuted, why),
    ]
}

/// Spawns the page.
pub(super) fn spawn(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let titled = |title| PlateSpec {
        title: Some(title),
        state: PartState::Neutral,
        body: BodyPadding::Padded,
        footer: false,
    };
    let table = plate::plate(commands, &theme, fonts, titled("What moved"));
    let heading = cells(["Good", "Price", "Why"], ColorToken::InkFaint);
    let heading = table_row::table_heading(commands, &theme, fonts, 24.0, &heading);
    commands.entity(table.body).add_child(heading.root);
    for (index, (name, price, why)) in ROWS.into_iter().enumerate() {
        let shown = cells([name, price, why], ColorToken::Ink);
        let line = (HEIGHT, ColorToken::Plate);
        let slots = table_row::table_row(commands, &theme, fonts, line, &shown);
        if index == 1 {
            commands.entity(slots.root).insert(RowChosen);
        }
        commands.entity(table.body).add_child(slots.root);
    }
    let chart = plate::plate(commands, &theme, fonts, titled("Coal so far"));
    let owner = text::text(
        &theme,
        fonts,
        TypeStyle::Body,
        ColorToken::Ink,
        "The mine at Harlan",
    );
    let owner = commands
        .spawn(owner)
        .insert(link::link(ColorToken::Ink, ColorToken::Gold))
        .id();
    commands.entity(chart.body).add_child(owner);
    let bars: Vec<Column> = [0.4_f32, 0.5, 0.45, 0.6, 0.72, 0.7, 0.9]
        .into_iter()
        .map(|height| Column {
            height,
            ink: ColorToken::Chrome2,
        })
        .collect();
    let frame = commands
        .spawn(card_table::high(card_table::rank(0.0), 180.0))
        .id();
    let line = commands.spawn(columns::mark(&theme, 0.5)).id();
    let bars = columns::columns(commands, &theme, 12, &bars);
    commands.entity(frame).add_children(&[line, bars]);
    commands.entity(chart.body).add_child(frame);
    let page = shared::row(commands, 24.0);
    for plate in [table.root, chart.root] {
        let place = commands
            .spawn(card_table::wide(card_table::file(0.0), 480.0))
            .add_child(plate)
            .id();
        commands.entity(page).add_child(place);
    }
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(24.0)),
                ..Node::default()
            },
            themed::background(&theme, ColorToken::Field),
            TabGroup::new(0),
        ))
        .add_child(page)
        .id()
}

#[cfg(test)]
mod tests {
    use super::super::test_support;
    use super::super::GalleryPage;
    use super::ROWS;
    use crate::kit::{Columns, Link, RowChosen, TableRow};
    use crate::theme::Theme;

    #[test]
    fn the_page_shows_a_table_with_one_row_chosen_and_a_chart() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = test_support::page_app(theme, GalleryPage::Tables);
            assert_eq!(test_support::count::<TableRow>(&mut app), ROWS.len());
            assert_eq!(test_support::count::<RowChosen>(&mut app), 1);
            assert_eq!(test_support::count::<Columns>(&mut app), 1);
            assert_eq!(test_support::count::<Link>(&mut app), 1);
        }
    }
}
