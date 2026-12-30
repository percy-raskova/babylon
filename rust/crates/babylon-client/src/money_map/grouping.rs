//! Labels come from the captured company and industry dimensions; counties use the atlas.
use super::rail;
use super::state::{Action, Measure, MoneyView, Scope};
use crate::atlas::CountyAtlas;
use crate::observer_theme as theme;
use crate::trade_family::TradeFamily;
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
    key.and_then(TradeFamily::of_key)
        .map_or(theme::GRAY, TradeFamily::color)
}

#[cfg(test)]
mod tests {
    use super::industry_color;
    use crate::observer_theme as theme;
    use crate::trade_family::TradeFamily;

    #[test]
    fn a_trade_is_drawn_in_its_familys_color_and_nothing_else_is() {
        assert_eq!(industry_color(Some("cars")), TradeFamily::Factories.color());
        assert_eq!(
            industry_color(Some("chips")),
            TradeFamily::Factories.color()
        );
        assert_eq!(
            industry_color(Some("copper")),
            TradeFamily::Materials.color()
        );
        for key in [None, Some("a company")] {
            assert_eq!(industry_color(key), theme::GRAY);
        }
    }
}
