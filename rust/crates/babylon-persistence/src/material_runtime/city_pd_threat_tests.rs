//! The State's threat counts the public acts City PD has documented in the last 13 periods, on
//! the real tick of the national campaign (ADR344 R4, the Director's ruling of 2026-12-12):
//! "Threat counts documented agitation, contacts and called strikes over 13 turns; steady public
//! work escalates the State, quiet turns let it cool."

use babylon_practice_contract::{
    CityPdCaseSource, OrganizerChoice, OrganizerOutcome, PerceivedThreat, PublicVenueRecordKind,
    StateTreeMemory, StateTreeRecord, TreeNodeId, DETAIN_KNOWN_ORGANIZERS, OBSERVE_PUBLIC_ACTIVITY,
    WATCH_THE_WORKPLACE,
};

use super::city_pd_detention_tests as detention_fixture;
use super::city_pd_stoppage_tests as stoppage_fixture;
use super::city_pd_witness_tests::Session;

fn node(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("an authored slug")
}

/// What the State reads and holds at the close of the session's last period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reading {
    period: u64,
    threat: PerceivedThreat,
    detain: bool,
    watch: bool,
}

fn reading(session: &Session) -> Reading {
    let register = session.material();
    let pd = register.city_pd().expect("PD");
    let period = register.completed_tick();
    let tree = pd.state_tree.as_ref().expect("the campaign plays the tree");
    Reading {
        period,
        threat: PerceivedThreat::from_city_pd(&pd.state.cases, pd.known_members(period), period),
        detain: tree.holding.contains(&node(DETAIN_KNOWN_ORGANIZERS)),
        watch: tree.holding.contains(&node(WATCH_THE_WORKPLACE)),
    }
}

/// The organization agitates at the workplace for four periods, then goes quiet. Each agitation
/// City PD documents raises the count, and the State adopts node 2, then node 3; once the acts
/// are 13 periods old the count is back to nothing.
#[test]
fn steady_agitation_escalates_the_state_and_quiet_periods_let_the_count_fall() {
    let mut session =
        stoppage_fixture::session("national-city-pd-threat-steady", StateTreeRecord::clone);
    let site = session
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the national campaign has agitation terms")
        .workplace_cell;
    let mut readings = Vec::new();
    for _ in 0..4 {
        detention_fixture::advance_ordering(&mut session, Some(OrganizerChoice::Agitate { site }));
        readings.push(reading(&session));
    }
    for _ in 0..14 {
        detention_fixture::advance_ordering(&mut session, None);
        readings.push(reading(&session));
    }
    let counts: Vec<_> = readings
        .iter()
        .map(|row| (row.period, row.threat.public_acts_last_13))
        .collect();
    // City PD's first paid visit is in period 2 and reads the acts of the periods before it.
    assert_eq!(
        &counts[..6],
        &[(1, 0), (2, 1), (3, 2), (4, 3), (5, 4), (6, 4)],
        "each documented agitation adds one"
    );
    let detain_from = readings.iter().find(|row| row.detain).map(|row| row.period);
    let watch_from = readings.iter().find(|row| row.watch).map(|row| row.period);
    assert!(
        detain_from.is_some_and(|detain| watch_from.is_some_and(|watch| detain < watch)),
        "the State adopts node 2, then node 3, as the count climbs: {readings:?}"
    );
    assert!(
        watch_from.is_some_and(|watch| watch <= 4),
        "steady work escalates the State within the four periods: {readings:?}"
    );
    // The acts of periods 1 to 4 leave the count from period 14 on, one a period.
    assert_eq!(
        &counts[12..],
        &[(13, 4), (14, 3), (15, 2), (16, 1), (17, 0), (18, 0)],
        "quiet periods let the count fall"
    );
}

/// A State that holds node 1 alone still documents a called strike: the venue publishes the call
/// in the period it is put, and the next visit City PD pays for reads it.
#[test]
fn a_called_strike_counts_while_the_state_holds_node_one_alone() {
    // A memory no count can pass: the State never adopts, so it holds the root alone.
    let mut session =
        stoppage_fixture::session("national-city-pd-threat-call", |record| StateTreeRecord {
            holding: record.holding.clone(),
            memory: StateTreeMemory::after_adoption(
                PerceivedThreat {
                    open_cases: u64::MAX,
                    known_members: u64::MAX,
                    public_acts_last_13: u64::MAX,
                },
                0,
            ),
        });
    stoppage_fixture::agitate_twice_then_call(&mut session);
    let called = session.material().completed_tick();
    let receipt = session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries")
        .receipts
        .iter()
        .find(|receipt| receipt.outcome == OrganizerOutcome::StrikeCalled)
        .expect("the call was put")
        .receipt_id;
    let record = session
        .material()
        .public_venue()
        .expect("venue")
        .records
        .iter()
        .find(|record| {
            record.kind
                == PublicVenueRecordKind::StrikeCalled {
                    organizer_receipt_id: receipt,
                }
        })
        .cloned()
        .expect("the venue publishes the call");
    assert_eq!(record.period, called);
    let before = reading(&session);

    detention_fixture::advance_ordering(&mut session, None);
    let register = session.material();
    let pd = register.city_pd().expect("PD");
    let case = pd
        .state
        .cases
        .iter()
        .find(|case| case.source_id == record.source_id)
        .expect("City PD's next visit documents the call");
    assert_eq!(case.source_kind, CityPdCaseSource::ObservedOrganizerReceipt);
    assert_eq!(case.source_receipt_id, Some(receipt));
    assert_eq!(
        (case.observed_period, case.acquired_period),
        (called, called + 1)
    );
    let after = reading(&session);
    assert_eq!(
        after.threat.public_acts_last_13,
        before.threat.public_acts_last_13 + 1,
        "the call is one more public act"
    );
    assert_eq!(
        after.threat.public_acts_last_13, 3,
        "two agitations and the call"
    );
    let tree = pd.state_tree.as_ref().expect("the tree");
    assert_eq!(
        tree.holding.iter().collect::<Vec<_>>(),
        vec![&node(OBSERVE_PUBLIC_ACTIVITY)],
        "the State holds node 1 alone"
    );
    assert_eq!(
        stoppage_fixture::stoppage_cases(register),
        vec![],
        "a State that does not hold node 3 opens no case from the call"
    );
}
