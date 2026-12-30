//! How cards are laid out: ranks, files, and the places that wait for a card.

use bevy::prelude::{
    children, AlignContent, AlignItems, AlignSelf, BackgroundColor, BorderColor, Bundle,
    FlexDirection, FlexWrap, JustifyContent, Node, PositionType, Rect, UiRect, Val, Vec2,
};
use bevy::ui::Overflow;

use super::card_face::{CARD_HEIGHT, CARD_STRIP, CARD_WIDTH};
use crate::theme::{
    CardStock, ColorToken, Theme, ThemedBackground, ThemedBorder, STROKE_FRAME, STROKE_HAIR,
};

/// Things side by side, `gap` pixels apart. A negative gap lays each over the one before it.
#[must_use]
pub fn rank(gap: f32) -> Node {
    Node {
        column_gap: Val::Px(gap.max(0.0)),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        min_width: Val::Px(0.0),
        ..Node::default()
    }
}

/// Things under one another, `gap` pixels apart.
#[must_use]
pub fn file(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(gap),
        min_width: Val::Px(0.0),
        min_height: Val::Px(0.0),
        ..Node::default()
    }
}

/// Cards laid out in as many ranks as they need. The spread scrolls when it runs out of table.
#[must_use]
pub fn spread(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexStart,
        column_gap: Val::Px(gap),
        row_gap: Val::Px(gap),
        min_height: Val::Px(0.0),
        ..Node::default()
    }
}

/// What lies under everything on a plate, `inset` pixels in from its edge.
#[must_use]
pub fn backdrop(inset: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(inset),
        right: Val::Px(inset),
        top: Val::Px(inset),
        bottom: Val::Px(inset),
        ..Node::default()
    }
}

/// `node`, in the lower left corner of what it stands on, `inset` pixels in from its edges.
#[must_use]
pub fn cornered(node: Node, inset: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(inset),
        bottom: Val::Px(inset),
        ..node
    }
}

/// `node`, taking the room its neighbours leave.
#[must_use]
pub fn filling(node: Node) -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        ..node
    }
}

/// `node`, centred along its rank.
#[must_use]
pub fn centred(node: Node) -> Node {
    Node {
        justify_content: JustifyContent::Center,
        ..node
    }
}

/// `node`, going on in a new row where it runs out of room, its rows `gap` pixels apart.
#[must_use]
pub fn wrapping(node: Node, gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: Val::Px(gap),
        ..node
    }
}

/// `node`, with its ranks at its foot.
#[must_use]
pub fn footed(node: Node) -> Node {
    Node {
        align_content: AlignContent::FlexEnd,
        ..node
    }
}

/// `node`, printed on `stock`: its words keep clear of the printing at the sheet's edges.
#[must_use]
pub fn printed(node: Node, stock: CardStock) -> Node {
    Node {
        padding: stock.panel_margins(),
        flex_shrink: 0.0,
        ..node
    }
}

/// `node`, in the upper left corner of what it stands on, `inset` pixels in from its edges.
#[must_use]
pub fn headed(node: Node, inset: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(inset),
        top: Val::Px(inset),
        ..node
    }
}

/// A sheet that fills the width of its room, keeps the shape of `size`, and is never wider than `highest` hundredths
/// of the window's height.
#[must_use]
pub fn sheet(size: Vec2, highest: f32) -> Node {
    Node {
        width: Val::Percent(100.0),
        max_width: Val::Vh(highest),
        aspect_ratio: Some(size.x / size.y),
        flex_shrink: 0.0,
        ..Node::default()
    }
}

/// What covers `part` of a sheet that is `sheet` units wide and high, however large the sheet is shown.
#[must_use]
pub fn on_sheet(sheet: Vec2, part: Rect) -> Node {
    let share = |length: f32, whole: f32| Val::Percent(length / whole * 100.0);
    Node {
        position_type: PositionType::Absolute,
        left: share(part.min.x, sheet.x),
        top: share(part.min.y, sheet.y),
        width: share(part.width(), sheet.x),
        height: share(part.height(), sheet.y),
        ..Node::default()
    }
}

/// `node`, in the upper right corner of what it stands on, `inset` pixels in from its edges.
#[must_use]
pub fn pinned(node: Node, inset: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: Val::Px(inset),
        top: Val::Px(inset),
        ..node
    }
}

/// `node`, on the right of what it stands on, `inset` pixels in, and `top` pixels under its upper edge, clear of the
/// words there.
#[must_use]
pub fn pinned_under(node: Node, inset: f32, top: f32) -> Node {
    Node {
        top: Val::Px(top),
        ..pinned(node, inset)
    }
}

/// `node`, in the lower right corner of what it stands on, `inset` pixels in from its edges.
#[must_use]
pub fn pinned_low(node: Node, inset: f32) -> Node {
    Node {
        top: Val::Auto,
        bottom: Val::Px(inset),
        ..pinned(node, inset)
    }
}

/// `node`, scrolling up and down, with room for a card to lift at its edges.
#[must_use]
pub fn scrolling(node: Node) -> Node {
    Node {
        overflow: Overflow::scroll_y(),
        padding: UiRect::axes(Val::Px(6.0), Val::Px(12.0)),
        ..node
    }
}

/// `node`, `height` pixels high.
#[must_use]
pub fn high(node: Node, height: f32) -> Node {
    Node {
        height: Val::Px(height),
        flex_shrink: 0.0,
        ..node
    }
}

/// `node`, `width` pixels wide.
#[must_use]
pub fn wide(node: Node, width: f32) -> Node {
    Node {
        width: Val::Px(width),
        flex_shrink: 0.0,
        ..node
    }
}

/// `node`, at least `height` pixels high, and never pressed lower than what it holds.
#[must_use]
pub fn upright(node: Node, height: f32) -> Node {
    Node {
        min_height: Val::Px(height),
        flex_shrink: 0.0,
        ..node
    }
}

/// `node`, as high as the rank it stands in.
#[must_use]
pub fn standing_full(node: Node) -> Node {
    Node {
        align_self: AlignSelf::Stretch,
        ..node
    }
}

/// `node`, whose parts are as high as it is.
#[must_use]
pub fn stretched(node: Node) -> Node {
    Node {
        align_items: AlignItems::Stretch,
        min_height: Val::Px(0.0),
        ..node
    }
}

fn place(width: f32, height: f32) -> Node {
    Node {
        width: Val::Px(width),
        height: Val::Px(height),
        flex_shrink: 0.0,
        ..Node::default()
    }
}

/// The place of one card.
#[must_use]
pub fn card_place() -> Node {
    place(CARD_WIDTH, CARD_HEIGHT)
}

/// The place of the head of a card.
#[must_use]
pub fn strip_place() -> Node {
    place(CARD_WIDTH, CARD_STRIP)
}

/// The place of a card shown at `scale` times its size.
#[must_use]
pub fn small_place(scale: f32) -> Node {
    place(CARD_WIDTH * scale, CARD_HEIGHT * scale)
}

/// The place of a glyph.
#[must_use]
pub fn glyph_place(side: f32) -> Node {
    place(side, side)
}

/// A place with no card in it: the outline of one.
#[must_use]
pub fn empty_place(theme: &Theme) -> impl Bundle {
    (
        Node {
            border: UiRect::all(Val::Px(STROKE_FRAME)),
            ..card_place()
        },
        BackgroundColor(theme.color(ColorToken::Field)),
        ThemedBackground(ColorToken::Field),
        BorderColor::all(theme.color(ColorToken::Chrome4)),
        ThemedBorder::all(ColorToken::Chrome4),
    )
}

/// A lane both sides play to: a well, framed in gold while it is the one that decides.
#[must_use]
pub fn lane(theme: &Theme, deciding: bool) -> impl Bundle {
    let (face, edge, stroke) = if deciding {
        (ColorToken::PlateRaised, ColorToken::Gold, STROKE_FRAME)
    } else {
        (ColorToken::Field, ColorToken::Chrome4, STROKE_HAIR)
    };
    (
        Node {
            padding: UiRect::all(Val::Px(8.0)),
            border: UiRect::all(Val::Px(stroke)),
            ..filling(file(6.0))
        },
        BackgroundColor(theme.color(face)),
        ThemedBackground(face),
        BorderColor::all(theme.color(edge)),
        ThemedBorder::all(edge),
    )
}

/// The height of a [`gauge`].
const GAUGE: f32 = 14.0;

/// How far something gets toward a mark at the right edge, as a bar printed on a sheet, inked `share`
/// percent of the way. Past the mark it is full.
#[must_use]
pub fn gauge(theme: &Theme, share: u8) -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(GAUGE),
            border: UiRect::all(Val::Px(STROKE_FRAME)),
            flex_shrink: 0.0,
            ..Node::default()
        },
        BorderColor::all(theme.color(ColorToken::Print)),
        ThemedBorder::all(ColorToken::Print),
        children![(
            Node {
                width: Val::Percent(f32::from(share.min(100))),
                height: Val::Percent(100.0),
                ..Node::default()
            },
            BackgroundColor(theme.color(ColorToken::PrintRed)),
            ThemedBackground(ColorToken::PrintRed),
        )],
    )
}

/// A rubber stamp's box, for a word that settles something.
#[must_use]
pub fn stamp_box() -> Node {
    Node {
        padding: UiRect::axes(Val::Px(22.0), Val::Px(4.0)),
        border: UiRect::all(Val::Px(5.0)),
        margin: UiRect::left(Val::Px(16.0)),
        flex_shrink: 0.0,
        max_width: Val::Percent(40.0),
        ..Node::default()
    }
}
