//! Labels come from the captured company and industry dimensions; counties use the atlas.
use super::rail;
use super::state::{Action, Measure, MoneyView, Scope};
use crate::atlas::CountyAtlas;
use crate::observer_theme as theme;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_persistence::money_journal::FlowGroup;
use bevy::prelude::*;

pub(super) fn group_names(group: FlowGroup) -> (&'static str, &'static str) {
    match group {
        FlowGroup::Account => ("account", "accounts"),
        FlowGroup::Location => ("location", "locations"),
        FlowGroup::Catchment => ("catchment", "catchments"),
        FlowGroup::Industry => ("industry", "industries"),
        FlowGroup::Company => ("company", "companies"),
        FlowGroup::Counterparty => ("counterparty", "counterparties"),
    }
}

pub(super) fn peer_label(
    scope: &Scope,
    key: Option<&str>,
    label: Option<&str>,
    atlas: &CountyAtlas,
) -> String {
    let group = scope.group;
    if scope.measure == Measure::Labor && group == FlowGroup::Location && key.is_none() {
        return "Unlocated ledger endpoint".into();
    }
    if group == FlowGroup::Location || key.is_some_and(|k| k.starts_with("county:")) {
        return rail::location(key, atlas);
    }
    let Some(key) = key else {
        return match group {
            FlowGroup::Industry => "Industry unreported",
            FlowGroup::Company => "No represented company",
            _ => "Counterparty unreported",
        }
        .into();
    };
    let label = label.filter(|&name| name != key);
    if let Some((place, what)) = label.and_then(|words| words.split_once('|')) {
        return account_words(key, place, what, Some(atlas));
    }
    if let Some(name) = label {
        return name.into();
    }
    if group == FlowGroup::Industry {
        if let Some(function) = EconomicFunction::from_source_key(key) {
            return function.label().into();
        }
    }
    if key.contains(':') {
        return account_words(key, "", "", Some(atlas));
    }
    key.into()
}

/// What an account is: whose money it holds, and where. The journal tells an account's kind in its
/// key and gives its place and its trade or company, and no other name, so households of one
/// county read alike, as they are.
pub(crate) fn account_words(
    key: &str,
    place: &str,
    what: &str,
    atlas: Option<&CountyAtlas>,
) -> String {
    let holder = match key.split_once(':').map(|(kind, _)| kind) {
        Some("household_cash") => "Households".to_owned(),
        Some("site_cash" | "company_cash") if !what.is_empty() => what.to_owned(),
        Some("site_cash") => "A workplace".to_owned(),
        Some("public_cash") => "Public money".to_owned(),
        Some("organization_cash") => "An organization".to_owned(),
        Some("company" | "company_cash") => "A company".to_owned(),
        _ => "An account".to_owned(),
    };
    if place.is_empty() {
        holder
    } else {
        format!("{holder}, {}", rail::place_name(place, atlas))
    }
}

pub(super) fn controls(rail: &mut ChildSpawnerCommands, view: &MoneyView, scope: &Scope) {
    for pair in [
        [
            (FlowGroup::Location, "Location"),
            (FlowGroup::Industry, "Industry"),
        ],
        [
            (FlowGroup::Company, "Company"),
            (FlowGroup::Counterparty, "Counterparty"),
        ],
    ] {
        rail.spawn(Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            ..default()
        })
        .with_children(|row| {
            for (group, label) in pair {
                rail::control(
                    row,
                    view,
                    scope,
                    Action::Group(group),
                    format!("By {label}"),
                );
            }
        });
    }
    if scope.measure == Measure::Money {
        rail::control(
            rail,
            view,
            scope,
            Action::Group(FlowGroup::Account),
            "By Account".into(),
        );
    }
}

pub(super) fn industry_color(key: Option<&str>) -> Color {
    match key.and_then(EconomicFunction::from_source_key) {
        Some(EconomicFunction::BusinessServices) => Color::srgb_u8(193, 168, 226),
        Some(EconomicFunction::CapitalGoods) => theme::COPPER,
        Some(EconomicFunction::ConstructionHousing) => Color::srgb_u8(208, 145, 117),
        Some(EconomicFunction::ConsumerGoods) => Color::srgb_u8(214, 112, 92),
        Some(EconomicFunction::Chips) => Color::srgb_u8(180, 180, 226),
        Some(EconomicFunction::Cars) => Color::srgb_u8(196, 84, 110),
        Some(EconomicFunction::Lithium) => Color::srgb_u8(196, 178, 220),
        Some(EconomicFunction::Cobalt) => Color::srgb_u8(64, 96, 190),
        Some(EconomicFunction::IronOre) => Color::srgb_u8(142, 92, 76),
        Some(EconomicFunction::Steel) => Color::srgb_u8(120, 138, 156),
        Some(EconomicFunction::Copper) => Color::srgb_u8(166, 206, 206),
        Some(EconomicFunction::DistributionTransport) => theme::BLUE,
        Some(EconomicFunction::EnergyUtilities) => theme::YELLOW,
        Some(EconomicFunction::Extraction) => Color::srgb_u8(178, 160, 134),
        Some(EconomicFunction::Food) => Color::srgb_u8(132, 194, 130),
        Some(EconomicFunction::HouseholdServices) => Color::srgb_u8(225, 154, 189),
        Some(EconomicFunction::LeisureHospitality) => Color::srgb_u8(236, 192, 98),
        Some(EconomicFunction::Manufacturing) => Color::srgb_u8(132, 159, 225),
        Some(EconomicFunction::PublicProvisioning) => Color::srgb_u8(118, 191, 172),
        None => theme::GRAY,
    }
}

#[cfg(test)]
mod tests {
    use super::industry_color;
    use crate::observer_theme as theme;
    use babylon_kernel::economic_identity::TradeSet;

    #[test]
    fn industry_colors_are_distinct_for_twelve_trades() {
        let colors: Vec<_> = TradeSet::Twelve
            .functions()
            .iter()
            .map(|function| industry_color(Some(function.source_key())))
            .collect();
        assert_eq!(colors.len(), 19);
        for (index, color) in colors.iter().enumerate() {
            assert_ne!(*color, theme::GRAY);
            assert!(colors[..index].iter().all(|other| other != color));
        }
    }
}
