//! The game holds the Wayne County Commission (ADR364; elections and government design, F.3 step
//! 4): the campaign captures `[county_government]` as terms its session holds beside the register,
//! never in its bytes, and a stored foundation reopens holding the same terms. The game's organizer
//! carries the county's election terms derived from them, so the player can campaign. The shipped
//! world has no such table and holds none.
//!
//! The game's own opening is read in memory; no database takes part.
//!
//! `cargo test -p babylon-persistence --test national_county_government`
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog, EconomicCatalogInput};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::material_runtime::MaterialRuntimeFoundation;
use babylon_practice_contract::{
    LawJurisdiction, OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerConfig,
    OrganizerElectionBook, OrganizerElectionTerms, OrganizerMeetingOrder, OrganizerOutcome,
    OrganizerProgramme, OrganizerRate, OrganizerRefusal, OrganizerState, PartyLine, Road,
    MICHIGAN_COUNTY_FILING_FEE_MICROS,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

fn foundation(input: EconomicCatalogInput) -> MaterialRuntimeFoundation {
    CapturedEconomicCatalog::capture_national_campaign(
        input,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1217_c0de)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("national-county-government").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the foundation")
}

#[test]
fn the_game_holds_the_wayne_county_commission_beside_its_register() {
    let foundation = foundation(economic_catalog::national_game_catalog_input());
    let terms = foundation
        .county_government()
        .cloned()
        .expect("the game captures the Commission");
    assert_eq!(terms.county, *b"26163");
    assert_eq!(
        terms.terms,
        babylon_practice_contract::wayne_county_commission_terms()
    );
    let cycle = terms
        .calendar
        .cycle(2028)
        .expect("the election of 2028 is in the game");
    assert_eq!((cycle.count, cycle.seated), (51, 53));
    let county = foundation
        .initial_register()
        .county_review()
        .expect("the game opens with the county's section");
    assert_ne!(terms.incumbents, 0);
    assert_ne!(
        terms.incumbents,
        county.config().actor_id,
        "the incumbents are an organization, not the county administration"
    );
    assert_eq!(
        county.state().government,
        None,
        "the opening keeps no government: the Commission stands as it opened"
    );
    let opening = terms.opening_body().expect("the Commission opens");
    assert_eq!(opening.jurisdiction, LawJurisdiction::Place(*b"26163"));
    assert_eq!(opening.held_by(), Ok(Some(terms.incumbents)));
    // The opening body opens on its lines (design B.9.1, F.3 step 13), and the fee the incumbents'
    // filing names is the captured one (MCL 46.411).
    assert_eq!(
        terms.filing_fee_micros,
        babylon_practice_contract::MICHIGAN_COUNTY_FILING_FEE_MICROS
    );
    assert!(terms.parties.is_some(), "the game captures the parties");
    assert_eq!(
        opening.seats_on_line(babylon_practice_contract::PartyLine::LargerParty),
        14
    );
    assert_eq!(
        opening.seats[8].line,
        Some(babylon_practice_contract::PartyLine::SmallerParty),
        "district 9 opens on the smaller party's line"
    );

    let bytes = foundation
        .export_canonical_bytes()
        .expect("the foundation exports");
    let reopened = MaterialRuntimeFoundation::decode(&bytes, foundation.digest())
        .expect("the stored foundation reopens");
    assert_eq!(reopened.county_government(), Some(&terms));
    let session = reopened.into_session().expect("the session opens");
    assert_eq!(
        session.county_government(),
        Some(&terms),
        "the session holds the Commission its campaign captured"
    );
}

/// The organizer's command of `choice` in the state's period.
fn command(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> OrganizerCommand {
    OrganizerCommand {
        meeting: OrganizerMeetingOrder::default(),
        allocation: OrganizerAllocation::None,
        campaign_id: config.campaign_id,
        actor_id: config.controlled_actor_id,
        authority_id: config.input_authority_id,
        expected_period: state.period,
        content_digest: config.content_digest,
        resource_digest: babylon_practice_contract::organizer_resource_digest()
            .expect("the organizer resource set has a digest"),
        nonce: [1; 16],
        choice,
    }
}

const fn declare() -> OrganizerChoice {
    OrganizerChoice::DeclareCampaign {
        programme: OrganizerProgramme {
            county_pay_floor: Some(OrganizerRate {
                hourly_micros: 20_000_000,
            }),
            order_when_short: None,
            private_pay_floor: None,
            street_policing: None,
            county_relief: None,
        },
    }
}

/// ADR364 R8, design F.3 rows 3 and 12: the game's organizer carries the county's election terms,
/// derived when the campaign is captured from the Commission's terms the session holds, the
/// neighbourhood's district and hex (`[organizer.agitation]`) and the game's last period. It opens
/// with an empty election book and may declare a campaign at once; the stored foundation reopens
/// with the same terms.
#[test]
fn the_games_organizer_campaigns_for_the_commission_it_captures() {
    let foundation = foundation(economic_catalog::national_game_catalog_input());
    let terms = foundation
        .county_government()
        .cloned()
        .expect("the game captures the Commission");
    let register = foundation.initial_register();
    let config = register
        .organizer_config()
        .expect("the game captures an organizer");
    let neighbourhood = config
        .agitation
        .as_ref()
        .expect("the game's organizer agitates")
        .neighbourhood_cell;
    let election = config
        .election
        .as_ref()
        .expect("the game's organizer carries the county's election terms");
    assert_eq!(
        election.home_seat, 1,
        "the neighbourhood votes in district 1"
    );
    assert_eq!(
        *election,
        OrganizerElectionTerms::of_county(
            &terms,
            election.home_seat,
            neighbourhood,
            terms.filing_fee_micros,
            economic_catalog::NATIONAL_GAME_FINAL_PERIOD,
        )
        .expect("the county's election terms")
    );
    assert_eq!(
        election
            .cycles
            .iter()
            .map(|cycle| cycle.count)
            .collect::<Vec<_>>(),
        vec![51, 103, 155, 207, 259],
        "every general count of the game's 260 periods"
    );
    assert_eq!(
        terms.opening_body().expect("the Commission opens").seats
            [usize::from(election.home_seat - 1)]
        .line,
        Some(PartyLine::LargerParty),
        "the home district opens on the larger party's line (design B.9.1)"
    );
    let state = register
        .organizer_state()
        .expect("the game captures the organizer's state");
    assert_eq!(state.election, Some(OrganizerElectionBook::default()));
    babylon_practice_contract::admit_organizer(config, state, &command(config, state, declare()))
        .expect("the player may declare a campaign as the game opens");

    let bytes = foundation
        .export_canonical_bytes()
        .expect("the foundation exports");
    let reopened = MaterialRuntimeFoundation::decode(&bytes, foundation.digest())
        .expect("the stored foundation reopens");
    assert_eq!(reopened.initial_register().organizer_config(), Some(config));
}

/// One period of the game's session with `choice` admitted; the outcome of the organizer's act.
fn play(
    session: &mut MaterialReplaySession<HypergraphStore>,
    choice: OrganizerChoice,
) -> OrganizerOutcome {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let accepted =
        babylon_practice_contract::admit_organizer(config, state, &command(config, state, choice))
            .expect("the order is admitted");
    let actions = babylon_practice_contract::organizer_action_batch(
        config,
        state,
        Some(&accepted),
        session.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let prepared = session
        .prepare_advance_with_organizer(&actions, Some(&accepted))
        .expect("the period prepares");
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .map(|entries| entries.receipts[0].outcome)
        .expect("the period's receipt")
}

/// ADR364 R8 and R17, design F.3 step 12, on the game's real tick: once the members' dues have
/// filled the organization's account past the fee, a filing in the larger party's primary is filed
/// and owes the Observed fee to the county. The county's period runs after the organizer's, so the
/// fee's payee is the county the period opened with.
#[test]
fn the_games_organizer_files_in_a_partys_primary_and_owes_the_fee() {
    let mut session = foundation(economic_catalog::national_game_catalog_input())
        .into_session()
        .expect("the session opens");
    assert_eq!(
        play(&mut session, declare()),
        OrganizerOutcome::CampaignDeclared
    );
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let member = state
        .organization
        .as_ref()
        .expect("the organization keeps a roster")
        .roster
        .organizer()
        .id;
    let seat = config.election.as_ref().expect("election terms").home_seat;
    assert_eq!(
        play(
            &mut session,
            OrganizerChoice::FileCandidacy {
                seat,
                member,
                road: Road::Primary(PartyLine::LargerParty),
            },
        ),
        OrganizerOutcome::CandidacyFiled,
        "the account holds the fee"
    );
    let entries = session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries");
    assert_eq!(
        entries
            .campaign_payment
            .as_ref()
            .map(|payment| (payment.seat, payment.amount_micros)),
        Some((seat, MICHIGAN_COUNTY_FILING_FEE_MICROS))
    );
}

#[test]
fn the_shipped_world_holds_no_commission() {
    let foundation = foundation(economic_catalog::national_catalog_input());
    assert!(
        foundation.initial_register().county_review().is_some(),
        "the shipped world has the county's section"
    );
    assert_eq!(foundation.county_government(), None);
    let register = foundation.initial_register();
    let config = register
        .organizer_config()
        .expect("the shipped world captures an organizer");
    assert_eq!(
        config.election, None,
        "no organizer campaigns without the Commission"
    );
    let state = register.organizer_state().expect("the organizer's state");
    assert_eq!(
        babylon_practice_contract::admit_organizer(
            config,
            state,
            &command(config, state, declare())
        ),
        Err(babylon_practice_contract::OrganizerError::Refused(
            OrganizerRefusal::CampaignUnavailable
        ))
    );
    let session = foundation.into_session().expect("the session opens");
    assert_eq!(session.county_government(), None);
}
