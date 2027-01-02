//! The client's named colours. The surfaces, inks and accents are the interface theme's own tokens
//! (`babylon_interface::theme`, from `tokens.json`), so a hand-built screen and a kit screen draw
//! from one palette. Only the colours that name something on the map or in the class hypergraph are
//! authored here.
use babylon_interface::theme::{ColorToken, ThemeId};
use bevy::prelude::Color;

/// The colour of `token` in the player's theme, as a constant.
#[must_use]
pub const fn play(token: ColorToken) -> Color {
    let [red, green, blue, alpha] = token.rgba(ThemeId::Play);
    Color::srgba_u8(red, green, blue, alpha)
}

pub const INK: Color = play(ColorToken::Field);
pub const PANEL: Color = play(ColorToken::Plate);
pub const RAISED: Color = play(ColorToken::PlateRaised);
pub const PAPER: Color = play(ColorToken::Ink);
pub const YELLOW: Color = play(ColorToken::Gold);
pub const RED: Color = play(ColorToken::CrimsonInk);
pub const GRAY: Color = play(ColorToken::InkMuted);
pub const FAINT: Color = play(ColorToken::InkFaint);
pub const BLUE: Color = play(ColorToken::EvDerived);
/// The printed sheets on the table, and what is printed on them.
pub const SHEET: Color = play(ColorToken::Paper);
pub const SHEET_SHADE: Color = play(ColorToken::PaperShade);
pub const PRINT: Color = play(ColorToken::Print);
pub const PRINT_RED: Color = play(ColorToken::PrintRed);
pub const PRINT_MUTED: Color = play(ColorToken::PrintMuted);
/// Geographic surface only: this color encodes no economic measurement.
pub const LAND: Color = Color::srgb_u8(58, 50, 43);
/// Outgoing supply, paired with a directional arrow and an explicit label.
pub const COPPER: Color = play(ColorToken::EvCalibrated);
/// Household time and invitations, always paired with a text label.
pub const VIOLET: Color = play(ColorToken::Violet);
/// Confirmation and organizer hours, always paired with a text label.
pub const GREEN: Color = play(ColorToken::EvObserved);
/// Designed: bone, slate, umber and ash, the cut tiles of the map on the table. Neighbors differ, no
/// measurement is encoded, and no fill is red or gold, which mean something.
pub const COUNTY_FILLS: [Color; 4] = [
    Color::srgb_u8(171, 157, 131),
    Color::srgb_u8(86, 98, 104),
    Color::srgb_u8(122, 92, 68),
    Color::srgb_u8(134, 126, 112),
];
/// Designed: the five hard bands of agitation readiness, from the least to the most, each
/// always paired with its range in the legend.
pub const READINESS_BANDS: [Color; 5] = [
    Color::srgb_u8(139, 10, 26),
    Color::srgb_u8(220, 20, 60),
    Color::srgb_u8(232, 84, 30),
    Color::srgb_u8(243, 154, 16),
    Color::srgb_u8(255, 215, 0),
];
/// Designed: the five families of trades, each always paired with the trade's name. They were picked together: any
/// two stay apart for people who see no red or no green, and each reads as text on a plate.
pub const TRADE_MATERIALS: Color = Color::srgb_u8(219, 173, 118);
pub const TRADE_FACTORIES: Color = Color::srgb_u8(90, 153, 211);
pub const TRADE_FOOD: Color = Color::srgb_u8(114, 143, 70);
pub const TRADE_SERVICES: Color = Color::srgb_u8(110, 215, 225);
pub const TRADE_CARE: Color = Color::srgb_u8(191, 115, 154);
/// Outline of the county the organizer works in.
pub const COUNTY_FOCUS_OUTLINE: Color = YELLOW;
/// Shade laid over the interface behind a guided step.
pub const SHADE: Color = Color::srgba(0.0, 0.0, 0.0, 0.30);
/// The six classes of the class hypergraph, each always paired with its name in a label. They are
/// printing inks: the hypergraph is an anatomy plate on aged paper, so each is deep enough to read there.
/// The hue names the class and encodes no measurement. No class takes a hue near the gold
/// of the owners: the labour aristocracy is rose, not ochre.
pub const CLASS_PROLETARIAT: Color = Color::srgb_u8(200, 54, 40);
pub const CLASS_LABOUR_ARISTOCRACY: Color = Color::srgb_u8(198, 82, 142);
pub const CLASS_LABOUR_RESERVE: Color = Color::srgb_u8(50, 98, 152);
pub const CLASS_LUMPEN: Color = Color::srgb_u8(112, 78, 168);
pub const CLASS_OWNERSHIP: Color = Color::srgb_u8(28, 128, 104);
pub const CLASS_PUBLIC_REVENUE: Color = Color::srgb_u8(92, 108, 124);
/// The owners of the class hypergraph: the gold of a claim on a company.
pub const CLASS_OWNER: Color = Color::srgb_u8(206, 150, 16);
/// The workforce groups of the class hypergraph: a neutral umber, apart from every class.
pub const CLASS_WORKFORCE_GROUP: Color = Color::srgb_u8(146, 120, 84);
/// The flows of the class hypergraph, one colour for each medium they carry (ledger,
/// 2026-12-17: "hours, money and commodities as distinct flows"). Hours are arterial: the
/// living labour the picture is made of. Money is the gold of the owners. Commodities are
/// deep cyan, apart from every class.
pub const FLOW_HOURS: Color = Color::srgb_u8(184, 14, 42);
pub const FLOW_MONEY: Color = CLASS_OWNER;
/// The hours that people give at work, and the unpaid ones at home. Those given to the organization or held back by a
/// strike are printed in red.
pub const HOURS_AT_WORK: Color = Color::srgb(0.30, 0.22, 0.15);
pub const HOURS_AT_HOME: Color = Color::srgb(0.80, 0.45, 0.42);
/// The hours that people keep for those they look after, the ones they have left, and the ones that nobody counts.
pub const HOURS_KEPT: Color = Color::srgb(0.55, 0.47, 0.60);
pub const HOURS_LEFT: Color = Color::srgb(0.32, 0.52, 0.45);
pub const HOURS_UNCOUNTED: Color = Color::srgba(0.20, 0.17, 0.12, 0.10);
pub const FLOW_COMMODITIES: Color = Color::srgb_u8(0, 138, 160);
