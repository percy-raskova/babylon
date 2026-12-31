//! Who comes into this county to work, who goes out of it, and where the pay goes (ADR550).
//!
//! One card over the committed production snapshot, with the Census Bureau's own counts under it. A county whose
//! people and workplaces are in the books of its region shows the bureau's counts alone, and says so. The card only
//! shows: no rule of the game reads it.

use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::production_observation::{self, Commuters, CountyCommuting};
use babylon_persistence::{national_commuting, national_counties, ArchiveSubjectKind};

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone, Named};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Who comes here to work, who leaves to work, and where does the pay go?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("county-commutes");

/// The places listed each way, at most this many.
const LISTED: usize = 4;

/// The honest line for a county without books of its own.
const IN_A_REGION: &str =
    "The game counts this county's people and workplaces with the rest of its region.";

/// What the organization's own view says: only the full view reads the books of every workplace.
const NOT_KNOWN: &str =
    "Who works where is in the books of the workplaces. Press K for the full view, which shows it.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::County],
    question: QUESTION,
    render,
};

fn render(request: &CardRequest) -> CardOutcome {
    let Ok(county) = CountyGeoid::try_from(request.subject.id()) else {
        return CardOutcome::Refused("This page names no county.".to_owned());
    };
    let surveyed = match national_commuting::national_commuting_reference() {
        Ok(table) => table.out_and_in(county),
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    access::with_committed_snapshot(request, |snapshot| {
        if let Some(drift) = access::snapshot_drift(snapshot, request) {
            return CardOutcome::Refused(drift);
        }
        let live = snapshot
            .production
            .as_ref()
            .map(|production| production_observation::county_commuting(production, county));
        let live = match &live {
            Some(Some(live)) => Ok(live),
            Some(None) => Err(IN_A_REGION),
            None => Err(NOT_KNOWN),
        };
        CardOutcome::Rows(compose(live, surveyed, county_name))
    })
}

/// A county's name, or its code where the record has no name for it.
fn county_name(county: CountyGeoid) -> String {
    national_counties::national_county_reference()
        .ok()
        .and_then(|counties| counties.county(county).ok())
        .map_or_else(|| county.to_string(), |county| county.name().to_owned())
}

/// Pure composition: those who come in and those who go out, or why nobody can say, then the bureau's own counts.
fn compose(
    live: Result<&CountyCommuting, &str>,
    (out, come_in): (u64, u64),
    name: impl Fn(CountyGeoid) -> String,
) -> Vec<Vec<DossierSegment>> {
    let mut rows = Vec::new();
    match live {
        Ok(live) => {
            rows.extend(way(
                "Come in to work",
                live.come_in,
                "live in",
                &live.from,
                &name,
            ));
            rows.extend(way(
                "Go out to work",
                live.go_out,
                "work in",
                &live.to,
                &name,
            ));
        }
        Err(why) => rows.push(vec![access::segment(why.to_owned(), DossierTone::BoneDim)]),
    }
    let count = |persons: u64| human_numbers::grouped(u128::from(persons));
    rows.push(vec![access::segment(
        format!(
            "The Census Bureau's survey of 2016 to 2020 counted {} who came into this county to work and {} who \
             left it to work.",
            count(come_in),
            count(out)
        ),
        DossierTone::BoneDim,
    )]);
    rows
}

/// One direction: how many, their hours and pay a turn, and the places most of them are from or go to.
fn way(
    title: &str,
    people: Commuters,
    verb: &str,
    places: &[(CountyGeoid, u64)],
    name: impl Fn(CountyGeoid) -> String,
) -> Vec<Vec<DossierSegment>> {
    let title = access::segment(format!("{title}: "), DossierTone::Bone);
    let Some(each) = people.pay_a_person() else {
        return vec![vec![
            title,
            access::segment("nobody".to_owned(), DossierTone::BoneDim),
        ]];
    };
    let count = |persons: u64| human_numbers::grouped(u128::from(persons));
    let plain = |words: String| access::segment(words, DossierTone::BoneDim);
    let mut listed = vec![plain(format!("They {verb}: "))];
    for (at, (county, persons)) in places.iter().take(LISTED).enumerate() {
        if at > 0 {
            listed.push(plain(", ".to_owned()));
        }
        listed.push(access::name(name(*county), Named::County(*county)));
        listed.push(plain(format!(" {}", count(*persons))));
    }
    let others: u64 = places.iter().skip(LISTED).map(|(_, persons)| persons).sum();
    if others > 0 {
        listed.push(plain(format!(", elsewhere {}", count(others))));
    }
    vec![
        vec![
            title,
            access::segment(
                format!(
                    "{} people. Next turn opens with {} hours of work for them, at {} before tax, or {} each",
                    count(people.persons),
                    count(people.hours),
                    human_numbers::money(people.pay_micros),
                    human_numbers::money(each)
                ),
                DossierTone::BoneDim,
            ),
        ],
        listed,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn county(geoid: &str) -> CountyGeoid {
        CountyGeoid::try_from(geoid).expect("a county")
    }

    fn lines(live: Result<&CountyCommuting, &str>) -> Vec<String> {
        compose(live, (183, 243), |county| format!("County {county}"))
            .iter()
            .map(|row| row.iter().map(|part| part.text.as_str()).collect())
            .collect()
    }

    const SURVEY: &str =
        "The Census Bureau's survey of 2016 to 2020 counted 243 who came into this county to work \
                          and 183 who left it to work.";

    #[test]
    fn the_card_says_who_comes_in_who_goes_out_and_what_they_earn() {
        let people = |persons: u64, dollars: i128| Commuters {
            persons,
            hours: persons * 160,
            pay_micros: dollars * 1_000_000,
        };
        let live = CountyCommuting {
            stay: people(5_000, 1),
            come_in: people(2_000, 18_000_000),
            go_out: Commuters::default(),
            from: ["26125", "26099", "26115", "26161", "26093", "26049"]
                .into_iter()
                .zip([900, 500, 300, 200, 60, 40])
                .map(|(geoid, persons)| (county(geoid), persons))
                .collect(),
            to: Vec::new(),
        };
        assert_eq!(
            lines(Ok(&live)),
            [
                "Come in to work: 2,000 people. Next turn opens with 320,000 hours of work for them, at $18 million before tax, or $9,000 \
                 each",
                "They live in: County 26125 900, County 26099 500, County 26115 300, County 26161 200, elsewhere 100",
                "Go out to work: nobody",
                SURVEY,
            ]
        );
    }

    #[test]
    fn a_county_in_a_region_shows_the_survey_alone() {
        assert_eq!(lines(Err(IN_A_REGION)), [IN_A_REGION, SURVEY]);
        assert_eq!(lines(Err(NOT_KNOWN)), [NOT_KNOWN, SURVEY]);
    }
}
