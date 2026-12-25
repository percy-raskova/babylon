//! The opening's jails and prisons (ADR450), one `PRISON` node for each: who is held, the officers' posts and those
//! filled, how people come and go, and the prices of organizing inside.
use super::graph;
use super::model::EconomicHouseholdSeed;
use super::national::NationalSources;
use super::EconomicCatalogError;
use crate::national_economy::{GamePrison, GamePrisonKind, GamePrisonPrices};
use babylon_bsl::scenario_seed::{NodeSeed, SeedAttribute};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::HouseholdKind;
use babylon_tick::prisons::{self, JAIL, PRISON, STATE_PRISON};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, EconomicCatalogError>;

const WHOLE: u64 = 10_000;

/// A part of a count, to the nearest whole person.
fn part(count: u64, bps: u16) -> Option<u64> {
    Some(count.checked_mul(bps.into())?.checked_add(WHOLE / 2)? / WHOLE)
}

/// The people that a place holds in state prison: none in a jail.
const fn in_prison(row: &GamePrison) -> u64 {
    match row.kind {
        GamePrisonKind::Jail { .. } => 0,
        GamePrisonKind::StatePrison { .. } => row.held,
    }
}

/// Where each prison stands on one running sum of the people held, in parts of 10,000: the share of the people sent to
/// prison that it takes runs from its own mark to the next. A jail takes none of them.
fn marks(places: &[GamePrison]) -> Option<Vec<(u64, u64)>> {
    let all: u64 = places.iter().map(in_prison).sum();
    let mut upto = 0_u64;
    let mut from = 0;
    places
        .iter()
        .map(|row| {
            upto = upto.checked_add(in_prison(row))?;
            let to = upto.checked_mul(WHOLE)?.checked_div(all)?;
            let marks = (from, to);
            from = to;
            Some(marks)
        })
        .collect()
}

fn fields(
    code: u64,
    row: &GamePrison,
    prices: GamePrisonPrices,
    (share_from, share_to): (u64, u64),
    in_prison: u64,
) -> Option<Vec<(&'static str, u64)>> {
    let (kind, intake, sent_bps, elsewhere_bps, year_dollars) = match row.kind {
        GamePrisonKind::Jail {
            intake_per_period,
            sent_bps,
            elsewhere_bps,
        } => (
            JAIL,
            intake_per_period,
            sent_bps.into(),
            elsewhere_bps.into(),
            0,
        ),
        GamePrisonKind::StatePrison { year_dollars } => (STATE_PRISON, 0, 0, 0, year_dollars),
    };
    // The people held for selling or taking, and the jail's county's people in state prison, by its part of those sent.
    let (for_street, away) = if kind == JAIL {
        let sent = WHOLE.checked_add(elsewhere_bps)?;
        (
            part(row.held, prices.drug_bps.checked_add(prices.theft_bps)?)?,
            in_prison.checked_mul(WHOLE)?.checked_div(sent)?,
        )
    } else {
        (0, 0)
    };
    let mut fields = vec![
        ("prison/code", code),
        ("prison/kind", kind),
        ("prison/county", row.county.as_str().parse().ok()?),
        ("prison/held", row.held),
        ("prison/members", part(row.held, prices.organized_bps)?),
        ("prison/officers", row.officers),
        ("prison/posts", row.posts),
        ("prison/officers-open", row.officers),
        ("prison/held-open", row.held),
        ("prison/year-dollars", year_dollars),
        ("prison/intake-open", intake),
        ("prison/leave-bps", row.leave_bps.into()),
        ("prison/sent-bps", sent_bps),
        ("prison/elsewhere-bps", elsewhere_bps),
        ("prison/share-from", share_from),
        ("prison/share-to", share_to),
        ("prison/organized-bps", prices.organized_bps.into()),
        ("prison/drug-bps", prices.drug_bps.into()),
        ("prison/theft-bps", prices.theft_bps.into()),
        ("prison/looking-bps", prices.looking_bps.into()),
        ("prison/had-record-bps", prices.had_record_bps.into()),
        ("prison/month-hours", prices.month_hours.into()),
        ("prison/held-street", for_street),
        ("prison/away", away),
        ("prison/first-held", if kind == JAIL { row.held } else { 0 }),
        ("prison/first-away", away),
        ("prison/visited-bps", prices.visited_bps.into()),
        ("prison/death-bps", prices.death_bps.into()),
        ("prison/post-hours", prices.post_hours.into()),
        ("prison/member-hours", prices.member_hours.into()),
        ("prison/rising-hours", prices.rising_hours.into()),
        ("prison/recruit-hours", prices.recruit_hours.into()),
        ("prison/search-hours", prices.search_hours.into()),
        ("prison/search-bps", prices.search_bps.into()),
        ("prison/shift-hours", prices.shift_hours.into()),
        ("prison/control-capacity", prices.control_capacity.into()),
        ("prison/hold-bps", prices.hold_bps.into()),
        ("prison/hold-periods", prices.hold_periods.into()),
        ("prison/terms-periods", prices.terms_periods.into()),
    ];
    // What a period leaves, nothing yet.
    fields.extend(
        [
            "prison/families",
            "prison/taken",
            "prison/taken-street",
            "prison/leaving",
            "prison/sent",
            "prison/elsewhere",
            "prison/arrived",
            "prison/released",
            "prison/moved",
            "prison/moved-members",
            "prison/in-transit",
            "prison/in-transit-members",
            "prison/standing",
            "prison/since",
            "prison/rises-from",
            "prison/rose-with",
            "prison/outside-hours",
            "prison/force-hours",
            "prison/freed",
            "prison/dead",
            "prison/deaths",
            "prison/out",
            "prison/lost",
            "prison/state-had",
            "prison/state-out",
            "prison/state-lost",
            "prison/home",
            "prison/home-lost",
            "prison/first-gone",
            "prison/first-back",
            "prison/ended",
            "prison/new-record",
        ]
        .map(|field| (field, 0)),
    );
    fields.extend(prisons::ENGINE_FIELDS.map(|field| (field, 0)));
    Some(fields)
}

/// Whose people the Census counted those in jail and prison among (ADR493): the account of the people of a jail's county
/// who live in no household, and those of the State's other counties. The game holds most counties in groups, each at its
/// largest place, so a prison's own county may have no account; the State's accounts share its people by their size.
pub(super) fn household(
    household: &EconomicHouseholdSeed,
    sources: &NationalSources,
) -> Result<Option<SeedAttribute>> {
    let (Some(held), EconomicLocation::County(county)) = (&sources.prisons, household.location)
    else {
        return Ok(None);
    };
    if household.kind != HouseholdKind::CollectiveResidence {
        return Ok(None);
    }
    let bad = |_| EconomicCatalogError::Opening("a prison");
    let county: u64 = county.geoid().as_str().parse().map_err(bad)?;
    let mut place = None;
    for row in &held.places {
        let stands: u64 = row.county.as_str().parse().map_err(bad)?;
        match row.kind {
            GamePrisonKind::Jail { .. } if stands == county => {
                return graph::attribute(prisons::HELD_COUNTY, county).map(Some);
            }
            GamePrisonKind::StatePrison { .. } if stands / 1_000 == county / 1_000 => {
                place = Some(county / 1_000);
            }
            _ => {}
        }
    }
    place
        .map(|state| graph::attribute(prisons::HELD_STATE, state))
        .transpose()
}

/// One node for each jail and prison the defines hold, its code its place in their order.
pub(super) fn nodes(scope: &str, sources: &NationalSources) -> Result<Vec<NodeSeed>> {
    let Some(held) = &sources.prisons else {
        return Ok(Vec::new());
    };
    let bad = || EconomicCatalogError::Opening("a prison");
    let marks = marks(&held.places).ok_or_else(bad)?;
    let inside = held.places.iter().map(in_prison).sum();
    (1..)
        .zip(&held.places)
        .zip(marks)
        .map(|((code, row), marks)| {
            let attributes = fields(code, row, held.prices, marks, inside)
                .ok_or_else(bad)?
                .into_iter()
                .map(|(field, value)| graph::attribute(field, value))
                .collect::<Result<Vec<_>>>()?;
            graph::node(scope, &prisons::prison_key(scope, code), PRISON, attributes)
        })
        .collect()
}
