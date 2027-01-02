//! The people at work and looking for work follow the people who grow up, through the real tick (ADR476).

use crate::organizer_aid_fixture as fixture;
use crate::support::{self as country, Additions, Session};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_tick::material_world::{self, MaterialTickReceipts};
use std::collections::BTreeMap;

fn play(live: &mut Session, sink: &mut CollectingSink) -> MaterialTickReceipts {
    let candidate = fixture::prepare(live, None);
    let receipts = material_world::decode_material_receipts(candidate.material().receipt_bytes())
        .expect("the period's receipts decode");
    fixture::commit(live, sink, candidate);
    receipts
}

/// Each household's people at work and looking for work, before the period's staffing and after it.
fn forces(receipts: &MaterialTickReceipts) -> BTreeMap<FinalDemandPrincipalId, (u64, u64)> {
    let mut forces = BTreeMap::new();
    for row in &receipts.staffing_members {
        let force: &mut (u64, u64) = forces.entry(row.member.household_id()).or_default();
        force.0 += row.opening_employed + row.opening_reserve;
        force.1 += row.closing_employed + row.closing_reserve;
    }
    forces
}

/// Without ADR476 the count stays where the country opened and this fails in the first period in which somebody turns
/// 18.
#[test]
fn those_who_turn_18_look_for_work_and_the_count_follows_the_people() {
    let mut live = country::open(
        &Additions {
            growing_up: true,
            ..Additions::default()
        },
        country::organizer(),
    );
    let mut sink = CollectingSink::default();
    let mut last = BTreeMap::new();
    // Each place's people at work or looking for work and its adults, as the country opens.
    let mut opened: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut joined = 0;
    for period in 1..=12 {
        let receipts = play(&mut live, &mut sink);
        let forces = forces(&receipts);
        let homes: BTreeMap<_, _> = receipts
            .staffing_members
            .iter()
            .map(|row| {
                (
                    row.member.household_id(),
                    row.member.residence().to_string(),
                )
            })
            .collect();
        let mut places: BTreeMap<&String, (u64, u64)> = BTreeMap::new();
        for row in &receipts.household_lifecycle {
            let Some((before, after)) = forces.get(&row.principal_id) else {
                continue;
            };
            assert_eq!(
                before, after,
                "period {period}: hiring moves nobody in or out"
            );
            let as_it_was = before + row.workforce_left - row.workforce_joined;
            assert_eq!(
                last.insert(row.principal_id, *before).unwrap_or(as_it_was),
                as_it_was,
                "period {period}"
            );
            let home = &homes[&row.principal_id];
            if period == 1 {
                let place = opened.entry(home.clone()).or_default();
                place.0 += as_it_was;
                place.1 += row.opening.age_18_64;
            }
            let place = places.entry(home).or_default();
            place.0 += before;
            place.1 += row.closing.age_18_64;
            joined += row.workforce_joined;
        }
        for (home, (people, adults)) in places {
            let (at_first, of) = opened[home];
            assert_eq!(
                people,
                (at_first * adults + of / 2) / of,
                "period {period}: the opening's part of those aged 18 to 64 in {home}"
            );
        }
    }
    assert!(joined > 0, "nobody turned 18 in 12 periods");
}

#[test]
fn a_country_that_does_not_name_its_workforce_keeps_the_count_it_opened_with() {
    let mut live = country::open(&Additions::default(), country::organizer());
    let mut sink = CollectingSink::default();
    let opening = forces(&play(&mut live, &mut sink));
    for _ in 0..3 {
        let receipts = play(&mut live, &mut sink);
        assert_eq!(forces(&receipts), opening);
        assert_eq!(receipts.resident_workforce_attrition, []);
    }
}
