//! People without a home (ADR432): where they stay, how long they have waited, whom landlords refuse, and the control
//! that takes some of them in.
//!
//! The reading shows counts anyone could make: the shelters' nightly count, the people outside, the court's record of
//! removals. It is part of [`super::tenants`]' reading, because losing a home is what an eviction does.
use super::tenants;
use super::ui::{self, OrganizerAction};
use crate::human_numbers;
use crate::observer_theme as theme;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{OrganizerChoice, OrganizerWithoutHomes};
use bevy::prelude::*;
use std::fmt::Write as _;

fn count(households: u64) -> String {
    human_numbers::grouped(u128::from(households))
}

/// Where the county's households without a home stay, and how long they wait.
fn figures(row: &OrganizerWithoutHomes) -> String {
    let mut text = format!(
        "{} without a home of their own\nWith family or friends {} · in shelters {} · outside {}",
        tenants::households(row.all()),
        count(row.with_others),
        count(row.in_shelters),
        count(row.outside),
    );
    if row.with_members > 0 {
        let _ = write!(text, " · with our members {}", count(row.with_members));
    }
    let _ = write!(
        text,
        "\nThis period {} lost a home and {} found one",
        count(row.put_out),
        count(row.housed)
    );
    if row.refused > 0 {
        let _ = write!(
            text,
            "\nHad the money and found every empty home closed to them · {}",
            count(row.refused)
        );
    }
    let _ = write!(
        text,
        "\nA year or more without a home · {} · whose pay carries no rent asked · {}\nWith an eviction or foreclosure on record, housed or not · {}",
        count(row.a_year),
        count(row.priced_out),
        count(row.on_record)
    );
    text
}

/// The part of the reading about people without a home, where the campaign counts them.
pub(super) fn append_reading(text: &mut String, view: &OrganizerView) {
    if view.without_homes.is_none() {
        return;
    }
    text.push_str("\n\nPEOPLE WITHOUT A HOME");
    text.push_str("\nWhoever is put out finds money again, saves two periods' rent and then looks for a home. Until then each household loses hours it has for nothing else. Landlords read an eviction off the record for seven years, and many rent to nobody who has one.");
    text.push_str("\nThe count opens with everyone found without a home. Only evictions and foreclosures add to it here, so it falls at first.");
}

/// What an order to take people in comes to.
pub(super) fn terms(view: &OrganizerView) -> String {
    let (Some(terms), Some(row)) = (view.county_doors, view.without_homes) else {
        return "How many are without a home is not known yet".to_owned();
    };
    format!(
        "{} outside and {} in shelters; it takes {} hours to take one in\nOur organizer's {} hours are room for {}, and our members' hours come on top",
        tenants::households(row.outside),
        count(row.in_shelters),
        terms.host_hours,
        view.contact_hours,
        match terms.taken_in(view.contact_hours) {
            0 => "none".to_owned(),
            households => tenants::households(households),
        }
    )
}

/// The news of people our members took in, or none in a period where they took in nobody.
pub(super) fn news(view: &OrganizerView) -> Option<String> {
    let row = view.without_homes.filter(|row| row.with_members > 0)?;
    let ordered = view.receipts.iter().any(|receipt| {
        receipt.choice == OrganizerChoice::TakeIn && receipt.period + 1 == view.period
    });
    ordered.then(|| {
        format!(
            "TAKEN IN: {} without a home now live with our members.",
            tenants::households(row.with_members)
        )
    })
}

/// The county's households without a home, and under them the control that takes some in.
pub(super) fn spawn_row(panel: &mut ChildSpawnerCommands, row: &OrganizerWithoutHomes, hours: u64) {
    panel.spawn(ui::column()).with_children(|entry| {
        entry.spawn(ui::text(figures(row), 15.0, theme::PAPER));
        entry.spawn(ui::row()).with_children(|acts| {
            ui::button(
                acts,
                &format!("Take people in · {hours} hours"),
                OrganizerAction::Choose(OrganizerChoice::TakeIn),
            );
        });
    });
}

#[cfg(test)]
#[path = "without_homes_tests.rs"]
mod tests;
