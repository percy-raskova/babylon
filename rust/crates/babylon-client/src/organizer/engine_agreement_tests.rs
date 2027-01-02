//! The screen says what the engine rules. For the real game's organizer, and for each act a card can offer, the hours
//! on the card and the reason it gives for not being open are the ones the engine's own preview answers with.
//!
//! The two are written twice: the engine reads the campaign's terms and state, the screen reads the view the player
//! sees. Each state here is one the engine admits, so the view is the game's own and nothing in it is made up.
use super::{
    ChoiceAvailability, ObserverSession, OrganizerChoice, OrganizerClient, OrganizerInquiry,
    OrganizerRefusal,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::{
    self as contract, MemberSlice, OrganizationContract, OrganizationMember, OrganizerAllocation,
    OrganizerCommand, OrganizerConfig, OrganizerLandlord, OrganizerMeetingOrder,
    OrganizerMeetingReceipt, OrganizerMemberHours, OrganizerPauseReason, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerPrisonHours, OrganizerPrisonWork, OrganizerState,
    OrganizerStrikeCall, OrganizerStrikeTerms, TreeKind,
};
use std::collections::BTreeSet;
use uuid::Uuid;

/// The real game's organizer as a campaign opens.
fn opening() -> (OrganizerConfig, OrganizerState) {
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(530)),
    )
    .expect("the national game");
    let config = catalog.organizer_config().expect("its organizer").clone();
    let state = contract::initial_organizer_state(&config).expect("the opening state");
    (config, state)
}

/// The same organizer in a campaign that plays no doctrine, where agitation and the strike are open from the start.
fn without_doctrine((mut config, mut state): (OrganizerConfig, OrganizerState)) -> Position {
    config.doctrine = None;
    state.doctrine = None;
    (config, state)
}

type Position = (OrganizerConfig, OrganizerState);

const STRANGER: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0xee; 32],
    unit_id: [0xee; 32],
};

/// The acts whose terms the view holds, for each thing in the county that a card can name and for a stranger.
fn acts(config: &OrganizerConfig) -> Vec<OrganizerChoice> {
    let mut acts = vec![
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
        OrganizerChoice::Reinforce,
        OrganizerChoice::Hold,
        OrganizerChoice::PauseStanding,
        OrganizerChoice::ResumeStanding,
        OrganizerChoice::WithdrawStrike,
    ];
    let elsewhere: Vec<_> = config
        .county_workplaces
        .iter()
        .map(|row| row.workplace)
        .take(2)
        .chain([STRANGER])
        .collect();
    for workplace in &elsewhere {
        acts.push(OrganizerChoice::OrganizeAt {
            workplace: *workplace,
        });
        acts.push(OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(
            *workplace,
        )));
    }
    for asked_steps in [1, 4, 8] {
        for workplace in std::iter::once(None).chain(elsewhere.iter().copied().map(Some)) {
            acts.push(OrganizerChoice::CallStrike {
                asked_steps,
                workplace,
            });
        }
    }
    for workplace in elsewhere.iter().copied().chain(config.strike) {
        acts.push(OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Strike(workplace),
        });
    }
    if let Some(terms) = &config.agitation {
        for site in [terms.workplace_cell, terms.neighbourhood_cell] {
            acts.push(OrganizerChoice::Agitate { site });
        }
    }
    for node in contract::doctrine_tree_catalog().nodes() {
        acts.push(OrganizerChoice::DeclareDoctrine {
            node: node.id.identity(TreeKind::Doctrine),
        });
    }
    acts.push(OrganizerChoice::DeclareDoctrine { node: [0xee; 32] });
    let landlords = config.county_landlords.iter().map(|row| row.landlord);
    for landlord in landlords.chain([u64::MAX]) {
        acts.push(OrganizerChoice::MeetTenants { landlord });
        acts.push(OrganizerChoice::CallRentStrike { landlord });
        acts.push(OrganizerChoice::EndRentStrike { landlord });
        acts.push(OrganizerChoice::StandAtDoors { at: landlord });
    }
    let lender = config.county_lender.as_ref().map(|row| row.lender);
    for lender in lender.into_iter().chain([u64::MAX]) {
        acts.push(OrganizerChoice::MeetOwners { lender });
        acts.push(OrganizerChoice::StandAtDoors { at: lender });
    }
    acts.push(OrganizerChoice::TakeIn);
    acts.push(OrganizerChoice::SendToPrison { work: None });
    for to in [OrganizerPrisonHours::Study, OrganizerPrisonHours::Families] {
        acts.push(OrganizerChoice::SendToPrison {
            work: Some(OrganizerPrisonWork { prison: 1, to }),
        });
    }
    acts
}

/// Whether this test compares an act, by name, so that an act added to the game has to say it here. The others are
/// ruled from pages the view does not hold, and their own tests hold them.
const fn compared(choice: OrganizerChoice) -> bool {
    match choice {
        OrganizerChoice::Inquiry(_)
        | OrganizerChoice::Reinforce
        | OrganizerChoice::Hold
        | OrganizerChoice::PauseStanding
        | OrganizerChoice::ResumeStanding
        | OrganizerChoice::CallStrike { .. }
        | OrganizerChoice::WithdrawStrike
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::Agitate { .. }
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::CallRentStrike { .. }
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Strike(_),
        }
        | OrganizerChoice::SendToPrison { .. } => true,
        // The material world prices the first three. The hearing's date and the county's sessions rule the next
        // two; the county government's page the campaign's acts; and the hand that was dealt, the last.
        OrganizerChoice::Collect
        | OrganizerChoice::LocalAid
        | OrganizerChoice::RemoteAid
        | OrganizerChoice::InviteToHearing(_)
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::MoveBill { .. }
        | OrganizerChoice::Engage(_) => false,
    }
}

/// What a card or the engine says of an act: the hours it takes, the hours there are, and why not, if it may not.
#[derive(Debug, PartialEq, Eq)]
struct Ruling {
    hours: u64,
    available: u64,
    refusal: Option<OrganizerRefusal>,
}

fn engine((config, state): &Position, choice: OrganizerChoice) -> Ruling {
    let command = OrganizerCommand {
        campaign_id: config.campaign_id,
        actor_id: config.controlled_actor_id,
        authority_id: config.input_authority_id,
        expected_period: state.period,
        content_digest: config.content_digest,
        resource_digest: contract::organizer_resource_digest().expect("the resource contract"),
        nonce: [1; 16],
        choice,
        allocation: OrganizerAllocation::None,
        meeting: OrganizerMeetingOrder::default(),
    };
    let preview =
        contract::preview_organizer(config, state, &command).expect("an admitted position");
    Ruling {
        hours: preview.required_hours,
        available: preview.available_hours,
        refusal: preview.refusal,
    }
}

/// The screen's side: the client holds the view of the position and nothing else.
fn screen(client: &OrganizerClient, session: &ObserverSession, choice: OrganizerChoice) -> Ruling {
    let view = client.view.as_ref().expect("the view");
    let card = super::practice(client, view, session, choice);
    Ruling {
        hours: card.hours.unwrap_or(0),
        available: card.available_hours,
        refusal: match card.availability {
            ChoiceAvailability::Reviewable => None,
            ChoiceAvailability::Refused(refusal) => Some(refusal),
            other => panic!("{choice:?} is {other:?} on a live board"),
        },
    }
}

/// Whether the campaign has the act at all. Of one that it doesn't have, only the reason is shown.
const fn offered(refusal: Option<OrganizerRefusal>) -> bool {
    !matches!(
        refusal,
        Some(OrganizerRefusal::DoctrineUnavailable | OrganizerRefusal::DoctrineNotOpen)
    )
}

/// Every act where the two sides differ at `position`, and the reasons the engine gave across them all.
fn differences(position: &Position) -> (Vec<String>, BTreeSet<String>) {
    let (config, state) = position;
    let mut journal = OrganizerPeriodJournal::empty();
    journal.periods = (1..=state.period).map(quiet).collect();
    let view = match contract::organizer_view(config, state, &journal, config.controlled_actor_id) {
        Ok(view) => view,
        Err(error) => {
            return (
                vec![format!("the engine doesn't admit it: {error:?}")],
                BTreeSet::new(),
            )
        }
    };
    let (_, mut session) = crate::organizer::tests::ready();
    session.ready(state.period, None);
    assert!(session.installed(&session.context()));
    let client = OrganizerClient {
        campaign: Some(*session.campaign.as_uuid()),
        view: Some(view),
        ..OrganizerClient::default()
    };
    let mut met = BTreeSet::new();
    let mut found = Vec::new();
    for choice in acts(config) {
        assert!(compared(choice), "{choice:?}");
        let (told, ruled) = (screen(&client, &session, choice), engine(position, choice));
        met.insert(format!("{:?}", ruled.refusal));
        if told.refusal != ruled.refusal || (offered(ruled.refusal) && told != ruled) {
            found.push(format!(
                "{choice:?}: the card says {told:?}, the engine {ruled:?}"
            ));
        }
    }
    (found, met)
}

/// A landlord of the county with homes in the committee and homes on strike.
fn landlord(landlord: u64, organized: u64, striking: u64) -> OrganizerLandlord {
    OrganizerLandlord {
        landlord,
        homes: 48,
        let_homes: 45,
        behind: 0,
        filed: 0,
        ordered: 0,
        evicted: 0,
        organized,
        striking,
        strike_periods: u64::from(striking > 0),
        strike_end: None,
        sitting_rent_micros: 780_000_000,
        asking_rent_micros: 780_000_000,
        mortgage_due_micros: 0,
        withheld_micros: 0,
        receiver: false,
        homes_to_win: None,
        stopped: 0,
        closed_to_a_record: 0,
    }
}

/// A period in which nobody acted and the organization's meeting had nothing before it.
fn quiet(period: u64) -> OrganizerPeriodJournalEntries {
    OrganizerPeriodJournalEntries {
        meeting: Some(OrganizerMeetingReceipt {
            full_time: vec![],
            learners: vec![],
            members_give: vec![],
            hours_left_over: 0,
            receipt_id: [1; 32],
            period,
            decision_digest: [2; 32],
            first_ordinal: 0,
            choices: vec![],
            hours_spent: 0,
            time_use: vec![],
            leads: vec![],
            split_pressures: vec![],
            membership: vec![],
            invitations: vec![],
            assigned_work: vec![],
            acts: vec![],
            detentions: vec![],
            member_contacts: vec![],
        }),
        ..OrganizerPeriodJournalEntries::new(period)
    }
}

/// The game without its doctrine a period on, changed by `change`.
fn later(
    (config, state): &Position,
    change: impl FnOnce(&mut OrganizerConfig, &mut OrganizerState),
) -> Position {
    let (mut config, mut state) = (config.clone(), state.clone());
    state.period = 1;
    change(&mut config, &mut state);
    (config, state)
}

/// Agitate `times` over in our workplace's hex.
fn agitate(config: &OrganizerConfig, state: &mut OrganizerState, times: usize) {
    let terms = config.agitation.as_ref().expect("agitation");
    let mandate = config.collection.as_ref().expect("a mandate");
    let hex = terms.workplace_cell.try_into().expect("a hex");
    let book = state.agitation.as_mut().expect("a book");
    for _ in 0..times {
        book.agitate(hex, mandate.social_class_target);
    }
}

/// A household that works at `place` joins.
fn member_at(config: &OrganizerConfig, state: &mut OrganizerState, place: OrganizerStrikeTerms) {
    let slice = MemberSlice {
        site_id: place.site_id,
        unit_id: place.unit_id,
        households: 1,
        invited_period: 1,
        apart: None,
    };
    let member =
        OrganizationMember::slice_of(config.controlled_actor_id, [0x5e; 32], slice, state.period);
    let book = state.organization.as_mut().expect("a book");
    book.roster = book.roster.with_member(member).expect("they join");
}

/// The contract a strike won at `place`, holding in the next period.
fn won(place: OrganizerStrikeTerms) -> OrganizationContract {
    OrganizationContract::won(place.site_id, place.unit_id, 1, 1_000_000).expect("a contract")
}

/// The positions of a strike, each with a name.
fn strike_positions(open: &Position) -> Vec<(&'static str, Position)> {
    let own = open.0.strike.expect("the game offers a call");
    let elsewhere = open.0.county_workplaces[0].workplace;
    let called = |workplace| {
        later(open, |_, state| {
            state.strike_call = Some(OrganizerStrikeCall {
                asked_steps: 2,
                called_period: 1,
                workplace,
                line: None,
            });
        })
    };
    let ready = |members: Vec<_>, contracts: Vec<_>| {
        later(open, |config, state| {
            agitate(config, state, 9);
            let book = state.organization.as_mut().expect("a book");
            book.whole_member_workplaces = members;
            book.contracts = contracts;
        })
    };
    vec![
        (
            "one agitation",
            later(open, |config, state| agitate(config, state, 1)),
        ),
        ("much agitation", ready(vec![], vec![])),
        (
            "members at another workplace",
            ready(vec![elsewhere], vec![]),
        ),
        ("a contract at ours", ready(vec![], vec![won(own)])),
        (
            "a contract at another workplace",
            ready(vec![elsewhere], vec![won(elsewhere)]),
        ),
        ("a call stands", called(None)),
        ("a call stands elsewhere", called(Some(elsewhere))),
        ("a strike at ours, and members elsewhere", {
            let (config, mut state) = called(None);
            member_at(&config, &mut state, elsewhere);
            (config, state)
        }),
        ("members sent to the strike", {
            let (config, mut state) = called(None);
            member_at(&config, &mut state, elsewhere);
            state.members_at_strike = Some(own);
            (config, state)
        }),
        ("a strike at both", {
            let (mut config, mut state) = called(Some(elsewhere));
            // The game's hearing is held in this turn, with a record of its own: here it comes later.
            if let Some(hearing) = &mut config.hearing {
                hearing.period += 9;
                hearing.review_period += 9;
            }
            state.period += 1;
            let period = state.period;
            state.put_call(OrganizerStrikeCall {
                asked_steps: 1,
                called_period: period,
                workplace: None,
                line: None,
            });
            (config, state)
        }),
    ]
}

/// The real game a period on, holding the first node that is open.
fn line_held((config, state): &Position) -> Position {
    let lines = config.doctrine.expect("the game plays the tree").lines;
    let tree = contract::doctrine_tree_catalog();
    let node = tree
        .nodes()
        .find(|node| node.requires.is_empty() && lines.opens(&node.id))
        .expect("a node to begin with");
    let book = serde_json::json!({ "adoptions": [{ "node": node.id, "adopted_period": 1 }] });
    let mut state = state.clone();
    state.period = 1;
    state.doctrine = Some(serde_json::from_value(book).expect("a book"));
    (config.clone(), state)
}

/// Every position a player can stand in that the comparison takes, each with a name.
fn positions() -> Vec<(&'static str, Position)> {
    let real = opening();
    let open = without_doctrine(real.clone());
    let mut positions = strike_positions(&open);
    positions.extend(vec![
        ("a line held", line_held(&real)),
        ("the opening", real),
        (
            "tenants organized at one landlord, on strike at the next",
            later(&open, |config, state| {
                let one = config.county_landlords.iter().filter(|row| !row.many);
                state.landlords = one
                    .take(2)
                    .zip([0, 12])
                    .map(|(row, striking)| landlord(row.landlord, 12, striking))
                    .collect();
            }),
        ),
        (
            "the routine is paused",
            later(&open, |_, state| {
                state.standing.authorized = false;
                state.standing.paused_reason = Some(OrganizerPauseReason::Explicit);
            }),
        ),
        (
            "few hours promised",
            later(&open, |config, _| {
                let us = config.controlled_actor_id;
                let promises = config
                    .participants
                    .iter_mut()
                    .flat_map(|participant| &mut participant.commitments);
                for promise in promises.filter(|promise| promise.actor_id == us) {
                    promise.hours = 1;
                }
            }),
        ),
        (
            "a campaign with none of the later parts",
            later(&open, |config, state| {
                config.county_landlords.clear();
                config.county_workplaces.clear();
                config.agitation = None;
                state.agitation = None;
            }),
        ),
        ("no doctrine", open),
    ]);
    positions
}

#[test]
fn a_card_gives_the_hours_and_the_reasons_that_the_engine_gives() {
    let mut met = BTreeSet::new();
    let mut found = Vec::new();
    for (name, position) in positions() {
        let (differs, reasons) = differences(&position);
        met.extend(reasons);
        found.extend(differs.into_iter().map(|line| format!("{name}: {line}")));
    }
    assert!(
        found.is_empty(),
        "{} differ:\n{}",
        found.len(),
        found.join("\n")
    );
    // The positions keep meeting these answers of the engine, so the comparison doesn't go hollow.
    let expected: BTreeSet<String> = [
        None,
        Some(OrganizerRefusal::DoctrineAlreadyHeld),
        Some(OrganizerRefusal::DoctrineExcluded),
        Some(OrganizerRefusal::DoctrineLineMissing),
        Some(OrganizerRefusal::DoctrineNotOpen),
        Some(OrganizerRefusal::DoctrineRequirementMissing),
        Some(OrganizerRefusal::DoctrineUnavailable),
        Some(OrganizerRefusal::InsufficientCommittedTime),
        Some(OrganizerRefusal::InvalidCommand),
        Some(OrganizerRefusal::NoDoorsToHold),
        Some(OrganizerRefusal::NoMemberToName),
        Some(OrganizerRefusal::NoOrganizedTenants),
        Some(OrganizerRefusal::NoRentStrike),
        Some(OrganizerRefusal::NoStrikeCalled),
        Some(OrganizerRefusal::NobodyBehind),
        Some(OrganizerRefusal::NobodyToTakeIn),
        Some(OrganizerRefusal::NotACountyLandlord),
        Some(OrganizerRefusal::NotACountyWorkplace),
        Some(OrganizerRefusal::OrganizeAtUnavailable),
        Some(OrganizerRefusal::ReadinessShort),
        Some(OrganizerRefusal::RentStrikeStands),
        Some(OrganizerRefusal::StandingWorkAlreadyActive),
        Some(OrganizerRefusal::StrikeAlreadyCalled),
        Some(OrganizerRefusal::StrikeUnderContract),
        Some(OrganizerRefusal::StrikeWorkplaceWithoutMembers),
        Some(OrganizerRefusal::TenantsUnavailable),
    ]
    .iter()
    .map(|refusal| format!("{refusal:?}"))
    .collect();
    assert_eq!(met, expected);
}
