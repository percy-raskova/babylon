//! Common land on the real tick of the national game (ADR441): members who hold their jobs in the organization's
//! county are sent to it by the player's order, and the hours they give there grow food for the county's tables and
//! undo wear on the state's fields. The organization opens with the members, which in play takes months of organizing.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{CircuitAccounting, FinalDemandPrincipalId};
use babylon_practice_contract::{
    MemberSlice, OrganizationMember, OrganizerChoice, OrganizerMemberHours,
};
use babylon_tick::farmland;
use babylon_tick::material_world::{self, MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeSet;

use super::city_pd_bail_tests as bail;
use super::city_pd_witness_tests::{self as fixture, Session};
use super::MaterialRuntimeFoundation;

/// The member households the organization opens with.
const MEMBERS: u64 = 100;

/// Michigan, the state of the organization's county.
const MICHIGAN: u64 = 26;

/// The game's opening with `MEMBERS` households of one group in the organization, at the first of the county's
/// workplaces that employs one.
fn with_members(foundation: &MaterialRuntimeFoundation) -> MaterialWorldRegister {
    let register = &foundation.register;
    let config = register.organizer_config().expect("organizer").clone();
    let mut state = register.organizer_state().expect("state").clone();
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the game keeps money");
    };
    let (household, slice) = config
        .county_workplaces
        .iter()
        .find_map(|row| {
            let place = row.workplace;
            let job = economy.employment.iter().find(|job| {
                job.site_id.as_bytes() == place.site_id && job.unit_id.as_bytes() == place.unit_id
            })?;
            let slice = MemberSlice {
                site_id: place.site_id,
                unit_id: place.unit_id,
                households: MEMBERS,
                invited_period: 0,
            };
            Some((job.payee.as_bytes(), slice))
        })
        .expect("a county workplace employs a group");
    let member = OrganizationMember::slice_of(config.controlled_actor_id, household, slice, 0);
    let book = state.organization.as_mut().expect("the book");
    book.roster = book.roster.with_member(member).expect("the members join");
    register
        .clone()
        .with_organizer_resolved(
            &foundation.catalog,
            config,
            state,
            register.organizer_journal().expect("journal").clone(),
            foundation.graph.stable_resolver(),
        )
        .expect("the organizer binds with its members")
}

/// Commit one period under `choice`; return its receipts.
fn play(session: &mut Session, choice: OrganizerChoice) -> MaterialTickReceipts {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let mut command = fixture::opening_command(config, choice);
    command.expected_period = state.period;
    let commitment = babylon_practice_contract::admit_organizer(config, state, &command)
        .expect("the order is admitted");
    let prepared = session
        .prepare_advance_with_organizer(
            &fixture::actions(session, Some(&commitment)),
            Some(&commitment),
        )
        .expect("the period prepares");
    let receipts = material_world::decode_material_receipts(prepared.material().receipt_bytes())
        .expect("the period's receipts");
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    receipts
}

/// The hours the members gave to common land in the last period.
fn given(session: &Session) -> u64 {
    let journal = session.material().organizer_journal().expect("journal");
    journal.common_land_hours()
}

/// One field of Michigan's land.
fn michigan(session: &Session, name: &str) -> u64 {
    let graph = session.graph_session().graph();
    let whole = |value: f64| -> u64 { format!("{value:.0}").parse().expect("a whole number") };
    let read = |node, name: &str| whole(graph.node_attribute(node, name).expect("a land's field"));
    let land = graph
        .nodes(farmland::LAND)
        .iter()
        .copied()
        .find(|node| read(*node, farmland::CODE) == MICHIGAN)
        .expect("Michigan has farms");
    read(land, name)
}

/// The households of the organization's county.
fn county(session: &Session) -> BTreeSet<FinalDemandPrincipalId> {
    let principals = &session.material().state().final_demand_principals;
    let config = session.material().organizer_config().expect("organizer");
    let own = config
        .collection
        .as_ref()
        .expect("the campaign collects")
        .household_principal_id;
    let home = principals
        .iter()
        .find(|row| row.id.as_bytes() == own)
        .expect("the organizer's household")
        .location;
    let neighbors = principals.iter().filter(|row| row.location == home);
    neighbors.map(|row| row.id).collect()
}

#[test]
fn members_sent_to_common_land_feed_their_county_and_undo_wear_until_they_are_brought_back() {
    let foundation = bail::game_foundation("national-common-land");
    let register = with_members(&foundation);
    let mut session = fixture::controlled_session(foundation, register, None);
    let neighbors = county(&session);
    let to = |to| OrganizerChoice::SendMembers { to };
    play(&mut session, to(OrganizerMemberHours::CommonLand));
    let mut grown = 0;
    let mut fed = 0;
    let mut hours = given(&session);
    for _ in 0..3 {
        let receipts = play(&mut session, OrganizerChoice::Hold);
        // The engine reads the last period's hours, and the food of a rule's harvest is handed out at once.
        assert_eq!(michigan(&session, farmland::COMMON_HOURS), hours);
        println!(
            "gave {hours} hours: {} units of food, {} tons and {} acres of Michigan's",
            michigan(&session, farmland::COMMON_FOOD),
            michigan(&session, farmland::TONS_KEPT),
            michigan(&session, farmland::ACRES_KEPT),
        );
        assert!(receipts.common_harvests.iter().all(|row| neighbors.contains(&row.household)));
        fed += receipts.common_harvests.iter().map(|row| row.quantity).sum::<u64>();
        grown += michigan(&session, farmland::COMMON_FOOD);
        assert_eq!(michigan(&session, farmland::ACRES_KEPT) > 0, hours > 0);
        hours = given(&session);
    }
    assert!(grown > 0 && fed > 0, "grown {grown}, eaten {fed}");
    play(&mut session, to(OrganizerMemberHours::Workplaces));
    assert_eq!(given(&session), 0, "they are back at their workplaces");
    play(&mut session, OrganizerChoice::Hold);
    assert_eq!(michigan(&session, farmland::COMMON_HOURS), 0);
    assert_eq!(michigan(&session, farmland::ACRES_KEPT), 0);
}
