//! What the cards are printed on and with: their bodies, their backs and the glyphs, embedded in the binary.
//!
//! The sheets are drawn at twice the size a card is shown at. `design/bevy-assets/cards` holds the scripts
//! that make them and the record of what they are made from.

use std::path::{Path, PathBuf};

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::asset::{AssetServer, Handle};
use bevy::image::{Image, ImageLoaderSettings, ImageSampler};
use bevy::math::{Rect, Vec2};
use bevy::prelude::{App, Component, DetectChanges, ImageNode, Query, Ref, Res, Resource, Without};
use bevy::sprite::{BorderRect, SliceScaleMode, TextureSlicer};
use bevy::ui::widget::NodeImageMode;
use bevy::ui::{UiRect, Val, VisualBox};

use super::{ColorToken, Theme};

/// Where the sheets live in the embedded asset tree.
const EMBEDDED_DIR: &str = "babylon_interface/cards";

macro_rules! sheet {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/cards/",
                $name
            )) as &[u8],
        )
    };
}

const EMBEDDED_SHEETS: [(&str, &[u8]); 16] = [
    sheet!("handbill.png"),
    sheet!("form.png"),
    sheet!("ticket.png"),
    sheet!("clipping.png"),
    sheet!("bill.png"),
    sheet!("index.png"),
    sheet!("pamphlet.png"),
    sheet!("back-ours.png"),
    sheet!("back-state.png"),
    sheet!("glyphs.png"),
    sheet!("table.png"),
    sheet!("plate.png"),
    sheet!("head.png"),
    sheet!("head-lit.png"),
    sheet!("teeth.png"),
    sheet!("disc.png"),
];

/// What a card is made of. The material, its outline and its printed rules say the family before a word of it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardStock {
    /// A torn handbill with a black poster head.
    Handbill,
    /// A clipped and punched case form.
    Form,
    /// A notched ticket with a double border.
    Ticket,
    /// A cutting from a newspaper.
    Clipping,
    /// A swallow-tailed bill on bond paper.
    Bill,
    /// A ruled and tabbed index card, wider than it is high.
    Index,
    /// A stapled booklet with a red spine, wider than it is high.
    Pamphlet,
}

/// Which back a card turned face down shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardBack {
    /// Red, with the organized at its centre.
    Red,
    /// Steel blue, with an eye.
    Steel,
}

impl CardStock {
    /// Every stock, in the order of its declaration.
    pub const ALL: [Self; 7] = [
        Self::Handbill,
        Self::Form,
        Self::Ticket,
        Self::Clipping,
        Self::Bill,
        Self::Index,
        Self::Pamphlet,
    ];

    const fn file(self) -> &'static str {
        match self {
            Self::Handbill => "handbill.png",
            Self::Form => "form.png",
            Self::Ticket => "ticket.png",
            Self::Clipping => "clipping.png",
            Self::Bill => "bill.png",
            Self::Index => "index.png",
            Self::Pamphlet => "pamphlet.png",
        }
    }
}

/// One block-cut glyph of the atlas, named for what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "each glyph is named for what it shows")]
pub enum Glyph {
    Barricade,
    Speech,
    Eye,
    People,
    Factory,
    Megaphone,
    Hourglass,
    Tin,
    Bowl,
    Crate,
    Lens,
    Flag,
    BrokenGear,
    TurnBack,
    Book,
    BallotBox,
    Door,
    Scroll,
    Microphone,
    CaseFile,
    Pause,
    Resume,
    Escort,
    Coin,
    Clock,
    House,
    Newspaper,
    Cell,
    Shield,
    Lock,
}

/// The atlas is six glyphs wide, each a square of this many pixels.
const GLYPH_COLUMNS: u8 = 6;
const GLYPH_SIDE: f32 = 96.0;

impl Glyph {
    /// Every glyph, in the order it stands in the atlas.
    pub const ALL: [Self; 30] = [
        Self::Barricade,
        Self::Speech,
        Self::Eye,
        Self::People,
        Self::Factory,
        Self::Megaphone,
        Self::Hourglass,
        Self::Tin,
        Self::Bowl,
        Self::Crate,
        Self::Lens,
        Self::Flag,
        Self::BrokenGear,
        Self::TurnBack,
        Self::Book,
        Self::BallotBox,
        Self::Door,
        Self::Scroll,
        Self::Microphone,
        Self::CaseFile,
        Self::Pause,
        Self::Resume,
        Self::Escort,
        Self::Coin,
        Self::Clock,
        Self::House,
        Self::Newspaper,
        Self::Cell,
        Self::Shield,
        Self::Lock,
    ];

    /// Where the glyph stands in the atlas, in pixels.
    #[must_use]
    pub fn rect(self) -> Rect {
        let at = self as u8;
        let corner = Vec2::new(
            f32::from(at % GLYPH_COLUMNS) * GLYPH_SIDE,
            f32::from(at / GLYPH_COLUMNS) * GLYPH_SIDE,
        );
        Rect::from_corners(corner, corner + Vec2::splat(GLYPH_SIDE))
    }
}

/// The size of a tooth in its sheet.
const TOOTH: Vec2 = Vec2::new(96.0, 168.0);

/// How a tooth of the head of the empire is printed, in the order its sheet holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToothPrint {
    /// Red, with an engraver's lines.
    Hatched,
    /// Bone.
    Bone,
    /// Gold.
    Gold,
}

/// The handles of the sheets.
#[derive(Clone, Debug, Default, Resource)]
pub struct CardPrints {
    stocks: [Handle<Image>; 7],
    red: Handle<Image>,
    steel: Handle<Image>,
    glyphs: Handle<Image>,
    table: Handle<Image>,
    plate: Handle<Image>,
    head: Handle<Image>,
    firelight: Handle<Image>,
    teeth: Handle<Image>,
    disc: Handle<Image>,
}

impl CardPrints {
    /// The body of a card of `stock`.
    #[must_use]
    pub fn stock(&self, stock: CardStock) -> ImageNode {
        ImageNode::new(self.stocks[stock as usize].clone())
    }

    /// The back of a card.
    #[must_use]
    pub fn back(&self, back: CardBack) -> ImageNode {
        ImageNode::new(match back {
            CardBack::Red => self.red.clone(),
            CardBack::Steel => self.steel.clone(),
        })
    }

    /// The table everything lies on: dark boards under one lamp, gone into the dark at the edges.
    #[must_use]
    pub const fn table(&self) -> &Handle<Image> {
        &self.table
    }

    /// The sheet of an anatomy plate: aged paper with a printed frame.
    #[must_use]
    pub const fn plate(&self) -> &Handle<Image> {
        &self.plate
    }

    /// The engraved head of the empire, white until it is given a colour: it has sockets and a mouth, and no figure.
    #[must_use]
    pub fn head(&self) -> ImageNode {
        ImageNode::new(self.head.clone())
    }

    /// The lines of the head that the fire in its great eye lights, white until they are given a colour.
    #[must_use]
    pub fn firelight(&self) -> ImageNode {
        ImageNode::new(self.firelight.clone())
    }

    /// A round spot, white until it is given a colour. The small eyes of the head are laid out of them.
    #[must_use]
    pub fn disc(&self) -> ImageNode {
        ImageNode::new(self.disc.clone())
    }

    /// A tooth of the head, which points down.
    #[must_use]
    pub fn tooth(&self, print: ToothPrint) -> ImageNode {
        let corner = Vec2::new(f32::from(print as u8) * TOOTH.x, 0.0);
        let mut node = ImageNode::new(self.teeth.clone());
        node.rect = Some(Rect::from_corners(corner, corner + TOOTH));
        node
    }

    /// A glyph, white until it is given a colour.
    #[must_use]
    pub fn glyph(&self, glyph: Glyph) -> ImageNode {
        let mut node = ImageNode::new(self.glyphs.clone());
        node.rect = Some(glyph.rect());
        node
    }
}

impl CardStock {
    /// The room a panel printed on this stock keeps clear of the printing at its edges.
    #[must_use]
    pub const fn panel_margins(self) -> UiRect {
        let (left, right, top, bottom) = match self {
            Self::Ticket => (26.0, 26.0, 20.0, 20.0),
            Self::Handbill => (24.0, 24.0, 44.0, 24.0),
            Self::Bill => (26.0, 26.0, 46.0, 34.0),
            Self::Clipping => (34.0, 34.0, 42.0, 28.0),
            Self::Index => (24.0, 24.0, 38.0, 16.0),
            Self::Form => (32.0, 32.0, 42.0, 24.0),
            // The spine takes the left side.
            Self::Pamphlet => (32.0, 16.0, 7.0, 13.0),
        };
        UiRect {
            left: Val::Px(left),
            right: Val::Px(right),
            top: Val::Px(top),
            bottom: Val::Px(bottom),
        }
    }
}

/// A panel printed on a card's stock and stretched to its node: its corners and its border keep their size.
/// A system paints it from the sheets, so it can be spawned where no resource is at hand.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(ImageNode)]
pub struct PrintedStock {
    /// The stock.
    pub stock: CardStock,
    /// Whether the sheet is lit, or lies in the shade of what is chosen.
    pub light: SheetLight,
}

/// How a sheet lies among others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetLight {
    /// In the lamplight.
    #[default]
    Lit,
    /// Beside it.
    Shaded,
}

/// A glyph in an ink of the theme, painted as [`PrintedStock`] is.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(ImageNode)]
pub struct PrintedGlyph {
    /// The glyph.
    pub glyph: Glyph,
    /// Its ink.
    pub ink: ColorToken,
}

/// The pixels of a sheet that hold its corner and the printing at its head, and the size they are
/// shown at.
const STOCK_CORNER: f32 = 80.0;
const STOCK_CORNER_SCALE: f32 = 0.5;

/// Paints the stocks and the glyphs that are new or changed, and every glyph when the theme changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn print_sheets(
    prints: Res<CardPrints>,
    theme: Res<Theme>,
    mut stocks: Query<(Ref<PrintedStock>, &mut ImageNode), Without<PrintedGlyph>>,
    mut glyphs: Query<(Ref<PrintedGlyph>, &mut ImageNode)>,
) {
    for (printed, mut node) in &mut stocks {
        if !(printed.is_changed() || prints.is_changed()) {
            continue;
        }
        let mut next = prints.stock(printed.stock);
        next.image_mode = NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(STOCK_CORNER),
            center_scale_mode: SliceScaleMode::Stretch,
            sides_scale_mode: SliceScaleMode::Stretch,
            max_corner_scale: STOCK_CORNER_SCALE,
        });
        next.visual_box = VisualBox::BorderBox;
        if printed.light == SheetLight::Shaded {
            next.color = theme.color(ColorToken::Chrome1);
        }
        *node = next;
    }
    for (printed, mut node) in &mut glyphs {
        if printed.is_changed() || prints.is_changed() || theme.is_changed() {
            let mut next = prints.glyph(printed.glyph);
            next.color = theme.color(printed.ink);
            *node = next;
        }
    }
}

/// Embeds the sheets and inserts [`CardPrints`]. Requires the asset plugin, as the faces do.
pub(super) fn install_embedded(app: &mut App) {
    let registry = app.world().resource::<EmbeddedAssetRegistry>();
    for (name, bytes) in EMBEDDED_SHEETS {
        registry.insert_asset(
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/cards"
            ))
            .join(name),
            &Path::new(EMBEDDED_DIR).join(name),
            bytes,
        );
    }
    let server = app.world().resource::<AssetServer>();
    let load = |name: &str| {
        server
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| {
                settings.sampler = ImageSampler::linear();
            })
            .load(format!("embedded://{EMBEDDED_DIR}/{name}"))
    };
    let prints = CardPrints {
        stocks: CardStock::ALL.map(|stock| load(stock.file())),
        red: load("back-ours.png"),
        steel: load("back-state.png"),
        glyphs: load("glyphs.png"),
        table: load("table.png"),
        plate: load("plate.png"),
        head: load("head.png"),
        firelight: load("head-lit.png"),
        teeth: load("teeth.png"),
        disc: load("disc.png"),
    };
    app.insert_resource(prints);
}

#[cfg(test)]
mod tests {
    use super::{CardStock, Glyph, EMBEDDED_SHEETS};

    #[test]
    fn every_glyph_stands_at_its_own_place_in_the_atlas() {
        for (at, glyph) in Glyph::ALL.into_iter().enumerate() {
            assert_eq!(glyph as usize, at);
            let rect = glyph.rect();
            assert!(rect.max.x <= 576.0 && rect.max.y <= 480.0, "{glyph:?}");
        }
    }

    #[test]
    fn every_stock_has_a_sheet_of_its_own() {
        for (at, stock) in CardStock::ALL.into_iter().enumerate() {
            assert_eq!(stock as usize, at);
            assert_eq!(
                EMBEDDED_SHEETS
                    .iter()
                    .filter(|(name, _)| *name == stock.file())
                    .count(),
                1
            );
        }
    }
}
