//! What the home panel says of our part in the county's election, and where it goes from there (ADR364): the filing
//! that a declared campaign still needs, the count that it works toward, and the seat once we hold it.
//!
//! This module is pure: it reads the page it is given and no resource.
use super::campaign;
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use babylon_practice_contract::{OrganizerCampaign, OrganizerCandidacy, Road};

/// The page that a line leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Leads {
    /// Our campaign: file, and send people to the doors.
    Campaign,
    /// The county's government: move a bill, and read the books that a seat opens.
    Government,
}

/// The line for the period that opens after `page` closed, for the organization `ours`. None without a standing
/// campaign or a seat.
pub(super) fn of(page: &CountyGovernmentPage, ours: u64) -> Option<(String, Leads)> {
    let resolves = page.period.saturating_add(1);
    if let Some(words) = campaign::standing(page, resolves)
        .and_then(|campaign| campaigning(page, campaign, ours, resolves))
    {
        return Some((words, Leads::Campaign));
    }
    let seats = &page.campaign.as_ref()?.seats;
    let seat = seats_named(seats)?;
    Some((
        format!(
            "We hold {seat} on the county commission, and the county's books are open to us. A bill of ours has {} of the {} votes it needs.",
            seats.len(),
            page.votes_to_pass
        ),
        Leads::Government,
    ))
}

fn campaigning(
    page: &CountyGovernmentPage,
    campaign: &OrganizerCampaign,
    ours: u64,
    resolves: u64,
) -> Option<String> {
    let cycle = page
        .cycle
        .as_ref()
        .filter(|cycle| cycle.election_year == campaign.election_year)?;
    if campaign.candidacies.is_empty() {
        let parties = campaign::has_parties(page);
        let primary = parties && resolves <= cycle.filing_closes;
        let petition = resolves <= campaign::closes(cycle, Road::WithoutAffiliation, parties);
        let how = match (primary, petition) {
            (true, _) => format!(
                "File in a party's primary by period {}, or without a party by period {}.",
                cycle.filing_closes, cycle.qualifying_closes
            ),
            (false, true) => format!(
                "File by period {}.",
                campaign::closes(cycle, Road::WithoutAffiliation, parties)
            ),
            (false, false) => "Filing is closed for this election.".into(),
        };
        return Some(format!(
            "Our campaign for the county stands for no seat yet. {how}"
        ));
    }
    let on_the_ballot: Vec<u16> = campaign
        .candidacies
        .iter()
        .filter(|filed| !lost_its_primary(page, filed, ours))
        .map(|filed| filed.seat)
        .collect();
    let Some(seat) = seats_named(&on_the_ballot) else {
        return Some(format!(
            "We lost the primary, so our name isn't on the ballot of period {}.",
            cycle.count
        ));
    };
    let first = if resolves <= cycle.primary
        && campaign
            .candidacies
            .iter()
            .any(|filed| matches!(filed.road, Road::Primary(_)))
    {
        format!("the primary is counted in period {}, and ", cycle.primary)
    } else {
        String::new()
    };
    Some(format!(
        "We stand for {seat}: {first}the county votes in period {}. A household votes for us only if we reach it first, at its door or at work.",
        cycle.count
    ))
}

/// Whether the nominees are news and the line that `filed` stood on named another organization for its seat.
fn lost_its_primary(page: &CountyGovernmentPage, filed: &OrganizerCandidacy, ours: u64) -> bool {
    let Road::Primary(line) = filed.road else {
        return false;
    };
    page.nominees.iter().any(|nominee| {
        nominee.seat == filed.seat && nominee.line == line && nominee.organization != ours
    })
}

fn seats_named(seats: &[u16]) -> Option<String> {
    let names: Vec<String> = seats.iter().map(u16::to_string).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!("seat {one}")),
        [most @ .., last] => Some(format!("seats {} and {last}", most.join(", "))),
    }
}
