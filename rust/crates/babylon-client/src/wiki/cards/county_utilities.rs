//! Who in this county went without power, gas and water in the committed period.
//!
//! One card over the committed snapshot's household services: what the homes of the county needed of their utility,
//! what they got, how many people live in homes that went short, and whether the makers that serve them had machines
//! to spare. A period without a closed reading says so.

use std::collections::BTreeSet;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_persistence::production_observation::ProductionSnapshot;
use babylon_persistence::{national_economy, ArchiveSubjectKind};

use super::access;
use crate::cli;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Who went without power, gas and water here?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("county-utilities");

/// The product of the utility trade.
const UTILITY: &str = "utility";

/// The line for a period that holds no closed reading of the county's homes.
const NO_READING: &str =
    "This period says nothing yet about power, gas and water in the homes here.";

/// The line where every home got all it needed.
const NOBODY: &str = "Every home here got the power, gas and water it needed.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::County],
    question: QUESTION,
    render,
};

fn render(request: &CardRequest) -> CardOutcome {
    access::with_committed_snapshot(request, |snapshot| {
        if let Some(drift) = access::snapshot_drift(snapshot, request) {
            return CardOutcome::Refused(drift);
        }
        let reading = snapshot
            .production
            .as_ref()
            .and_then(|production| Shortfall::read(production, request.subject.id(), request.tick));
        outcome(reading.as_ref())
    })
}

/// What a county's homes needed of their utility in one period, and what they got.
#[derive(Debug, Default, PartialEq, Eq)]
struct Shortfall {
    people: u128,
    people_short: u128,
    needed: u128,
    got: u128,
    /// The batches that the county's utility makers ran, and the batches that their machines can run.
    ran: u128,
    could: u128,
}

impl Shortfall {
    /// The county's homes in `period`; `None` where none of them has a closed reading of it.
    fn read(production: &ProductionSnapshot, county: &str, period: u64) -> Option<Self> {
        let utility = national_economy::commodity_good_id(UTILITY).as_bytes();
        let mut read = Self::default();
        let mut makers = BTreeSet::new();
        let homes = production.household_service_accounts.iter().filter(|home| {
            matches!(home.location, EconomicLocation::County(place) if place.geoid().as_str() == county)
                && cli::identity_bytes(&home.good_id) == Some(utility)
        });
        for home in homes {
            let Some(done) = home.completed.as_ref().filter(|d| d.period == period) else {
                continue;
            };
            read.people += u128::from(home.person_count);
            if done.unmet > 0 {
                read.people_short += u128::from(home.person_count);
            }
            read.needed += u128::from(done.required);
            read.got += u128::from(done.satisfied);
            makers.extend(home.provider_site_ids.iter().map(String::as_str));
        }
        for site in &production.sites {
            if makers.contains(site.id.as_str()) {
                for process in &site.processes {
                    read.ran += u128::from(process.produced_batches.unwrap_or(0));
                    read.could += u128::from(process.available_batches);
                }
            }
        }
        (read.needed > 0).then_some(read)
    }
}

fn outcome(reading: Option<&Shortfall>) -> CardOutcome {
    match reading {
        None => CardOutcome::Missing(NO_READING.to_owned()),
        Some(read) if read.people_short == 0 => CardOutcome::Rows(vec![vec![access::segment(
            NOBODY.to_owned(),
            DossierTone::Bone,
        )]]),
        Some(read) => CardOutcome::Rows(compose(read)),
    }
}

/// Pure composition: how many people, how much they got, and whether the makers had machines to spare.
fn compose(read: &Shortfall) -> Vec<Vec<DossierSegment>> {
    let mut rows = vec![
        vec![access::segment(
            format!(
                "{} of {} people live in homes that went short.",
                human_numbers::grouped(read.people_short),
                human_numbers::grouped(read.people)
            ),
            DossierTone::Bone,
        )],
        vec![access::segment(
            format!(
                "The county's homes got {} of what they needed.",
                percent(read.got, read.needed)
            ),
            DossierTone::BoneDim,
        )],
    ];
    if read.ran > 0 && read.ran < read.could {
        rows.push(vec![access::segment(
            format!(
                "The makers that serve them ran {} of their machines, so machines weren't what was short.",
                percent(read.ran, read.could)
            ),
            DossierTone::BoneDim,
        )]);
    }
    rows
}

/// A part of a whole in percent to one decimal, rounded down, so that a part under the whole never reads as all of it.
fn percent(part: u128, whole: u128) -> String {
    let tenths = part * 1_000 / whole;
    format!("{}.{}%", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::geography::CountyGeoid;
    use babylon_persistence::{
        CompletedHouseholdService, ProductionHouseholdKind, ProductionHouseholdServiceAccount,
    };

    const WAYNE: &str = "26163";
    const PERIOD: u64 = 4;

    fn home(
        county: &str,
        good: &str,
        people: u64,
        unmet: u64,
    ) -> ProductionHouseholdServiceAccount {
        let county = CountyGeoid::try_from(county).expect("a county");
        ProductionHouseholdServiceAccount {
            kind: ProductionHouseholdKind::Ordinary,
            demand_principal_id: String::new(),
            location: EconomicLocation::domestic_county(county).expect("a state's county"),
            good_id: crate::dossier::hex_bytes(
                national_economy::commodity_good_id(good).as_bytes(),
            ),
            unit_id: String::new(),
            good: good.to_owned(),
            unit: String::new(),
            household_count: people / 2,
            person_count: people,
            provider_site_ids: Vec::new(),
            required_per_period: 1_000,
            completed: Some(CompletedHouseholdService {
                population_basis: None,
                period: PERIOD,
                required: 1_000,
                requested: 1_000,
                admitted: 1_000 - unmet,
                performed: 1_000 - unmet,
                satisfied: 1_000 - unmet,
                unmet,
                unused: 0,
                expired: 0,
            }),
        }
    }

    fn read(homes: Vec<ProductionHouseholdServiceAccount>) -> Option<Shortfall> {
        let mut production = access::empty_production();
        production.household_service_accounts = homes;
        Shortfall::read(&production, WAYNE, PERIOD)
    }

    fn lines(outcome: CardOutcome) -> Vec<String> {
        let CardOutcome::Rows(rows) = outcome else {
            panic!("the card has rows");
        };
        rows.iter()
            .map(|row| row.iter().map(|part| part.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn only_this_county_s_homes_and_only_their_utility_count() {
        let reading = read(vec![
            home(WAYNE, UTILITY, 200, 0),
            home(WAYNE, UTILITY, 100, 50),
            home(WAYNE, "household_services", 100, 900),
            home("26125", UTILITY, 100, 900),
        ])
        .expect("a reading");
        assert_eq!((reading.people, reading.people_short), (300, 100));
        assert_eq!((reading.needed, reading.got), (2_000, 1_950));
    }

    #[test]
    fn a_shortfall_says_who_how_much_and_whether_machines_were_short() {
        let reading = Shortfall {
            people: 1_700_000,
            people_short: 412_000,
            needed: 100_000,
            got: 99_999,
            ran: 73,
            could: 100,
        };
        assert_eq!(
            lines(outcome(Some(&reading))),
            [
                "412,000 of 1,700,000 people live in homes that went short.",
                "The county's homes got 99.9% of what they needed.",
                "The makers that serve them ran 73.0% of their machines, so machines weren't what was short.",
            ]
        );
        let flat_out = Shortfall {
            ran: 100,
            ..reading
        };
        assert_eq!(lines(outcome(Some(&flat_out))).len(), 2);
    }

    #[test]
    fn nobody_short_and_no_reading_each_say_so() {
        let reading = read(vec![home(WAYNE, UTILITY, 200, 0)]);
        assert_eq!(lines(outcome(reading.as_ref())), [NOBODY]);
        assert_eq!(read(Vec::new()), None);
        assert_eq!(outcome(None), CardOutcome::Missing(NO_READING.to_owned()));
    }
}
