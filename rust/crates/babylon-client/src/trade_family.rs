//! The families of trades: a color says which sort of work it is, and the trade's own name says which trade.
//!
//! A screen can't show nineteen colors that anybody tells apart, so every screen draws a trade in the color of its
//! family and writes the trade's name beside it. A new trade joins a family and brings no color.

use babylon_kernel::economic_identity::EconomicFunction;
use bevy::prelude::Color;

use crate::observer_theme as theme;

/// A sort of work that several trades share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TradeFamily {
    /// What's dug, smelted or burned.
    Materials,
    /// What's made or built.
    Factories,
    /// What's grown, caught and made to eat.
    Food,
    /// What's carried, sold, served or run for a business.
    Services,
    /// What people do for people's health, schooling and common life.
    Care,
}

impl TradeFamily {
    /// Every family, in the order a list shows them.
    pub const ALL: [Self; 5] = [
        Self::Materials,
        Self::Factories,
        Self::Food,
        Self::Services,
        Self::Care,
    ];

    /// The family of `trade`.
    #[must_use]
    pub const fn of(trade: EconomicFunction) -> Self {
        match trade {
            EconomicFunction::Extraction
            | EconomicFunction::IronOre
            | EconomicFunction::Steel
            | EconomicFunction::Copper
            | EconomicFunction::Lithium
            | EconomicFunction::Cobalt
            | EconomicFunction::EnergyUtilities => Self::Materials,
            EconomicFunction::Manufacturing
            | EconomicFunction::CapitalGoods
            | EconomicFunction::Chips
            | EconomicFunction::Cars
            | EconomicFunction::ConsumerGoods
            | EconomicFunction::ConstructionHousing => Self::Factories,
            EconomicFunction::Food => Self::Food,
            EconomicFunction::DistributionTransport
            | EconomicFunction::BusinessServices
            | EconomicFunction::LeisureHospitality => Self::Services,
            EconomicFunction::HouseholdServices | EconomicFunction::PublicProvisioning => {
                Self::Care
            }
        }
    }

    /// The family of the trade that `key` names in the game's records. `None` where it names no trade.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        EconomicFunction::from_source_key(key).map(Self::of)
    }

    /// The family's name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Materials => "Materials and power",
            Self::Factories => "Factories and building",
            Self::Food => "Food",
            Self::Services => "Shops and services",
            Self::Care => "Care and public",
        }
    }

    /// The family's color. The trade's name always stands beside it.
    #[must_use]
    pub const fn color(self) -> Color {
        match self {
            Self::Materials => theme::TRADE_MATERIALS,
            Self::Factories => theme::TRADE_FACTORIES,
            Self::Food => theme::TRADE_FOOD,
            Self::Services => theme::TRADE_SERVICES,
            Self::Care => theme::TRADE_CARE,
        }
    }
}

#[cfg(test)]
mod tests {
    use babylon_kernel::economic_identity::TradeSet;
    use bevy::color::Luminance;
    use bevy::prelude::ColorToPacked;

    use super::*;

    #[test]
    fn every_trade_of_the_game_has_a_family_and_every_family_has_a_trade() {
        let mut met: Vec<_> = TradeSet::Twelve
            .functions()
            .iter()
            .map(|trade| TradeFamily::of_key(trade.source_key()).expect("a trade"))
            .collect();
        met.sort();
        met.dedup();
        assert_eq!(met, TradeFamily::ALL);
        assert_eq!(TradeFamily::of_key("household"), None);
    }

    #[test]
    fn a_familys_color_is_its_own_and_reads_on_a_plate() {
        let plate = theme::PANEL.luminance();
        for (index, family) in TradeFamily::ALL.into_iter().enumerate() {
            let color = family.color();
            assert!(
                (color.luminance() + 0.05) / (plate + 0.05) >= 4.5,
                "{family:?}"
            );
            for other in &TradeFamily::ALL[..index] {
                assert_ne!(
                    other.color().to_srgba().to_u8_array(),
                    color.to_srgba().to_u8_array()
                );
            }
        }
    }
}
