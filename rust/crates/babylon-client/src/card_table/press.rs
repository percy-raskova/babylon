//! What the table prints with: the theme's type and inks, the kit's stocks, and the pictures.

use std::path::Path;

use babylon_card_table::{CardId, Cost};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::key::key;
use babylon_interface::kit::{CardFaceSpec, KeyKind, Press};
use babylon_interface::theme::{
    text, CardPrints, CardStock, ColorToken, InterfaceFonts, PrintedStock, SheetLight, Theme,
    TypeStyle,
};
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::{FontSize, LineHeight};
use bevy::ui::FocusPolicy;
use bevy::ui_widgets::Activate;

use super::play::Ask;
use super::words;

/// The ground and the ink of each side's count over a group: yours, the order's, the fascists'.
pub(super) const SIDES: [(ColorToken, ColorToken); 3] = [
    (ColorToken::PrintRed, ColorToken::Paper),
    (ColorToken::Gold, ColorToken::OnGold),
    (ColorToken::Print, ColorToken::Paper),
];
/// One picture on the sheet, in pixels.
const PRINT: Vec2 = Vec2::new(264.0, 180.0);

const PRINTS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/cards/table-prints.png"
));

/// The pictures of the cards and the situations, on one sheet.
#[derive(Default, Resource)]
pub(super) struct TablePrints(Handle<Image>);

pub(super) fn load_prints(app: &mut App) {
    let registry = app.world().get_resource::<EmbeddedAssetRegistry>();
    if let Some(registry) = registry {
        let name = Path::new("cards/table-prints.png");
        registry.insert_asset(name.to_path_buf(), name, PRINTS);
        let prints = app
            .world()
            .resource::<AssetServer>()
            .load("embedded://cards/table-prints.png");
        app.insert_resource(TablePrints(prints));
    } else {
        app.init_resource::<TablePrints>();
    }
}

/// What the table is printed with.
#[derive(SystemParam)]
pub(super) struct Printer<'w> {
    pub(super) theme: Res<'w, Theme>,
    pub(super) fonts: Res<'w, InterfaceFonts>,
    pub(super) prints: Res<'w, CardPrints>,
    pictures: Res<'w, TablePrints>,
}

impl Printer<'_> {
    pub(super) fn press(&self) -> Press<'_> {
        Press {
            theme: &self.theme,
            fonts: &self.fonts,
            prints: &self.prints,
        }
    }

    pub(super) fn picture(&self, name: &str) -> ImageNode {
        let (column, row) = words::print_at(name);
        let corner = Vec2::new(f32::from(column), f32::from(row)) * PRINT;
        let mut image = ImageNode::new(self.pictures.0.clone());
        image.rect = Some(Rect::from_corners(corner, corner + PRINT));
        image
    }

    pub(super) fn face(&self, card: CardId, cost: Cost) -> CardFaceSpec {
        CardFaceSpec {
            stock: words::stock(card.act()),
            name: card.name().to_owned(),
            picture: Some(self.picture(words::card_print(card))),
            suit: Some((words::glyph(card.act()), card.act().name().to_owned())),
            strength: Some((words::weight(cost), words::price(cost))),
            small_print: words::short(card).to_owned(),
        }
    }

    pub(super) fn line(
        &self,
        on: &mut ChildSpawnerCommands,
        style: TypeStyle,
        ink: ColorToken,
        words: &str,
    ) {
        on.spawn((
            text::text(&self.theme, &self.fonts, style, ink, words),
            Pickable::IGNORE,
            FocusPolicy::Pass,
        ));
    }

    /// One letter as a sign, in the face of the body: the poster face has no Greek.
    pub(super) fn sign(
        &self,
        on: &mut ChildSpawnerCommands,
        size: f32,
        ink: ColorToken,
        sign: &str,
    ) {
        let mut letter = on.spawn((
            text::text(&self.theme, &self.fonts, TypeStyle::BodyStrong, ink, sign),
            Pickable::IGNORE,
            FocusPolicy::Pass,
        ));
        letter
            .entry::<TextFont>()
            .and_modify(move |mut font| font.font_size = FontSize::Px(size));
        letter.insert(LineHeight::RelativeToFont(0.86));
    }

    /// A key that asks one thing of the table, at the foot of `on`.
    pub(super) fn ask(
        &self,
        commands: &mut Commands,
        on: Entity,
        kind: KeyKind,
        label: &str,
        ask: Ask,
    ) {
        let pressed = key(commands, &self.theme, &self.fonts, kind, label);
        commands.entity(pressed).insert(ChildOf(on)).observe(
            move |_: On<Activate>, mut asks: MessageWriter<Ask>| {
                asks.write(ask);
            },
        );
    }
}

/// A count of cards as a length. No hand comes near the bound.
pub(super) fn small(count: usize) -> f32 {
    f32::from(u8::try_from(count).unwrap_or(u8::MAX))
}

/// The margins of a panel's sheet: the stock's own, drawn in.
fn near(margins: UiRect) -> UiRect {
    let drawn_in = |margin: Val, share: f32| match margin {
        Val::Px(margin) => px(margin * share),
        other => other,
    };
    UiRect {
        left: drawn_in(margins.left, 0.72),
        right: drawn_in(margins.right, 0.72),
        top: drawn_in(margins.top, 0.85),
        bottom: drawn_in(margins.bottom, 0.7),
    }
}

/// A sheet of `stock` to print on, in `on`.
pub(super) fn sheet(
    on: &mut ChildSpawnerCommands,
    stock: CardStock,
    gap: f32,
    print: impl FnOnce(&mut ChildSpawnerCommands),
) {
    // A panel's sheet is narrow, so its words come nearer to the printing than a page's do.
    let mut node = lay_out::printed(lay_out::file(gap), stock);
    node.padding = near(node.padding);
    on.spawn((
        node,
        PrintedStock {
            stock,
            light: SheetLight::Lit,
        },
    ))
    .with_children(print);
}
