//! How cards are laid out: ranks, files, and the places that wait for a card.

use bevy::prelude::{
    percent, px, AlignContent, AlignItems, AlignSelf, BackgroundColor, BorderColor, Bundle,
    FlexDirection, FlexWrap, JustifyContent, Node, PositionType, UiRect,
};
use bevy::ui::Overflow;

use super::card_face::{CARD_HEIGHT, CARD_STRIP, CARD_WIDTH};
use crate::theme::{ColorToken, Theme, ThemedBackground, ThemedBorder, STROKE_FRAME, STROKE_HAIR};

/// Things side by side, `gap` pixels apart. A negative gap lays each over the one before it.
#[must_use]
pub fn rank(gap: f32) -> Node {
    Node {
        column_gap: px(gap.max(0.0)),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        min_width: px(0),
        ..Node::default()
    }
}

/// Things under one another, `gap` pixels apart.
#[must_use]
pub fn file(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        min_width: px(0),
        min_height: px(0),
        ..Node::default()
    }
}

/// Cards laid out in as many ranks as they need. The spread scrolls when it runs out of table.
#[must_use]
pub fn spread(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexStart,
        column_gap: px(gap),
        row_gap: px(gap),
        min_height: px(0),
        ..Node::default()
    }
}

/// What lies under everything on a plate, `inset` pixels in from its edge.
#[must_use]
pub fn backdrop(inset: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(inset),
        right: px(inset),
        top: px(inset),
        bottom: px(inset),
        ..Node::default()
    }
}

/// `node`, taking the room its neighbours leave.
#[must_use]
pub fn filling(node: Node) -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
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

/// `node`, with its ranks at its foot.
#[must_use]
pub fn footed(node: Node) -> Node {
    Node {
        align_content: AlignContent::FlexEnd,
        ..node
    }
}

/// `node`, scrolling up and down, with room for a card to lift at its edges.
#[must_use]
pub fn scrolling(node: Node) -> Node {
    Node {
        overflow: Overflow::scroll_y(),
        padding: UiRect::axes(px(6), px(12)),
        ..node
    }
}

/// `node`, `height` pixels high.
#[must_use]
pub fn high(node: Node, height: f32) -> Node {
    Node {
        height: px(height),
        flex_shrink: 0.0,
        ..node
    }
}

/// `node`, `width` pixels wide.
#[must_use]
pub fn wide(node: Node, width: f32) -> Node {
    Node {
        width: px(width),
        flex_shrink: 0.0,
        ..node
    }
}

/// `node`, at least `height` pixels high, and never pressed lower than what it holds.
#[must_use]
pub fn upright(node: Node, height: f32) -> Node {
    Node {
        min_height: px(height),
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
        min_height: px(0),
        ..node
    }
}

fn place(width: f32, height: f32) -> Node {
    Node {
        width: px(width),
        height: px(height),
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
            border: UiRect::all(px(STROKE_FRAME)),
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
            padding: UiRect::all(px(8)),
            border: UiRect::all(px(stroke)),
            ..filling(file(6.0))
        },
        BackgroundColor(theme.color(face)),
        ThemedBackground(face),
        BorderColor::all(theme.color(edge)),
        ThemedBorder::all(edge),
    )
}

/// A rubber stamp's box, for a word that settles something.
#[must_use]
pub fn stamp_box() -> Node {
    Node {
        padding: UiRect::axes(px(22), px(4)),
        border: UiRect::all(px(5)),
        margin: UiRect::left(px(16)),
        flex_shrink: 0.0,
        max_width: percent(40),
        ..Node::default()
    }
}
