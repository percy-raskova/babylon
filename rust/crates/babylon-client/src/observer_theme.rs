//! Deliberate surface, selection, and relationship colors for the observer.
use bevy::prelude::Color;

pub const INK: Color = Color::srgb_u8(17, 21, 27);
pub const PANEL: Color = Color::srgb_u8(32, 41, 50);
pub const PAPER: Color = Color::srgb_u8(241, 234, 217);
pub const YELLOW: Color = Color::srgb_u8(216, 189, 99);
pub const RED: Color = Color::srgb_u8(241, 91, 76);
pub const GRAY: Color = Color::srgb_u8(186, 194, 200);
pub const BLUE: Color = Color::srgb_u8(84, 188, 212);
/// Geographic surface only: this color encodes no economic measurement.
pub const LAND: Color = Color::srgb_u8(56, 66, 74);
/// Outgoing supply, paired with a directional arrow and an explicit label.
pub const COPPER: Color = Color::srgb_u8(234, 161, 108);
/// Household time and invitations, always paired with a text label.
pub const VIOLET: Color = Color::srgb_u8(191, 159, 247);
/// Confirmation and organizer hours, always paired with a text label.
pub const GREEN: Color = Color::srgb_u8(132, 216, 158);
/// Designed geographic blue, sage, ochre and mauve: neighbors differ, no measurement is encoded.
pub const COUNTY_FILLS: [Color; 4] = [
    Color::srgb_u8(76, 111, 137),
    Color::srgb_u8(112, 135, 107),
    Color::srgb_u8(168, 137, 82),
    Color::srgb_u8(145, 108, 137),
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
/// Outline of the county the organizer works in.
pub const COUNTY_FOCUS_OUTLINE: Color = Color::srgb_u8(239, 191, 91);
/// Shade laid over the interface behind a guided step.
pub const SHADE: Color = Color::srgba(0.0, 0.0, 0.0, 0.30);
/// The six classes of the class hypergraph, each always paired with its name in a label.
/// The hue names the class and encodes no measurement. No class takes a hue near the gold
/// of the owners: the labour aristocracy is rose, not ochre.
pub const CLASS_PROLETARIAT: Color = Color::srgb_u8(226, 74, 61);
pub const CLASS_LABOUR_ARISTOCRACY: Color = Color::srgb_u8(222, 112, 170);
pub const CLASS_LABOUR_RESERVE: Color = Color::srgb_u8(104, 152, 196);
pub const CLASS_LUMPEN: Color = Color::srgb_u8(158, 124, 208);
pub const CLASS_OWNERSHIP: Color = Color::srgb_u8(86, 190, 160);
pub const CLASS_PUBLIC_REVENUE: Color = Color::srgb_u8(196, 204, 212);
/// The owners of the class hypergraph: the gold of a claim on a company.
pub const CLASS_OWNER: Color = YELLOW;
/// The workforce groups of the class hypergraph: a neutral mid-tone, which keeps its edge
/// inside a translucent class hull where paper white washes out.
pub const CLASS_WORKFORCE_GROUP: Color = Color::srgb_u8(150, 144, 130);
/// The flows of the class hypergraph, one colour for each medium they carry (ledger,
/// 2026-12-17: "hours, money and commodities as distinct flows"). Hours are arterial: the
/// living labour the picture is made of. Money is the gold of the owners. Commodities are
/// electric cyan, apart from every class.
pub const FLOW_HOURS: Color = Color::srgb_u8(214, 20, 60);
pub const FLOW_MONEY: Color = CLASS_OWNER;
pub const FLOW_COMMODITIES: Color = Color::srgb_u8(60, 220, 240);
