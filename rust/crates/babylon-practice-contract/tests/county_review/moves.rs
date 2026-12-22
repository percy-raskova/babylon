//! People who leave the people looking for work with one crew and are taken on by another: the roll's
//! step, the away table and the schema of a state that holds them.
use crate::support::{self, Changes, B50};
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    AwayRow, CountyPeriodFacts, CountyReviewConfig, CountyReviewError, CountyReviewState, CrewMove,
    Roster, SessionRecord, COUNTY_REVIEW_MOVES_SCHEMA_VERSION, COUNTY_REVIEW_SCHEMA_VERSION,
};

/// The facts of a close with the given changes and moves; each crew closes where they leave it.
fn facts(
    c: &CountyReviewConfig,
    r: &Roster,
    changes: &[(u32, Changes)],
    moves: &[(u32, u32, u64)],
) -> CountyPeriodFacts {
    let households: Vec<u64> = r.groups.iter().map(|g| g.households).collect();
    let mut f = support::facts(c, r, changes, &households);
    for (from, host, persons) in moves {
        f.crews[*from as usize].closing_seeking -= persons;
        f.crews[*host as usize].closing_at_work += persons;
        f.moves.push(CrewMove {
            from: *from,
            host: *host,
            persons: *persons,
        });
    }
    f
}

fn away(home: u32, host: u32, at_work: u64, seeking: u64) -> AwayRow {
    AwayRow {
        home,
        host,
        at_work,
        seeking,
    }
}

/// The people the engine counts, over every crew: (at work, looking for work).
fn engine_people(c: &CountyReviewConfig, r: &Roster) -> (u64, u64) {
    (0..u32::try_from(c.crews.len()).expect("few crews")).fold((0, 0), |sum, crew| {
        (
            sum.0 + r.engine_at_work(crew),
            sum.1 + r.engine_seeking(crew),
        )
    })
}

/// The people the households hold, over every row: (at work, looking for work).
fn household_people(r: &Roster) -> (u64, u64) {
    r.band_counts().iter().fold((0, 0), |sum, band| {
        (sum.0 + band.people_at_work, sum.1 + band.people_seeking)
    })
}

/// Three crews of one group: crew 0 has three households looking for work, crew 1 two at work, crew 2
/// one at work.
fn three_crews() -> (CountyReviewConfig, Roster) {
    let c = support::config(&[(6, 0, false)], &[0, 0, 0]);
    let r = support::hand_roster(
        &c,
        &[
            ((0, B50, Some(0), 0, 1, 0), 3, 0),
            ((0, B50, Some(1), 1, 0, 0), 2, 0),
            ((0, B50, Some(2), 1, 0, 0), 1, 0),
        ],
    );
    (c, r)
}

/// The roster after two of crew 0's people moved to work with crew 1.
fn after_the_move() -> (CountyReviewConfig, Roster) {
    let (c, r) = three_crews();
    let f = facts(&c, &r, &[], &[(0, 1, 2)]);
    let rolled = practice_contract::roll_forward(&c, &r, &f).expect("rolls");
    (c, rolled)
}

#[test]
fn a_move_is_one_transfer_that_conserves_the_people_of_the_pair() {
    let (c, before) = three_crews();
    let (_, r) = after_the_move();
    assert_eq!(
        support::rows(&r),
        vec![
            ((0, B50, Some(0), 0, 1, 0), 1, 0),
            ((0, B50, Some(0), 1, 0, 0), 2, 0),
            ((0, B50, Some(1), 1, 0, 0), 2, 0),
            ((0, B50, Some(2), 1, 0, 0), 1, 0),
        ],
        "the movers' households stay under their home crew, with a person at work"
    );
    assert_eq!(r.away, vec![away(0, 1, 2, 0)]);
    assert_eq!((r.engine_at_work(0), r.engine_seeking(0)), (0, 1));
    assert_eq!((r.engine_at_work(1), r.engine_seeking(1)), (4, 0));
    let (work_before, seeking_before) = engine_people(&c, &before);
    assert_eq!(engine_people(&c, &r), (work_before + 2, seeking_before - 2));
    assert_eq!(engine_people(&c, &r), household_people(&r));
    assert_eq!(r.groups, before.groups, "no household came or went");
    practice_contract::validate_roster(&c, &r).expect("the rolled roster is valid");
}

#[test]
fn a_mover_the_host_lays_off_looks_for_work_at_the_host_and_at_home_in_the_rows() {
    let (c, r) = after_the_move();
    // The host lays off two of its four at work: its own and its guests give one each.
    let f = facts(
        &c,
        &r,
        &[(
            1,
            Changes {
                separations: 2,
                ..Changes::default()
            },
        )],
        &[],
    );
    let rolled = practice_contract::roll_forward(&c, &r, &f).expect("rolls");
    assert_eq!(rolled.away, vec![away(0, 1, 1, 1)]);
    assert_eq!(
        support::rows(&rolled),
        vec![
            ((0, B50, Some(0), 0, 1, 0), 2, 0),
            ((0, B50, Some(0), 1, 0, 0), 1, 0),
            ((0, B50, Some(1), 0, 1, 0), 1, 0),
            ((0, B50, Some(1), 1, 0, 0), 1, 0),
            ((0, B50, Some(2), 1, 0, 0), 1, 0),
        ]
    );
    assert_eq!((rolled.engine_at_work(1), rolled.engine_seeking(1)), (2, 2));
    assert_eq!(engine_people(&c, &rolled), household_people(&rolled));
}

#[test]
fn a_host_that_stops_returns_its_movers_households_to_looking_for_work() {
    let (c, r) = after_the_move();
    let f = facts(
        &c,
        &r,
        &[(
            1,
            Changes {
                separations: 4,
                ..Changes::default()
            },
        )],
        &[],
    );
    let rolled = practice_contract::roll_forward(&c, &r, &f).expect("rolls");
    assert_eq!(
        support::rows(&rolled),
        vec![
            ((0, B50, Some(0), 0, 1, 0), 3, 0),
            ((0, B50, Some(1), 0, 1, 0), 2, 0),
            ((0, B50, Some(2), 1, 0, 0), 1, 0),
        ],
        "every household of crew 0 looks for work again, under its home crew"
    );
    assert_eq!(
        rolled.away,
        vec![away(0, 1, 0, 2)],
        "the engine counts the two with the host's people looking for work"
    );
    assert_eq!((rolled.engine_at_work(1), rolled.engine_seeking(1)), (0, 4));
    assert_eq!((rolled.engine_at_work(0), rolled.engine_seeking(0)), (0, 1));
    assert_eq!(engine_people(&c, &rolled), household_people(&rolled));
}

/// The roster after the host stopped: two of crew 0's people look for work with crew 1.
fn after_the_stop() -> (CountyReviewConfig, Roster) {
    let (c, mut r) = three_crews();
    r.rows[1].key.at_work = 0;
    r.rows[1].key.seeking = 1;
    r.rows.sort_by_key(|row| row.key);
    r.away = vec![away(0, 1, 0, 2)];
    practice_contract::validate_roster(&c, &r).expect("valid");
    (c, r)
}

#[test]
fn a_mover_who_moves_again_is_away_at_the_new_host() {
    let (c, r) = after_the_stop();
    // Crew 1's people looking for work are its own two and the two guests: of four who move to
    // crew 2, each gives two.
    let f = facts(&c, &r, &[], &[(1, 2, 4)]);
    let rolled = practice_contract::roll_forward(&c, &r, &f).expect("rolls");
    assert_eq!(rolled.away, vec![away(0, 2, 2, 0), away(1, 2, 2, 0)]);
    assert_eq!(
        support::rows(&rolled),
        vec![
            ((0, B50, Some(0), 0, 1, 0), 1, 0),
            ((0, B50, Some(0), 1, 0, 0), 2, 0),
            ((0, B50, Some(1), 1, 0, 0), 2, 0),
            ((0, B50, Some(2), 1, 0, 0), 1, 0),
        ]
    );
    assert_eq!((rolled.engine_at_work(2), rolled.engine_seeking(2)), (5, 0));
    assert_eq!((rolled.engine_at_work(1), rolled.engine_seeking(1)), (0, 0));
    assert_eq!(engine_people(&c, &rolled), household_people(&rolled));
}

#[test]
fn a_mover_taken_on_by_the_home_crew_is_away_no_longer() {
    let (c, mut r) = after_the_stop();
    // Only the guests look for work with crew 1.
    r.rows.retain(|row| row.key.crew != Some(1));
    r.groups[0].households = 4;
    let c = CountyReviewConfig {
        groups: {
            let mut groups = c.groups.clone();
            groups[0].opening_households = 4;
            groups
        },
        ..c
    };
    let f = facts(&c, &r, &[], &[(1, 0, 2)]);
    let rolled = practice_contract::roll_forward(&c, &r, &f).expect("rolls");
    assert_eq!(rolled.away, Vec::<AwayRow>::new());
    assert_eq!((rolled.engine_at_work(0), rolled.engine_seeking(0)), (2, 1));
    assert_eq!(
        practice_contract::county_review_state_schema(&rolled, None),
        COUNTY_REVIEW_SCHEMA_VERSION
    );
}

#[test]
fn a_departure_at_the_host_falls_on_guests_and_their_home_households() {
    let (c, r) = after_the_move();
    let f = facts(
        &c,
        &r,
        &[(
            1,
            Changes {
                left_at_work: 4,
                ..Changes::default()
            },
        )],
        &[],
    );
    let rolled = practice_contract::roll_forward(&c, &r, &f).expect("rolls");
    assert_eq!(rolled.away, Vec::<AwayRow>::new());
    assert_eq!(
        support::rows(&rolled),
        vec![
            ((0, B50, None, 0, 0, 0), 4, 0),
            ((0, B50, Some(0), 0, 1, 0), 1, 0),
            ((0, B50, Some(2), 1, 0, 0), 1, 0),
        ]
    );
}

fn group_people(r: &Roster, group: u32) -> (u64, u64) {
    r.rows
        .iter()
        .filter(|row| row.key.group == group)
        .fold((0, 0), |sum, row| {
            (
                sum.0 + u64::from(row.key.at_work) * row.households,
                sum.1 + u64::from(row.key.seeking) * row.households,
            )
        })
}

#[test]
fn a_move_within_a_group_keeps_its_totals_and_one_across_groups_counts_with_the_home_group() {
    // Crews 0 and 1 belong to group 0, crew 2 to group 1.
    let c = support::config(&[(5, 0, false), (1, 0, false)], &[0, 0, 1]);
    let r = support::hand_roster(
        &c,
        &[
            ((0, B50, Some(0), 0, 1, 0), 3, 0),
            ((0, B50, Some(1), 1, 0, 0), 2, 0),
            ((1, B50, Some(2), 1, 0, 0), 1, 0),
        ],
    );
    let within =
        practice_contract::roll_forward(&c, &r, &facts(&c, &r, &[], &[(0, 1, 1)])).expect("rolls");
    assert_eq!(within.groups, r.groups);
    assert_eq!(
        group_people(&within, 0),
        (3, 2),
        "one of the group found work"
    );
    assert_eq!(group_people(&within, 1), (1, 0));
    assert_eq!(
        group_people(&within, 0).0 + group_people(&within, 0).1,
        group_people(&r, 0).0 + group_people(&r, 0).1,
        "the group's people in the labor force are the same"
    );

    let across =
        practice_contract::roll_forward(&c, &r, &facts(&c, &r, &[], &[(0, 2, 2)])).expect("rolls");
    assert_eq!(
        across.groups, r.groups,
        "the households stay in their group"
    );
    assert_eq!(
        group_people(&across, 0),
        (4, 1),
        "the movers' households are group 0's, wherever they work"
    );
    assert_eq!(group_people(&across, 1), (1, 0));
    assert_eq!(across.away, vec![away(0, 2, 2, 0)]);
    assert_eq!(across.engine_at_work(2), 3);
    assert_eq!(engine_people(&c, &across), household_people(&across));
}

#[test]
fn a_move_of_more_than_look_for_work_or_out_of_order_refuses() {
    let (c, r) = three_crews();
    let mut f = facts(&c, &r, &[], &[(0, 1, 3)]);
    f.moves[0].persons = 4;
    f.crews[1].closing_at_work = 6;
    assert_eq!(
        practice_contract::roll_forward(&c, &r, &f),
        Err(CountyReviewError::RosterEngineMismatch)
    );
    let mut f = facts(&c, &r, &[], &[(0, 2, 1), (0, 1, 1)]);
    assert_eq!(
        practice_contract::roll_forward(&c, &r, &f),
        Err(CountyReviewError::MovesNotCanonical)
    );
    f.moves = vec![CrewMove {
        from: 0,
        host: 0,
        persons: 1,
    }];
    assert_eq!(
        practice_contract::roll_forward(&c, &r, &f),
        Err(CountyReviewError::MovesNotCanonical)
    );
    // The closing counts must be those after the moves.
    let mut f = facts(&c, &r, &[], &[(0, 1, 1)]);
    f.crews[1].closing_at_work -= 1;
    assert_eq!(
        practice_contract::roll_forward(&c, &r, &f),
        Err(CountyReviewError::RosterEngineMismatch)
    );
}

#[test]
fn an_away_table_out_of_order_or_beyond_its_crew_refuses() {
    let (c, r) = after_the_move();
    let with = |rows: Vec<AwayRow>| {
        let mut changed = r.clone();
        changed.away = rows;
        practice_contract::validate_roster(&c, &changed)
    };
    assert_eq!(
        with(vec![away(0, 2, 1, 0), away(0, 1, 1, 0)]),
        Err(CountyReviewError::AwayNotCanonical)
    );
    assert_eq!(
        with(vec![away(0, 1, 0, 0)]),
        Err(CountyReviewError::AwayNotCanonical)
    );
    assert_eq!(
        with(vec![away(1, 1, 1, 0)]),
        Err(CountyReviewError::AwayNotCanonical)
    );
    assert_eq!(
        with(vec![away(0, 7, 1, 0)]),
        Err(CountyReviewError::UnknownCrew)
    );
    assert_eq!(
        with(vec![away(0, 1, 3, 0)]),
        Err(CountyReviewError::RosterEngineMismatch)
    );
}

fn state(roster: Roster, schema_version: u32) -> CountyReviewState {
    CountyReviewState {
        schema_version,
        roster,
        last_facts: None,
        last_session: None,
        government: None,
    }
}

#[test]
fn a_state_with_nobody_away_keeps_its_bytes_and_one_with_movers_has_its_own_schema_and_domain() {
    let (c, plain) = three_crews();
    let bytes = practice_contract::encode_county_review_state(&state(
        plain.clone(),
        COUNTY_REVIEW_SCHEMA_VERSION,
    ))
    .expect("encodes");
    let text = String::from_utf8(bytes.clone()).expect("text");
    assert!(text.starts_with("babylon.county-review-state.v1\0{\"schema_version\":1,"));
    assert!(!text.contains("away") && !text.contains("moves"));
    assert_eq!(
        practice_contract::encode_county_review_state(&state(
            plain,
            COUNTY_REVIEW_MOVES_SCHEMA_VERSION
        )),
        Err(CountyReviewError::UnsupportedSchema),
        "a state with nobody away has no second encoding"
    );

    let (_, moved) = after_the_move();
    assert_eq!(
        practice_contract::encode_county_review_state(&state(
            moved.clone(),
            COUNTY_REVIEW_SCHEMA_VERSION
        )),
        Err(CountyReviewError::UnsupportedSchema)
    );
    let held = state(moved, COUNTY_REVIEW_MOVES_SCHEMA_VERSION);
    practice_contract::validate_county_review_state(&c, &held).expect("valid");
    let bytes = practice_contract::encode_county_review_state(&held).expect("encodes");
    let text = String::from_utf8(bytes.clone()).expect("text");
    assert!(
        text.starts_with("babylon.county-review-state.v2\0{\"schema_version\":2,"),
        "a reader of the first schema refuses the domain and the version"
    );
    assert_eq!(
        practice_contract::decode_county_review_state(&bytes).expect("decodes"),
        held
    );
    // The same payload under the first domain, or with the first version, is refused.
    let payload = &text["babylon.county-review-state.v2\0".len()..];
    let relabelled = format!("babylon.county-review-state.v1\0{payload}");
    assert_eq!(
        practice_contract::decode_county_review_state(relabelled.as_bytes()),
        Err(CountyReviewError::UnsupportedSchema)
    );
    let downgraded = text.replacen("\"schema_version\":2", "\"schema_version\":1", 1);
    assert_eq!(
        practice_contract::decode_county_review_state(downgraded.as_bytes()),
        Err(CountyReviewError::UnsupportedSchema)
    );
}

#[test]
fn a_close_that_moved_people_puts_the_state_under_the_moves_schema() {
    let (c, r) = three_crews();
    let f = facts(&c, &r, &[], &[(0, 1, 3)]);
    assert_eq!(
        practice_contract::county_review_state_schema(&r, Some(&f)),
        COUNTY_REVIEW_MOVES_SCHEMA_VERSION
    );
    assert_eq!(
        practice_contract::county_review_state_schema(&r, None),
        COUNTY_REVIEW_SCHEMA_VERSION
    );
}

/// One group, two crews. Crew 0 has two households with a person at work, one of them away with
/// crew 1; crew 1 has one household at work, so the engine counts two at work with it.
fn one_away() -> (CountyReviewConfig, Roster) {
    let c = support::config(&[(3, 0, false)], &[0, 0]);
    let mut r = support::hand_roster(
        &c,
        &[
            ((0, B50, Some(0), 1, 0, 0), 2, 0),
            ((0, B50, Some(1), 1, 0, 0), 1, 0),
        ],
    );
    r.away = vec![away(0, 1, 1, 0)];
    (c, r)
}

fn rank_of(record: &SessionRecord, crew: u32) -> u32 {
    record
        .rows
        .iter()
        .find(|row| row.key.crew == Some(crew))
        .expect("the crew has a row")
        .rank
}

#[test]
fn a_mover_s_pay_is_its_own_household_s_and_not_the_host_s_households() {
    let (c, r) = one_away();
    let mut f = facts(&c, &r, &[], &[]);
    // Crew 0 paid its one person present 500; crew 1 paid its two people 600, 300 each.
    f.crews[0].accrued_wages_micros = 500;
    f.crews[1].accrued_wages_micros = 600;
    f.groups[0].taxed_wages_micros = 1_100;
    f.groups[0].wage_tax_collected_micros = 110;
    let held = practice_contract::hold_session(&c, &r, &f, None).expect("the session is held");
    // Crew 0's two households have 500 + 300 between them, 400 each; crew 1's household has 300.
    // Were the mover's pay the host's households', crew 1's would have 600 and crew 0's 250 each.
    assert_eq!(rank_of(&held.record, 0), 1);
    assert_eq!(rank_of(&held.record, 1), 2);

    // With nobody away the same wages rank the crews by their own pay a person.
    let mut plain = r.clone();
    plain.away.clear();
    let mut f = facts(&c, &plain, &[], &[]);
    f.crews[0].accrued_wages_micros = 500;
    f.crews[1].accrued_wages_micros = 600;
    f.groups[0].taxed_wages_micros = 1_100;
    f.groups[0].wage_tax_collected_micros = 110;
    let held = practice_contract::hold_session(&c, &plain, &f, None).expect("the session is held");
    assert_eq!(rank_of(&held.record, 0), 2, "250 each");
    assert_eq!(rank_of(&held.record, 1), 1, "600");
}
