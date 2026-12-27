//! The organization's locals in the game's own country (ADR423): founded where three of its members work, counted with
//! them, and ended when they have gone.
use babylon_graph::stable_state::{self, StableGraphState};
use babylon_material_circuit::CircuitAccounting;
use babylon_practice_contract::{
    BenefitKind, MemberSlice, MembershipBenefit, OrganizationBrought, OrganizationMember,
    OrganizationMemberId, OrganizerStrikeTerms,
};
use babylon_tick::roster_graph;

use super::city_pd_bail_tests as bail;
use super::city_pd_detention_tests as detention;
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;

/// What the graph holds of the organization's locals.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Local {
    name: String,
    holder: String,
    workplace: String,
    members: u64,
}

fn graph(session: &Session) -> StableGraphState {
    stable_state::encode_stable_graph_state(
        session.graph_session().graph(),
        session.graph_session().stable_resolver(),
    )
    .expect("the graph encodes")
}

fn count(state: &StableGraphState, node: &str, field: &str) -> Option<u64> {
    state
        .rows()
        .node_f64()
        .iter()
        .find(|(owner, name, _)| owner == node && name == field)
        .and_then(|(_, _, bits)| babylon_tick::company_graph::whole_number(f64::from_bits(*bits)))
}

fn locals(session: &Session) -> Vec<Local> {
    let state = graph(session);
    let tie = |kind: &'static str| {
        state
            .rows()
            .edges()
            .iter()
            .filter(move |(edge, ..)| edge == kind)
            .map(|(_, from, to, _)| (from.clone(), to.clone()))
    };
    tie(roster_graph::HOLDS)
        .map(|(holder, name)| {
            let (_, workplace) = tie(roster_graph::ORGANIZES)
                .find(|(local, _)| *local == name)
                .expect("a local organizes a workplace");
            Local {
                members: count(&state, &name, roster_graph::MEMBERS).expect("a local is counted"),
                name,
                holder,
                workplace,
            }
        })
        .collect()
}

/// Two workplaces of the county besides the organization's own, each with a household group that works there and is
/// on no roster.
fn two_workplaces(session: &Session) -> [(OrganizerStrikeTerms, [u8; 32]); 2] {
    let CircuitAccounting::Monetary(economy) = &session.material().state().accounting else {
        panic!("the national campaign keeps money");
    };
    let config = session.material().organizer_config().expect("organizer");
    let book = session
        .material()
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("a book");
    let mut found = config.county_workplaces.iter().filter_map(|row| {
        economy
            .employment
            .iter()
            .filter(|terms| {
                terms.site_id.as_bytes() == row.workplace.site_id
                    && terms.unit_id.as_bytes() == row.workplace.unit_id
            })
            .map(|terms| terms.payee.as_bytes())
            .find(|household| {
                book.roster
                    .members()
                    .all(|member| member.household != *household)
            })
            .map(|household| (row.workplace, household))
    });
    let mut next = || found.next().expect("the county has workplaces to organize");
    [next(), next()]
}

fn join(
    session: &mut Session,
    (workplace, household): (OrganizerStrikeTerms, [u8; 32]),
    households: u64,
) -> OrganizationMemberId {
    let mut joined = None;
    detention::restore_with_book(session, |organization, period, book| {
        let member = OrganizationMember::slice_of(
            organization,
            household,
            MemberSlice {
                site_id: workplace.site_id,
                unit_id: workplace.unit_id,
                households,
                invited_period: period,
                apart: None,
            },
            period,
        );
        // Once wages are paid a slice with no benefit can leave over dues before we exercise the local.
        // Give each joining household a recent $10,000 strike payment in this fixture (ADR348).
        book.brought.push(OrganizationBrought {
            member: member.id,
            benefit: MembershipBenefit {
                source_receipt: member.id.to_bytes(),
                period,
                kind: BenefitKind::StrikePay,
                money_micros: i128::from(households) * 10_000_000_000,
            },
        });
        book.brought
            .sort_by_key(|row| (row.member, row.benefit.period, row.benefit.source_receipt));
        // A member's workplace contacts can already have invited this exact slice.
        // Its manual admission consumes that invitation, leaving other invitations intact.
        book.pending_invitations
            .retain(|invitation| invitation.member_id(organization) != member.id);
        joined = Some(member.id);
        book.roster = book.roster.with_member(member).expect("the slice joins");
    });
    joined.expect("the slice joined")
}

fn check_first_measurement(session: &mut Session, workplace: OrganizerStrikeTerms) {
    // A local founded at the close has no hours yet. At the next close its own
    // work must stay with that workplace even when City PD spent nothing there.
    assert_eq!(detention::contradictions_of(session).locals, []);
    let contacts = &session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entry| entry.meeting.as_ref())
        .expect("the founding meeting")
        .member_contacts;
    let given = contacts
        .iter()
        .filter(|row| row.workplace == workplace)
        .map(|row| row.hours_given().expect("the contact hours fit"))
        .sum::<u64>();
    assert!(
        given > 0,
        "the members made contacts at the first workplace"
    );
    detention::advance_ordering(session, None);
    let page = detention::contradictions_of(session);
    let [part] = page.locals.as_slice() else {
        panic!(
            "the local gave {given} hours but the page lists {:?}",
            page.locals
        );
    };
    assert_eq!(part.workplace, workplace);
    assert_eq!((part.member_hours, part.police_hours), (given, 0));

    let next = |session: &Session| {
        *session
            .prepare_advance_with_organizer(&fixture::actions(session, None), None)
            .expect("the turn after the measurement prepares")
            .identity()
    };
    let uninterrupted = next(session);
    detention::restore_with_book(session, |_, _, _| {});
    assert_eq!(next(session), uninterrupted, "the measured local replays");
    assert_eq!(
        detention::contradictions_of(session).locals,
        page.locals,
        "restoring the checkpoint retained the measured zero"
    );
}

#[test]
fn a_local_stands_where_three_members_work_grows_with_them_and_ends_when_they_leave() {
    let foundation = bail::game_foundation("national-organization-locals");
    let register = foundation.register.clone();
    let mut session = fixture::controlled_session(foundation, register, None);
    detention::advance_ordering(&mut session, None);
    assert_eq!(locals(&session), [], "nobody has organized a workplace yet");

    let [first, second] = two_workplaces(&session);
    let slice = join(&mut session, first, 3);
    let other = join(&mut session, second, 2);
    detention::advance_ordering(&mut session, None);
    let founded = locals(&session);
    let [local] = founded.as_slice() else {
        panic!("one local, since two members are none: {founded:?}");
    };
    assert_eq!(
        (local.members, local.holder.as_str()),
        (3, roster_graph::COLLECTIVE)
    );
    let roster = |session: &Session| {
        count(
            &graph(session),
            roster_graph::COLLECTIVE,
            roster_graph::MEMBERS,
        )
        .expect("the organization is counted")
    };
    let all = roster(&session);
    assert!(
        all >= 5,
        "the organizer's own and the five who joined: {all}"
    );

    check_first_measurement(&mut session, first.0);

    // Two more join there. The local that stands counts them, and no second one is founded.
    let book = session
        .material()
        .organizer_state()
        .and_then(|state| state.organization.as_ref())
        .expect("a book");
    for member in [slice, other] {
        assert!(
            book.roster.member(member).is_some(),
            "the paid slice stayed"
        );
    }
    let more = join(&mut session, first, 2);
    detention::advance_ordering(&mut session, None);
    assert_eq!(
        locals(&session),
        [Local {
            members: 5,
            ..local.clone()
        }]
    );

    for member in [slice, more] {
        detention::restore_with_book(&mut session, |_, _, book| {
            book.roster = book
                .roster
                .without_member(member)
                .expect("the slice leaves");
            book.brought.retain(|row| row.member != member);
        });
    }
    detention::advance_ordering(&mut session, None);
    assert_eq!(locals(&session), [], "the local ended with its members");
    assert_eq!(detention::contradictions_of(&session).locals, []);
    assert_eq!(roster(&session), all - 3);

    // Members who come back found a new local; the name of the one that ended is never used again.
    join(&mut session, first, 3);
    detention::advance_ordering(&mut session, None);
    let again = locals(&session);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].workplace, local.workplace);
    assert_ne!(again[0].name, local.name);
    assert_eq!(detention::contradictions_of(&session).locals, []);
}

/// The organizations in one coalition, by name; empty where none stands.
fn coalition(session: &Session) -> Vec<String> {
    graph(session)
        .rows()
        .hyperedges()
        .iter()
        .find(|(_, kind, _)| kind == roster_graph::COALITION)
        .map(|(_, _, members)| members.clone())
        .unwrap_or_default()
}

/// The organization and its standing partners whose agreements hold in the state's period, by name; empty where
/// none does.
fn agreed(session: &Session) -> Vec<String> {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("organizer");
    let mut allies: Vec<String> = [
        (&config.workplace_partner, roster_graph::WORKPLACE_COMMITTEE),
        (&config.neighborhood_partner, roster_graph::NEIGHBORHOOD),
    ]
    .into_iter()
    .filter(|(partner, _)| state.in_agreement(partner.actor_id, state.period))
    .map(|(_, name)| name.to_owned())
    .collect();
    if !allies.is_empty() {
        allies.push(roster_graph::COLLECTIVE.to_owned());
        allies.sort_unstable();
    }
    allies
}

#[test]
fn the_coalition_lasts_as_long_as_its_agreements() {
    let foundation = bail::game_foundation("national-organization-coalition");
    let register = foundation.register.clone();
    let mut session = fixture::controlled_session(foundation, register, None);
    assert_eq!(
        agreed(&session).len(),
        3,
        "the campaign opens with both partners in agreement"
    );
    for period in 1..=3 {
        let opened = agreed(&session);
        detention::advance_ordering(&mut session, None);
        assert_eq!(coalition(&session), opened, "period {period}");
    }
    assert_eq!(
        coalition(&session).len(),
        2,
        "nobody met the workplace committee, and that agreement lapsed"
    );
}
