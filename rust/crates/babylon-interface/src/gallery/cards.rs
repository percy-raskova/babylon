//! The `cards` page: a card of every kind, both backs, a strip and every glyph.

use bevy::prelude::{
    Added, ChildSpawnerCommands, Commands, Component, Entity, Node, Query, Res, UiRect, Val,
};

use crate::kit::card_face;
use crate::kit::{card_table, CardFaceSpec, CardMotion, Pose, Press, Stroke};
use crate::theme::{
    CardBack, CardPrints, CardStock, ColorToken, Glyph, InterfaceFonts, PrintedGlyph, Theme,
    ThemedBackground,
};

/// The root of the page. Its cards are laid when the prints are there to print them.
#[derive(Component)]
pub(super) struct CardsPage;

/// Spawns the page's root.
pub(super) fn spawn(commands: &mut Commands, theme: Theme) -> Entity {
    commands
        .spawn((
            CardsPage,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(24.0)),
                ..card_table::file(24.0)
            },
            ThemedBackground(ColorToken::Field),
            bevy::prelude::BackgroundColor(theme.color(ColorToken::Field)),
        ))
        .id()
}

/// What each stock is for, as its card on the page says it.
const fn words(stock: CardStock) -> (&'static str, &'static str) {
    match stock {
        CardStock::Handbill => ("Handbill", "Ours, in Contact"),
        CardStock::Form => ("Form", "The State's"),
        CardStock::Ticket => ("Ticket", "A practice"),
        CardStock::Clipping => ("Clipping", "A report"),
        CardStock::Bill => ("Bill", "Before a body"),
        CardStock::Index => ("Index", "What we ask"),
        CardStock::Pamphlet => ("Pamphlet", "A line"),
    }
}

fn faces(rank: &mut ChildSpawnerCommands, press: Press<'_>) {
    let suits = [
        (Glyph::Barricade, "Street", Stroke::Solid, "solid"),
        (Glyph::Eye, "Eyes", Stroke::Heavy, "heavy"),
        (Glyph::Speech, "Word", Stroke::Thin, "thin"),
    ];
    for (stock, (glyph, suit, stroke, strength)) in
        CardStock::ALL.into_iter().zip(suits.into_iter().cycle())
    {
        let (name, small_print) = words(stock);
        let spec = CardFaceSpec {
            stock,
            name: name.to_owned(),
            picture: None,
            suit: Some((glyph, suit.to_owned())),
            strength: Some((stroke, strength.to_owned())),
            small_print: small_print.to_owned(),
        };
        rank.spawn(card_table::card_place()).with_children(|place| {
            card_face::print_face(place, press, &spec, CardMotion::lying(Pose::FLAT));
        });
        if stock == CardStock::Form {
            rank.spawn(card_table::strip_place())
                .with_children(|place| {
                    card_face::print_strip(place, press, &spec, CardMotion::lying(Pose::FLAT));
                });
        }
    }
}

/// Lays the cards on a page that has just opened.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn lay(
    mut commands: Commands,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
    prints: Res<CardPrints>,
    pages: Query<Entity, Added<CardsPage>>,
) {
    let press = Press {
        theme: &theme,
        fonts: &fonts,
        prints: &prints,
    };
    for page in &pages {
        commands.entity(page).with_children(|page| {
            page.spawn(card_table::rank(14.0))
                .with_children(|rank| faces(rank, press));
            page.spawn(card_table::rank(14.0)).with_children(|rank| {
                for back in [CardBack::Red, CardBack::Steel] {
                    rank.spawn(card_table::card_place()).with_children(|place| {
                        card_face::print_back(
                            place,
                            press,
                            back,
                            1.0,
                            CardMotion::lying(Pose::FLAT),
                        );
                    });
                }
                rank.spawn(card_table::filling(card_table::spread(10.0)))
                    .with_children(|glyphs| {
                        for glyph in Glyph::ALL {
                            glyphs.spawn((
                                card_table::glyph_place(48.0),
                                PrintedGlyph {
                                    glyph,
                                    ink: ColorToken::Ink,
                                },
                            ));
                        }
                    });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support;
    use super::super::GalleryPage;
    use crate::kit::CardDrawing;
    use crate::theme::{CardStock, Glyph, PrintedGlyph, Theme};

    #[test]
    fn the_page_shows_every_stock_both_backs_and_every_glyph() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = test_support::page_app(theme, GalleryPage::Cards);
            // Every stock, one strip and two backs.
            assert_eq!(
                test_support::count::<CardDrawing>(&mut app),
                CardStock::ALL.len() + 3
            );
            assert!(test_support::count::<PrintedGlyph>(&mut app) >= Glyph::ALL.len());
        }
    }
}
