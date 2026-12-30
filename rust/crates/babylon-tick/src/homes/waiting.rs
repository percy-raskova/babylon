//! Households without a home, on the graph (ADR432): each household group's node holds how long they have waited, who
//! has saved for a home and where they stay, and the court's node holds the figures of a record and of the wait.

use super::step::{self, Result};
use babylon_bsl::structural_verbs::{PendingWrite, WriteTarget};
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_material_circuit::{HomesAfterTerms, HomesBook, HomesWaiting, SPREAD_AT, WAIT_STEPS};
use babylon_practice_contract::OrganizerWithoutHomes;
use std::array;

/// Households that will have a home once they have the money, by the periods they have been without one: the last
/// for a year and more.
pub const LOOKING: [&str; WAIT_STEPS] = [
    "household/looking-1",
    "household/looking-2",
    "household/looking-3",
    "household/looking-4",
    "household/looking-5",
    "household/looking-6",
    "household/looking-7",
    "household/looking-8",
    "household/looking-9",
    "household/looking-10",
    "household/looking-11",
    "household/looking-12",
    "household/looking-13",
];
/// Households whose pay carries no rent asked, by the same periods.
pub const PRICED_OUT: [&str; WAIT_STEPS] = [
    "household/priced-out-1",
    "household/priced-out-2",
    "household/priced-out-3",
    "household/priced-out-4",
    "household/priced-out-5",
    "household/priced-out-6",
    "household/priced-out-7",
    "household/priced-out-8",
    "household/priced-out-9",
    "household/priced-out-10",
    "household/priced-out-11",
    "household/priced-out-12",
    "household/priced-out-13",
];
/// Households in a shelter, as the opening seeds them too.
pub const IN_SHELTERS: &str = "household/in-shelters";
/// Households outside.
pub const OUTSIDE: &str = "household/outside";
/// The other figures of a group's households without a home, in declaration order. The last four are read for
/// other systems: those staying with others, those a year without a home, and what the period did.
pub const WAIT_COUNTS: [&str; 11] = [
    "household/priced-out-bps",
    "household/saving-1",
    "household/saving-2",
    "household/staying-with-members",
    IN_SHELTERS,
    OUTSIDE,
    "household/eviction-record",
    "household/staying-with-others",
    "household/a-year-without-a-home",
    "household/found-a-home",
    "household/refused-a-home",
];
/// The court's figures of a record, of the wait and of the spread of pay, in declaration order.
pub const AFTER_COUNTS: [&str; 5] = [
    "housing-court/record-periods",
    "housing-court/moves-bps",
    "housing-court/shelter-households",
    "housing-court/shelter-bps",
    "housing-court/host-hours",
];
/// Of a group paid wages, those a rent prices out where two rents come to this many hundredths of its mean money.
pub const SPREAD: [&str; SPREAD_AT.len()] = [
    "housing-court/priced-out-at-30",
    "housing-court/priced-out-at-40",
    "housing-court/priced-out-at-50",
    "housing-court/priced-out-at-60",
    "housing-court/priced-out-at-80",
    "housing-court/priced-out-at-100",
    "housing-court/priced-out-at-150",
];

fn row<const N: usize>(
    graph: &impl GraphSubstrate,
    node: NodeId,
    fields: [&str; N],
) -> Result<[u64; N]> {
    let mut values = [0; N];
    for (value, field) in values.iter_mut().zip(fields) {
        *value = step::node_count(graph, node, field)?;
    }
    Ok(values)
}

/// The court's figures of what losing a home does afterwards.
///
/// # Errors
/// Refuses a stored figure that is not whole.
pub(super) fn terms(graph: &impl GraphSubstrate, court: NodeId) -> Result<HomesAfterTerms> {
    let [record_periods, moves_bps, beds, shelter_bps, host_hours] =
        row(graph, court, AFTER_COUNTS)?;
    Ok(HomesAfterTerms {
        record_periods,
        moves_bps,
        beds,
        shelter_bps,
        host_hours,
        spread_bps: row(graph, court, SPREAD)?,
    })
}

/// A household group's households without a home as the period opens.
///
/// # Errors
/// Refuses a stored figure that is not whole.
pub(super) fn read(graph: &impl GraphSubstrate, household: NodeId) -> Result<HomesWaiting> {
    let [priced_out_bps, first, second, hosted, shelter, outside, record, ..] =
        row(graph, household, WAIT_COUNTS)?;
    Ok(HomesWaiting {
        since: row(graph, household, LOOKING)?,
        priced_out: row(graph, household, PRICED_OUT)?,
        priced_out_bps,
        saving: [first, second],
        hosted,
        shelter,
        outside,
        record,
        ..HomesWaiting::default()
    })
}

/// Every figure of a group's households without a home, in the order the node declares them.
#[must_use]
pub fn figures(waiting: &HomesWaiting) -> Vec<(&'static str, u64)> {
    let counts = [
        waiting.priced_out_bps,
        waiting.saving[0],
        waiting.saving[1],
        waiting.hosted,
        waiting.shelter,
        waiting.outside,
        waiting.record,
        waiting.with_others(),
        waiting.a_year(),
        waiting.housed,
        waiting.refused,
    ];
    let ages = array::from_fn::<_, WAIT_STEPS, _>(|at| (LOOKING[at], waiting.since[at]));
    let priced = array::from_fn::<_, WAIT_STEPS, _>(|at| (PRICED_OUT[at], waiting.priced_out[at]));
    ages.into_iter()
        .chain(priced)
        .chain(WAIT_COUNTS.into_iter().zip(counts))
        .collect()
}

/// The figures of `waiting` written to its group's node.
///
/// # Errors
/// Refuses a count past its range.
pub(super) fn write(
    waiting: &HomesWaiting,
    node: NodeId,
    writes: &mut Vec<PendingWrite>,
) -> Result<()> {
    for (field, value) in figures(waiting) {
        writes.push(step::count(WriteTarget::Node(node), field, value)?);
    }
    Ok(())
}

/// What the public can count of the place's households without a home as the period closed.
pub(super) fn without_homes(book: &HomesBook) -> OrganizerWithoutHomes {
    let sum = |figure: fn(&HomesWaiting) -> u64| -> u64 {
        book.groups.iter().map(|row| figure(&row.waiting)).sum()
    };
    let tenants: u64 = book.landlords.iter().map(|row| row.evicted).sum();
    let owners: u64 = book.owners.loans.iter().map(|row| row.put_out).sum();
    OrganizerWithoutHomes {
        with_others: sum(HomesWaiting::with_others),
        with_members: sum(|row| row.hosted),
        in_shelters: sum(|row| row.shelter),
        outside: sum(|row| row.outside),
        a_year: sum(HomesWaiting::a_year),
        priced_out: sum(HomesWaiting::unable),
        put_out: tenants + owners,
        housed: sum(|row| row.housed),
        refused: sum(|row| row.refused),
        on_record: sum(|row| row.record),
    }
}
