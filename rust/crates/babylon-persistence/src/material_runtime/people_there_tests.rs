//! Whom the transfer misses at each workplace of the county (ADR425), read as the player's snapshot reads it, on the
//! real tick of the game.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_practice_contract::OrganizerChoice;
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::city_pd_bail_tests as campaign;
use super::city_pd_witness_tests::{self as fixture, Session};
use crate::organizer_runtime::people_there::{self, PeopleThere};

fn read(session: &Session) -> Vec<PeopleThere> {
    let graph = session.graph_session();
    let register = session.material();
    let config = register.organizer_config().expect("organizer");
    people_there::read(
        graph.graph(),
        graph.stable_resolver(),
        session.labor(),
        register.class_hours(),
        &config.county_workplaces,
    )
    .expect("the people read")
}

#[test]
fn the_first_close_says_whom_the_transfer_misses_at_each_workplace_of_the_county() {
    let foundation = campaign::game_foundation("people-there");
    let register = foundation.register.clone();
    let mut session = fixture::controlled_session(foundation, register, None);
    assert!(
        read(&session).iter().all(|row| row.left_out == 0),
        "nobody is read before the first close"
    );
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let command = fixture::opening_command(config, OrganizerChoice::Reinforce);
    let commitment = babylon_practice_contract::admit_organizer(config, state, &command)
        .expect("the order is admitted");
    let prepared = session
        .prepare_advance_with_organizer(
            &fixture::actions(&session, Some(&commitment)),
            Some(&commitment),
        )
        .expect("the period prepares");
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    let rows = read(&session);
    let labels = &session
        .material()
        .organizer_config()
        .expect("organizer")
        .county_workplaces;
    let named = |row: &PeopleThere| {
        labels
            .iter()
            .find(|label| label.workplace == row.workplace)
            .expect("a workplace of the county")
            .label
            .as_str()
    };
    assert!(rows.len() > 20, "{} workplaces", rows.len());
    for row in &rows {
        assert!(row.left_out <= row.at_work, "{}: {row:?}", named(row));
        assert_eq!((row.met, row.came_over), (0, 0), "nobody was met there");
    }
    // The lowest pay of the county is in its restaurants and hotels, and its offices are among the best paid.
    let missed = |label: &str| {
        let row = rows
            .iter()
            .find(|row| named(row) == format!("Wayne County: {label} (private)"))
            .expect("a private workplace of the county");
        row.left_out * 100 / row.at_work
    };
    let (hotels, offices) = (
        missed("Leisure and hospitality"),
        missed("Business services"),
    );
    assert!(hotels > 15 && hotels < 60, "{hotels} in 100");
    assert!(offices * 3 < hotels, "{offices} in 100 against {hotels}");
}
