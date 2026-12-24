//! The face and the back of a playing card.
//!
//! Each kind of card is printed on a stock of its own, and the stock is told by its outline, its paper
//! and where its rules run, so two kinds are told apart with no colour and no word. What every face says
//! is the same: a name, a picture, what it plays, how strongly, and one line of small print. Strength is
//! a word set beside a stroke of ink that grows heavier with it, and never a figure.

use bevy::prelude::{
    AlignItems, Alpha, BorderColor, ChildSpawnerCommands, Component, Entity, FlexDirection,
    ImageNode, JustifyContent, Node, Overflow, Pickable, PositionType, Text, TextFont, TextLayout,
    UiRect, Val,
};
use bevy::text::{FontSize, FontSource, FontWeight, LineBreak, LineHeight};
use bevy::ui::FocusPolicy;

use super::card_motion::CardMotion;
use crate::theme::{
    CardBack, CardPrints, CardStock, ColorToken, Glyph, InterfaceFonts, Theme, ThemedBackground,
    ThemedBorder, ThemedText,
};

/// The size a card is shown at, and the height of the strip that shows when another lies over it.
pub const CARD_WIDTH: f32 = 152.0;
/// See [`CARD_WIDTH`].
pub const CARD_HEIGHT: f32 = 220.0;
/// See [`CARD_WIDTH`].
pub const CARD_STRIP: f32 = 62.0;

/// The drawing of a card: the node that moves. Its parent keeps the card's place and takes the pointer.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct CardDrawing;

/// How strongly a card plays, as the weight of a stroke of ink.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stroke {
    /// A hairline.
    Thin,
    /// A rule.
    Solid,
    /// A bar.
    Heavy,
}

impl Stroke {
    const fn height(self) -> f32 {
        match self {
            Self::Thin => 2.0,
            Self::Solid => 5.0,
            Self::Heavy => 10.0,
        }
    }
}

/// What a face says.
#[derive(Clone, Debug)]
pub struct CardFaceSpec {
    /// What the card is printed on.
    pub stock: CardStock,
    /// Its name.
    pub name: String,
    /// Its picture.
    pub picture: Option<ImageNode>,
    /// The glyph and the word of what it plays.
    pub suit: Option<(Glyph, String)>,
    /// How strongly, as a stroke and as a word.
    pub strength: Option<(Stroke, String)>,
    /// One line of small print.
    pub small_print: String,
}

/// Where a stock leaves room for each part, in pixels of the shown card, and how it is set.
struct Setting {
    /// Left and right margins of everything.
    margins: (f32, f32),
    /// The top and the height of the name.
    name: (f32, f32),
    name_ink: ColorToken,
    /// The top and the height of the picture.
    picture: (f32, f32),
    /// The top of the foot, where the suit, the strength and the small print stand.
    foot: f32,
    ink: ColorToken,
    /// The ink of the strength's stroke.
    stroke: ColorToken,
    faint: ColorToken,
    /// Whether the name is typed or set in the poster face.
    hand: Hand,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hand {
    Poster,
    Typed,
}

const fn setting(stock: CardStock) -> Setting {
    let print = Setting {
        margins: (12.0, 12.0),
        name: (9.0, 25.0),
        name_ink: ColorToken::Paper,
        picture: (43.0, 94.0),
        foot: 146.0,
        ink: ColorToken::Print,
        stroke: ColorToken::PrintRed,
        faint: ColorToken::PrintMuted,
        hand: Hand::Poster,
    };
    match stock {
        CardStock::Handbill | CardStock::Index => print,
        CardStock::Pamphlet => Setting {
            margins: (24.0, 16.0),
            name_ink: ColorToken::Print,
            ..print
        },
        CardStock::Form => Setting {
            margins: (22.0, 12.0),
            name: (10.0, 22.0),
            name_ink: ColorToken::FormInk,
            picture: (36.0, 100.0),
            foot: 145.0,
            ink: ColorToken::FormInk,
            stroke: ColorToken::FormInk,
            faint: ColorToken::FormInk,
            hand: Hand::Typed,
        },
        CardStock::Ticket => Setting {
            margins: (18.0, 18.0),
            name: (14.0, 24.0),
            name_ink: ColorToken::Print,
            picture: (40.0, 88.0),
            foot: 136.0,
            faint: ColorToken::Print,
            ..print
        },
        CardStock::Clipping => Setting {
            margins: (12.0, 12.0),
            name: (12.0, 22.0),
            name_ink: ColorToken::Print,
            picture: (40.0, 88.0),
            foot: 134.0,
            stroke: ColorToken::Print,
            faint: ColorToken::Print,
            ..print
        },
        CardStock::Bill => Setting {
            margins: (14.0, 14.0),
            name: (17.0, 22.0),
            name_ink: ColorToken::FormInk,
            picture: (44.0, 94.0),
            foot: 146.0,
            ink: ColorToken::FormInk,
            stroke: ColorToken::CrimsonDeep,
            faint: ColorToken::FormInk,
            hand: Hand::Poster,
        },
    }
}

/// What a printer needs: the theme, the type and the sheets.
#[derive(Clone, Copy, Debug)]
pub struct Press<'a> {
    /// The colours.
    pub theme: &'a Theme,
    /// The type.
    pub fonts: &'a InterfaceFonts,
    /// The sheets.
    pub prints: &'a CardPrints,
}

/// Text on a card. It is sized for the card, not from the interface's type styles, which are set for plates.
fn line(
    press: Press,
    words: &str,
    size: f32,
    ink: ColorToken,
    hand: Hand,
) -> impl bevy::prelude::Bundle {
    let font = match hand {
        Hand::Poster => FontSource::Handle(press.fonts.display.clone()),
        // The engine's own fixed-width face stands for the typewriter.
        Hand::Typed => FontSource::default(),
    };
    (
        Text::new(words),
        TextFont {
            font,
            font_size: FontSize::Px(size),
            weight: FontWeight(600),
            ..TextFont::default()
        },
        LineHeight::RelativeToFont(1.0),
        bevy::prelude::TextColor(press.theme.color(ink)),
        ThemedText(ink),
        TextLayout::linebreak(LineBreak::WordBoundary),
        Pickable::IGNORE,
        FocusPolicy::Pass,
    )
}

/// A box on the card, `top` pixels down and `height` high, between the stock's margins.
fn slot(setting: &Setting, top: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(setting.margins.0),
        right: Val::Px(setting.margins.1),
        top: Val::Px(top),
        height: Val::Px(height),
        ..Node::default()
    }
}

/// The node every part of a drawing ignores the pointer with.
const fn still() -> (Pickable, FocusPolicy) {
    (Pickable::IGNORE, FocusPolicy::Pass)
}

/// The width of a card's head under which a name is set smaller.
const NARROW: f32 = 118.0;

/// The size of a name that has to fit a card's head on one line.
fn name_size(name: &str, set: &Setting) -> f32 {
    // A stock with wide margins has the room of two letters less.
    let narrow = CARD_WIDTH - set.margins.0 - set.margins.1 < NARROW;
    let long = name.chars().count() + if narrow { 2 } else { 0 };
    match set.hand {
        Hand::Poster => match long {
            0..=11 => 23.0,
            12..=15 => 20.0,
            16..=18 => 17.0,
            _ => 14.0,
        },
        Hand::Typed => match long {
            0..=9 => 16.0,
            10..=13 => 14.0,
            _ => 12.0,
        },
    }
}

/// Prints a face into `place`, the node that keeps the card's place, and returns the drawing.
///
/// `place` must be [`CARD_WIDTH`] wide. It may be lower than [`CARD_HEIGHT`]; the drawing keeps its size.
pub fn print_face(
    place: &mut ChildSpawnerCommands,
    press: Press,
    spec: &CardFaceSpec,
    motion: CardMotion,
) -> Entity {
    let set = setting(spec.stock);
    place
        .spawn((body(), CardDrawing, motion, still()))
        .with_children(|card| {
            sheet(card, press, press.prints.stock(spec.stock));
            card.spawn((
                Node {
                    align_items: AlignItems::Center,
                    justify_content: if spec.stock == CardStock::Ticket {
                        JustifyContent::Center
                    } else {
                        JustifyContent::FlexStart
                    },
                    padding: UiRect::left(Val::Px(if spec.stock == CardStock::Handbill {
                        6.0
                    } else {
                        2.0
                    })),
                    ..slot(&set, set.name.0, set.name.1)
                },
                still(),
            ))
            .with_child(line(
                press,
                &spec.name.to_uppercase(),
                name_size(&spec.name, &set),
                set.name_ink,
                set.hand,
            ));
            if let Some(picture) = &spec.picture {
                card.spawn((
                    slot(&set, set.picture.0, set.picture.1),
                    picture.clone(),
                    still(),
                ));
            }
            print_foot(card, press, spec, &set);
        })
        .id()
}

/// The rule between a card's picture and what is printed under it, on the stocks that bring none.
const FOOT_RULE: f32 = 2.0;

fn print_foot(card: &mut ChildSpawnerCommands, press: Press, spec: &CardFaceSpec, set: &Setting) {
    let rule = match spec.stock {
        CardStock::Handbill | CardStock::Bill | CardStock::Form => FOOT_RULE,
        _ => 0.0,
    };
    card.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            border: UiRect::top(Val::Px(rule)),
            padding: UiRect::top(Val::Px(2.0)),
            ..slot(set, set.foot - 4.0, CARD_HEIGHT - set.foot - 12.0)
        },
        BorderColor::all(press.theme.color(set.ink)),
        ThemedBorder::all(set.ink),
        still(),
    ))
    .with_children(|foot| {
        foot.spawn((
            Node {
                align_items: AlignItems::Center,
                height: Val::Px(21.0),
                column_gap: Val::Px(5.0),
                ..Node::default()
            },
            still(),
        ))
        .with_children(|row| {
            if let Some((glyph, word)) = &spec.suit {
                let mut mark = press.prints.glyph(*glyph);
                mark.color = press.theme.color(set.ink);
                row.spawn((
                    Node {
                        width: Val::Px(21.0),
                        height: Val::Px(21.0),
                        flex_shrink: 0.0,
                        ..Node::default()
                    },
                    mark,
                    still(),
                ));
                row.spawn(line(
                    press,
                    &word.to_uppercase(),
                    15.0,
                    set.ink,
                    Hand::Poster,
                ));
            }
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    ..Node::default()
                },
                still(),
            ));
            if let Some((_, word)) = &spec.strength {
                row.spawn(line(
                    press,
                    &word.to_uppercase(),
                    15.0,
                    set.stroke,
                    Hand::Poster,
                ));
            }
        });
        if let Some((stroke, _)) = &spec.strength {
            foot.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(10.0),
                    align_items: AlignItems::Center,
                    ..Node::default()
                },
                still(),
            ))
            .with_child((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(stroke.height()),
                    ..Node::default()
                },
                bevy::prelude::BackgroundColor(press.theme.color(set.stroke)),
                ThemedBackground(set.stroke),
                still(),
            ));
        }
        if !spec.small_print.is_empty() {
            foot.spawn(line(
                press,
                &spec.small_print,
                13.0,
                set.faint,
                Hand::Poster,
            ));
        }
    });
}

fn body() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        width: Val::Px(CARD_WIDTH),
        height: Val::Px(CARD_HEIGHT),
        ..Node::default()
    }
}

/// How much of the table a card darkens beside it.
const SHADE: f32 = 0.5;

/// The sheet and the hard shadow it throws: the same outline, moved right and down.
fn sheet(card: &mut ChildSpawnerCommands, press: Press, image: ImageNode) {
    let mut shade = image.clone();
    shade.color = press.theme.color(ColorToken::Shadow).with_alpha(SHADE);
    card.spawn((
        Node {
            left: Val::Px(4.0),
            top: Val::Px(5.0),
            ..body()
        },
        shade,
        still(),
    ));
    card.spawn((body(), image, still()));
}

/// Prints a back into `place`, `scale` times a card's size, and returns the drawing.
pub fn print_back(
    place: &mut ChildSpawnerCommands,
    press: Press,
    back: CardBack,
    scale: f32,
    motion: CardMotion,
) -> Entity {
    let small = |node: Node| Node {
        width: Val::Px(CARD_WIDTH * scale),
        height: Val::Px(CARD_HEIGHT * scale),
        ..node
    };
    let image = press.prints.back(back);
    let mut shade = image.clone();
    shade.color = press.theme.color(ColorToken::Shadow).with_alpha(SHADE);
    place
        .spawn((small(body()), CardDrawing, motion, still()))
        .with_children(|card| {
            card.spawn((
                Node {
                    left: Val::Px(2.0),
                    top: Val::Px(3.0),
                    ..small(body())
                },
                shade,
                still(),
            ));
            card.spawn((small(body()), image, still()));
        })
        .id()
}

/// The head of a card, as it shows when another card lies over the rest: its name, its suit and its strength.
/// It is [`CARD_WIDTH`] wide and [`CARD_STRIP`] high.
pub fn print_strip(
    place: &mut ChildSpawnerCommands,
    press: Press,
    spec: &CardFaceSpec,
    motion: CardMotion,
) -> Entity {
    let set = setting(spec.stock);
    let strip = Node {
        height: Val::Px(CARD_STRIP),
        overflow: Overflow::clip(),
        ..body()
    };
    place
        .spawn((strip, CardDrawing, motion, still()))
        .with_children(|card| {
            card.spawn((body(), press.prints.stock(spec.stock), still()));
            card.spawn((
                Node {
                    align_items: AlignItems::Center,
                    padding: UiRect::left(Val::Px(4.0)),
                    ..slot(&set, set.name.0, set.name.1)
                },
                still(),
            ))
            .with_child(line(
                press,
                &spec.name.to_uppercase(),
                name_size(&spec.name, &set),
                set.name_ink,
                set.hand,
            ));
            card.spawn((
                Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..slot(&set, 40.0, 18.0)
                },
                still(),
            ))
            .with_children(|row| {
                if let Some((stroke, word)) = &spec.strength {
                    row.spawn(line(
                        press,
                        &word.to_uppercase(),
                        15.0,
                        set.stroke,
                        Hand::Poster,
                    ));
                    row.spawn((
                        Node {
                            width: Val::Px(64.0),
                            height: Val::Px(stroke.height()),
                            ..Node::default()
                        },
                        bevy::prelude::BackgroundColor(press.theme.color(set.stroke)),
                        ThemedBackground(set.stroke),
                        still(),
                    ));
                }
            });
        })
        .id()
}

#[cfg(test)]
mod tests {
    use super::{setting, Stroke, CARD_HEIGHT};
    use crate::theme::CardStock;

    #[test]
    fn a_heavier_card_has_a_heavier_stroke() {
        assert!(Stroke::Thin.height() < Stroke::Solid.height());
        assert!(Stroke::Solid.height() < Stroke::Heavy.height());
    }

    #[test]
    fn every_stock_keeps_its_parts_apart_and_on_the_card() {
        for stock in CardStock::ALL {
            let set = setting(stock);
            assert!(set.name.0 + set.name.1 <= set.picture.0, "{stock:?}");
            assert!(set.picture.0 + set.picture.1 <= set.foot, "{stock:?}");
            assert!(set.foot < CARD_HEIGHT - 60.0, "{stock:?}");
        }
    }
}
