//! Owners and their lenders (ADR431): what a home costs, who is behind on a loan and who lost their home, and the
//! controls that meet the owners who may lose theirs and stand at the doors the court's officers come to.
//!
//! The reading shows what the public can see: the loans on the county's register of deeds, the notices of sale, the
//! court's docket and the owners' own count of their committee. It is part of [`super::tenants`]' reading, because
//! the same officers clear both.
use super::sheets::Sheet;
use super::tenants;
use super::ui::OrganizerAction;
use crate::human_numbers;
use babylon_interface::theme::{CardStock, Glyph};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    EventDecision, LenderPeriodBody, OrganizerChoice, OrganizerLender,
};
use std::fmt::Write as _;

/// The figures of the county's home loans.
fn append_lender(text: &mut String, label: &str, known: Option<&OrganizerLender>) {
    let _ = write!(text, "\n\n{label}");
    let Some(row) = known else {
        text.push_str("\nNothing is known of the loans before the first period closes.");
        return;
    };
    let count = |homes: u64| human_numbers::grouped(u128::from(homes));
    let _ = write!(
        text,
        "\nA home costs {} · {} with a loan, {} of them owing more than that\nBehind on the loan · {} · {} given notice of a sale, {} sold this period\nSold and still lived in · {} · put out {} this period\nThe owners' committee · {}",
        human_numbers::currency_to_dollar(row.price_micros),
        tenants::homes(row.loans),
        count(row.under_water),
        tenants::homes(row.behind),
        count(row.noticed),
        count(row.foreclosed),
        tenants::homes(row.leaving),
        count(row.put_out),
        tenants::homes(row.organized),
    );
    if row.unsold > 0 {
        let _ = write!(
            text,
            "\nEmpty and for sale · {}",
            tenants::homes(row.unsold)
        );
    }
    if row.stopped > 0 {
        let _ = write!(
            text,
            "\nPEOPLE AT THE DOORS · the officers left {} alone",
            tenants::homes(row.stopped)
        );
    }
}

/// The part of the reading about owners, where the campaign keeps the county's loans.
pub(super) fn append_reading(text: &mut String, view: &OrganizerView) {
    if view.county_lender.is_none() {
        return;
    }
    text.push_str("\n\nOWNERS AND THEIR LENDERS");
    if let Some(row) = &view.lender {
        let _ = write!(
            text,
            "\nAn owner with a loan has four or five periods after a missed payment, a notice, and then the sale. After it they have six months or a year to buy the home back before the officers come. {} owe {} in all.",
            tenants::homes(row.loans),
            human_numbers::currency_to_dollar(row.owed_micros)
        );
    }
}

/// What an order to stand at the doors comes to: whose they are, and how many the hours we know of hold.
pub(super) fn doors_terms(view: &OrganizerView, at: u64) -> String {
    let organized = match &view.lender {
        Some(row) if row.lender == at => row.organized,
        _ => view
            .landlords
            .iter()
            .find(|row| row.landlord == at)
            .map_or(0, |row| row.organized),
    };
    let place = doors_of(view, at);
    let Some(terms) = view.county_doors else {
        return place;
    };
    format!(
        "{place}\nOur organizer gives {} hours there and the committee {}; the officers have {} for a home, so that holds {}\nOur members' hours come on top",
        view.contact_hours,
        organized.saturating_mul(terms.neighbor_hours),
        terms.officer_hours,
        match terms.held(view.contact_hours, organized) {
            0 => "no door".to_owned(),
            1 => "1 door".to_owned(),
            doors => format!("{doors} doors"),
        }
    )
}

/// Whose doors an order names.
fn doors_of(view: &OrganizerView, at: u64) -> String {
    match &view.county_lender {
        Some(row) if row.lender == at => "At homes that were foreclosed on".to_owned(),
        _ => format!("At homes let by {}", tenants::landlord_name(view, at)),
    }
}

/// The doors people held as the period closed, a line for each place.
pub(super) fn doors_news(view: &OrganizerView) -> Vec<String> {
    let owners = view.lender.iter().map(|row| (row.lender, row.stopped));
    view.landlords
        .iter()
        .map(|row| (row.landlord, row.stopped))
        .chain(owners)
        .filter(|(_, stopped)| *stopped > 0)
        .map(|(at, stopped)| {
            format!(
                "PEOPLE AT THE DOORS: the court's officers came and left again. {}, {} kept their home.",
                doors_of(view, at),
                tenants::households(stopped)
            )
        })
        .collect()
}

/// The county's foreclosures as the period closed, or none in a period without any step of one.
pub(super) fn news(view: &OrganizerView) -> Option<String> {
    let row = view.lender.as_ref()?;
    (row.foreclosed > 0 || row.put_out > 0).then(|| {
        format!(
            "FORECLOSURES in the county: lenders sold {} over missed payments, and the court's officers put {} out.",
            tenants::homes(row.foreclosed),
            tenants::households(row.put_out)
        )
    })
}

/// The panel of the lenders' act: their figures as the period closed.
pub(super) fn lender_panel(decision: &EventDecision) -> Option<String> {
    let body: LenderPeriodBody = serde_json::from_slice(&decision.body_json).ok()?;
    let mut text = String::new();
    append_lender(&mut text, &body.label, Some(&body.lender));
    Some(tenants::indented(&text))
}

/// What is known of the loans, a line for each thing that bears on what we can do.
fn lines(row: &OrganizerLender) -> Vec<(Glyph, String)> {
    let count = |homes: u64| human_numbers::grouped(u128::from(homes));
    let mut lines = vec![
        (
            Glyph::Coin,
            format!(
                "{} have a loan, and {} of them owe more than the {} a home costs.",
                tenants::homes(row.loans),
                count(row.under_water),
                human_numbers::currency_to_dollar(row.price_micros)
            ),
        ),
        (
            Glyph::Hourglass,
            format!(
                "{} are behind on the loan. {} got notice of a sale this period, and {} were sold.",
                tenants::homes(row.behind),
                count(row.noticed),
                count(row.foreclosed)
            ),
        ),
        (
            Glyph::Door,
            format!(
                "{} are sold and still lived in. The court's officers put {} out this period.",
                tenants::homes(row.leaving),
                tenants::households(row.put_out)
            ),
        ),
        (
            Glyph::People,
            match row.organized {
                0 => "No home is in the owners' committee yet.".into(),
                1 => "1 home is in the owners' committee.".into(),
                many => format!("{} are in the owners' committee.", tenants::homes(many)),
            },
        ),
    ];
    if row.stopped > 0 {
        lines.push((
            Glyph::Barricade,
            format!(
                "People stood at the doors, and the officers left {} alone.",
                tenants::homes(row.stopped)
            ),
        ));
    }
    if row.unsold > 0 {
        lines.push((
            Glyph::House,
            format!("{} stand empty and for sale.", tenants::homes(row.unsold)),
        ));
    }
    lines
}

/// The county's lenders: the figures of their loans, and what we can do with their owners now. None where the campaign
/// keeps no loans.
pub(super) fn card(view: &OrganizerView) -> Option<Sheet> {
    let county = view.county_lender.as_ref()?;
    let mut card = Sheet::named(CardStock::Bill, &county.label);
    card.lines = view.lender.as_ref().map_or_else(
        || {
            vec![(
                Glyph::Hourglass,
                "Nothing is known of the loans before the first period closes.".into(),
            )]
        },
        lines,
    );
    let hours = view.contact_hours;
    for (label, choice) in [
        (
            format!("Meet owners who are behind · {hours} hours"),
            OrganizerChoice::MeetOwners {
                lender: county.lender,
            },
        ),
        (
            format!("Stand at the doors · {hours} hours"),
            OrganizerChoice::StandAtDoors { at: county.lender },
        ),
    ] {
        if tenants::refusal(view, choice).is_none() {
            card.acts.push((label, OrganizerAction::Choose(choice)));
        }
    }
    Some(card)
}

#[cfg(test)]
#[path = "owners_tests.rs"]
mod tests;
