//! Common land on the real tick of the national game (ADR441): members who hold their jobs in the organization's
//! county are sent to it by the player's order, and the hours they give there grow food for the county's tables and
//! undo wear on the state's fields. Sent to a care program, they look after neighbors who go without care. The test brings the members in at once, which in play takes months of organizing.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{CircuitAccounting, FinalDemandPrincipalId};
use babylon_practice_contract::{
    MemberSlice, OrganizationMember, OrganizerChoice, OrganizerMemberHours,
};
use babylon_tick::farmland;
use babylon_tick::material_world::{self, GroupMemory, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeSet;

use super::city_pd_bail_tests as bail;
use super::city_pd_detention_tests as detention;
use super::city_pd_witness_tests::{self as fixture, Session};

/// The member households the test brings in.
const MEMBERS: u64 = 100;

/// Michigan, the state of the organization's county.
const MICHIGAN: u64 = 26;

/// Bring `MEMBERS` households of one group into the organization, at the first of the county's workplaces that
/// employs one, as if they had joined in the period just closed.
fn bring_members(session: &mut Session) {
    let config = session.material().organizer_config().expect("organizer");
    let period = session.material().completed_tick();
    let CircuitAccounting::Monetary(economy) = &session.material().state().accounting else {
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
                invited_period: period,
                apart: None,
            };
            Some((job.payee.as_bytes(), slice))
        })
        .expect("a county workplace employs a group");
    let actor = config.controlled_actor_id;
    detention::join(
        session,
        OrganizationMember::slice_of(actor, household, slice, period),
    );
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
    let mut session = foundation.into_session().expect("a typed session");
    play(&mut session, OrganizerChoice::Hold);
    bring_members(&mut session);
    let neighbors = county(&session);
    let to = |to| OrganizerChoice::SendMembers { to };
    play(&mut session, to(OrganizerMemberHours::CommonLand));
    let hours = given(&session);
    assert_eq!(
        hours,
        20 * MEMBERS,
        "a gardener's hours from each household"
    );
    // Brought back, they give nothing more. What they gave stands on the land for the next period's rule.
    play(&mut session, to(OrganizerMemberHours::Workplaces));
    assert_eq!(given(&session), 0);
    assert_eq!(michigan(&session, farmland::COMMON_HOURS), hours);
    assert_eq!(michigan(&session, farmland::ACRES_KEPT), 0);
    // The rule undoes wear and grows food, and the food is on the county's tables in the same period.
    let receipts = play(&mut session, OrganizerChoice::Hold);
    let [acres, tons, food] = [
        farmland::ACRES_KEPT,
        farmland::TONS_KEPT,
        farmland::COMMON_FOOD,
    ]
    .map(|name| michigan(&session, name));
    let harvest = &receipts.common_harvests;
    println!("{hours} hours keep {acres} acres whole, {tons} tons of soil, and grow {food} units");
    assert!(acres > 0 && tons > 0 && food > 0);
    assert_eq!(harvest.iter().map(|row| row.quantity).sum::<u64>(), food);
    assert_eq!(harvest.iter().map(|row| row.hours).sum::<u64>(), hours);
    assert!(harvest.iter().all(|row| neighbors.contains(&row.household)));
    // Nobody tended the land in the period after that.
    let receipts = play(&mut session, OrganizerChoice::Hold);
    assert_eq!(receipts.common_harvests, []);
    assert_eq!(michigan(&session, farmland::ACRES_KEPT), 0);
}

/// The people whom the movement's programs have kept in the last year, over every group.
fn kept(session: &Session) -> u64 {
    let memory = session.material().class_hours().expect("the class layer");
    let nations = memory.nations.values().flatten();
    let groups = memory.groups.values().chain(nations);
    groups.map(GroupMemory::kept_in_a_year).sum()
}

#[test]
fn members_who_look_after_people_prove_the_movement_to_those_whose_whole_need_they_cover() {
    let foundation = bail::game_foundation("national-care-program");
    let mut session = foundation.into_session().expect("a typed session");
    play(&mut session, OrganizerChoice::Hold);
    bring_members(&mut session);
    let neighbors = county(&session);
    let to = |to| OrganizerChoice::SendMembers { to };
    play(&mut session, to(OrganizerMemberHours::Care));
    let journal = session.material().organizer_journal().expect("journal");
    let hours = journal.care_hours();
    assert_eq!(hours, 20 * MEMBERS, "the hours of each household");
    assert_eq!(kept(&session), 0, "care comes one period after its hours");
    let receipts = play(&mut session, to(OrganizerMemberHours::Workplaces));
    let care = &receipts.common_harvests;
    let given: u64 = care.iter().map(|row| row.quantity).sum();
    let people = kept(&session);
    println!("{hours} hours are {given} units of care, and carry {people} people");
    assert!(given > 0 && people > 0);
    assert!(care.iter().all(|row| neighbors.contains(&row.household)));
    assert!(care.iter().map(|row| row.hours).sum::<u64>() <= hours);
    // What it proved stays a while after the last hour.
    let receipts = play(&mut session, OrganizerChoice::Hold);
    assert_eq!(receipts.common_harvests, []);
    assert_eq!(kept(&session), people);
}
