//! Whom the transfer misses at each workplace of the county (ADR425), read as the player's snapshot reads it, on the
//! real tick of the game.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_practice_contract::{
    self as practice, OrganizerChoice, OrganizerInvestigatedWorkplace,
};
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::city_pd_bail_tests as campaign;
use super::city_pd_witness_tests::{self as fixture, Session};
use crate::organizer_runtime::companies_there;
use crate::organizer_runtime::people_there::{self, PeopleThere};

fn read(session: &Session) -> Vec<PeopleThere> {
    people_there::read(session).expect("the people read")
}

#[test]
fn the_first_close_says_whom_the_transfer_misses_at_each_workplace_of_the_county() {
    let foundation = campaign::game_foundation("people-there");
    let register = foundation.register.clone();
    let mut session = fixture::controlled_session(foundation, register, None);
    assert!(
        read(&session).is_empty(),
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
    let config = session.material().organizer_config().expect("organizer");
    let home = config.strike.expect("our workplace");
    let named = |row: &PeopleThere| {
        if row.workplace == home {
            return config.workplace_label.as_str();
        }
        config
            .county_workplaces
            .iter()
            .find(|label| label.workplace == row.workplace)
            .expect("a workplace of the county")
            .label
            .as_str()
    };
    let at_home: Vec<_> = rows.iter().filter(|row| row.workplace == home).collect();
    assert_eq!(at_home.len(), 1, "our workplace has its own reading");
    assert!(at_home[0].at_work > 0);
    assert!(!config
        .county_workplaces
        .iter()
        .any(|row| row.workplace == home));
    assert!(rows.len() > 20, "{} workplaces", rows.len());
    for row in &rows {
        assert!(row.left_out <= row.at_work, "{}: {row:?}", named(row));
        if row.workplace != home {
            assert_eq!((row.met, row.came_over), (0, 0), "nobody was met there");
        }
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

#[test]
fn a_company_is_named_only_at_a_workplace_known_from_the_inside() {
    let foundation = campaign::game_foundation("companies-there");
    let world = &foundation.register;
    let config = world.organizer_config().expect("organizer");
    let state = world.organizer_state().expect("state");
    let journal = world.organizer_journal().expect("journal");
    let ours = config.controlled_actor_id;
    let mut view = practice::organizer_view(config, state, journal, ours).expect("the view");
    let home = config.strike.expect("our workplace");
    assert!(view.other_strike_workplaces.is_empty() && view.investigated_workplaces.is_empty());
    let told = companies_there::read(world, &view);
    assert_eq!(told.len(), 1, "our own workplace and no other: {told:?}");
    assert_eq!(told[0].workplace, home);

    let labeled = |label: &str| {
        let workplaces = &config.county_workplaces;
        let found = workplaces.iter().find(|row| row.label.contains(label));
        found.expect("a workplace of the county").workplace
    };
    let restaurants = labeled("Leisure and hospitality (private)");
    let looked_into = |workplace| OrganizerInvestigatedWorkplace {
        workplace,
        period: 1,
    };
    view.investigated_workplaces = vec![looked_into(restaurants), looked_into(home)];
    let told = companies_there::read(world, &view);
    let mut known: Vec<_> = told.iter().map(|row| row.workplace.site_id).collect();
    known.sort_unstable();
    let mut both = [home.site_id, restaurants.site_id];
    both.sort_unstable();
    assert_eq!(known, both, "each once, and none that nobody looked into");
    assert_ne!(told[0].company, told[1].company);
}
