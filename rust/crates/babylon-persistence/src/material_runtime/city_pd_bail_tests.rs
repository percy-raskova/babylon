//! Bail on the real tick of the national campaign (ADR344 R1, PER-385): a meeting that pays
//! support for a detained member frees them a period sooner, and the organization's money reaches
//! the county's public account at the next opening.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::currency::Currency;
use babylon_kernel::level::Level;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, MoneyLocation, MoneyTransferPurpose,
    OrganizationAccountId, OrganizationPaymentOrder, PublicAccountId,
};
use babylon_practice_contract::{
    DetentionAnswer, EventCost, ForceKind, OrganizationMemberId, OrganizerChoice,
    OrganizerDetentionAnswerBasis, OrganizerStateNodeUse, PeriodEvents, StateForces, TreeNodeId,
    DETAIN_KNOWN_ORGANIZERS, DETENTION_WATCH_PERIODS, FUSION_CENTER, INFORMANT,
    WATCH_THE_WORKPLACE,
};
use babylon_tick::material_world::{self, CityPdRegister, MaterialTickReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

use super::city_pd_detention_tests as detention;
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::MaterialRuntimeFoundation;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;

/// Commit one period in which the organizer keeps a public contact going and orders the meeting
/// to pay support for `support`; return the period's events and material receipts.
fn contact_paying(
    session: &mut Session,
    support: Option<OrganizationMemberId>,
) -> (PeriodEvents, MaterialTickReceipts) {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    let mut command = fixture::opening_command(config, OrganizerChoice::Reinforce);
    command.expected_period = state.period;
    command.meeting.support.extend(support);
    let commitment = babylon_practice_contract::admit_organizer(config, state, &command)
        .expect("the order is admitted");
    let prepared = session
        .prepare_advance_with_organizer(
            &fixture::actions(session, Some(&commitment)),
            Some(&commitment),
        )
        .expect("the period prepares");
    let events = prepared.events().clone();
    let receipts = material_world::decode_material_receipts(prepared.material().receipt_bytes())
        .expect("the period's receipts");
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), prepared, |_, _| {
            Ok::<_, ()>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    (events, receipts)
}

pub(super) fn organization_cash(session: &Session) -> i128 {
    let config = session.material().organizer_config().expect("organizer");
    let account = config.collection.as_ref().expect("the campaign collects");
    let CircuitAccounting::Monetary(economy) = &session.material().state().accounting else {
        panic!("the national campaign keeps money");
    };
    economy
        .book
        .cash(AccountId::Organization(OrganizationAccountId::from_bytes(
            account.organization_account_id,
        )))
        .expect("the organization's account")
        .micro_units()
}

/// The game's own campaign: it weighs the pay fight, the only world that carries an
/// organization's payments, its members' dues fill the organization's account, and City PD plays
/// the detention act on the authored terms.
pub(super) fn game_foundation(name: &str) -> MaterialRuntimeFoundation {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1212_ba11)),
    )
    .expect("the game captures")
    .create_foundation(
        ReplaySessionId::try_from(name).expect("session"),
        ReplaySeed::new(319),
    )
    .expect("foundation")
}

/// How often the public records name the supporter.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// Beside the organizer at each contact, so City PD files another act of theirs with each record it captures
    /// and meets nobody new through them.
    EachPeriod,
    /// Once, so the force above City PD finds its file has stopped growing.
    Once,
}

/// Walk the national campaign to the period in which a force first holds a supporter a public
/// record names (as `city_pd_watches_a_member_a_captured_record_names_then_detains_after_a_second_act_and_the_ties_go_cold`
/// does, without its checks), for long enough that the next meeting can still pay support.
/// Returns the supporter and the period the detention began.
fn walk_to_a_detention(
    session: &mut Session,
    household: [u8; 32],
    named: Named,
) -> (OrganizationMemberId, u64) {
    let organization = session
        .material()
        .organizer_config()
        .expect("organizer")
        .controlled_actor_id;
    let supporter = OrganizationMemberId::derive(organization, household);
    contact_paying(session, None);
    let record = fixture::p1_contact_source(session.material());
    detention::join_named_supporter(session, household, record);
    for period in 2..=(2 + DETENTION_WATCH_PERIODS + 9) {
        if named == Named::EachPeriod {
            let latest = fixture::contact_source(session.material(), period - 1);
            detention::name_supporter(session, supporter, latest);
        }
        contact_paying(session, None);
        let held = session
            .material()
            .city_pd()
            .and_then(|pd| pd.detention.as_ref())
            .is_some_and(|record| {
                record.held.iter().any(|row| {
                    row.detention.participant_id == supporter.to_bytes()
                        && row.detention.from_period + row.detention.periods > period + 1
                })
            });
        if held {
            return (supporter, period);
        }
    }
    panic!("a force holds the supporter until the next meeting");
}

/// The hours the force spent on the supporter it holds are read as its side of the fight with the organization.
fn assert_police_hours_are_read(session: &Session) {
    let police = detention::contradictions_of(session)
        .police
        .expect("the game has a movement");
    assert!(
        police.police_hours > 0,
        "City PD's hours are read; the members gave none while the supporter was held: {police:?}"
    );
    assert_eq!(
        (police.member_hours, police.level().map(|row| row.stands)),
        (0, Some(Level::County)),
        "the fight with the police still stands on the page: {police:?}"
    );
}

#[test]
fn a_meeting_that_pays_support_frees_the_member_sooner_and_pays_the_county_bail() {
    let foundation = game_foundation("national-city-pd-bail");
    let household = detention::other_household(&foundation);
    let pd = foundation
        .register
        .city_pd()
        .expect("the game opens with City PD");
    let terms = pd.detention.as_ref().expect("the game plays the act").terms;
    let county = AccountId::Public(PublicAccountId::from_bytes(pd.config.public_account_id));
    let register = foundation.register.clone();
    assert!(
        register.pay_fight().is_some(),
        "the game weighs the pay fight"
    );
    let mut session = fixture::controlled_session(foundation, register, None);
    let (supporter, began) = walk_to_a_detention(&mut session, household, Named::EachPeriod);
    assert_police_hours_are_read(&session);
    let support = terms.support_hourly_micros * 8;
    assert!(
        organization_cash(&session) >= support,
        "the members' dues fill the account past one period's support: {}",
        organization_cash(&session)
    );

    // The meeting of the period after the detention began pays support.
    contact_paying(&mut session, Some(supporter));
    let register = session.material();
    let meeting = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entries| entries.meeting.as_ref())
        .expect("the meeting sat");
    let [row] = meeting.detentions.as_slice() else {
        panic!("one detention before the meeting: {:?}", meeting.detentions);
    };
    assert_eq!(
        (row.answer, row.basis),
        (
            DetentionAnswer::PaySupport,
            OrganizerDetentionAnswerBasis::Ordered
        ),
        "{row:?}"
    );
    assert_eq!(row.item.support_micros, support);
    let held = register
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .and_then(|record| {
            record
                .held
                .iter()
                .find(|row| row.detention.participant_id == supporter.to_bytes())
        });
    if let Some(held) = held {
        assert_eq!(held.detention.supported_at, Some(began + 1));
    }
    let organization = OrganizationAccountId::from_bytes(
        register
            .organizer_config()
            .and_then(|config| config.collection.as_ref())
            .expect("the campaign collects")
            .organization_account_id,
    );
    let bail = OrganizationPaymentOrder {
        organization,
        payee: county,
        amount: Currency::from_micro_units(support),
    };
    assert_eq!(
        register
            .pay_fight()
            .and_then(|section| section.orders())
            .map(|orders| orders.organization_payments.clone()),
        Some(vec![bail]),
        "the bail is the organization's order of the next opening"
    );

    // The next opening pays it, before any strike pay.
    let (_, receipts) = contact_paying(&mut session, None);
    let [paid] = receipts.organization_payments.as_slice() else {
        panic!(
            "one organization payment: {:?}",
            receipts.organization_payments
        );
    };
    assert_eq!(paid.order, bail);
    let transfer =
        &receipts.money_transfers[usize::try_from(paid.transfer_ordinal).expect("small")];
    assert_eq!(
        transfer.purpose,
        MoneyTransferPurpose::Cash(CashTransferPurpose::OrganizationPayment)
    );
    assert_eq!(transfer.credit.location, MoneyLocation::Cash(county));
    assert_eq!(transfer.credit.delta.micro_units(), support);
    assert!(
        receipts.organization_payments.iter().all(|row| receipts
            .fund_payments
            .iter()
            .all(|fund| row.transfer_ordinal < fund.transfer_ordinal)),
        "bail before strike pay"
    );
}

/// `pd` with the State's tree holding every node up to the fusion center, so the state force
/// weighs the best-documented member before City PD does (ADR347 C.4).
fn holding_the_fusion_center(mut pd: CityPdRegister) -> CityPdRegister {
    let catalog = babylon_practice_contract::state_tree_catalog();
    let tree = pd
        .state_tree
        .as_mut()
        .expect("the game plays the State's tree");
    for slug in [
        DETAIN_KNOWN_ORGANIZERS,
        WATCH_THE_WORKPLACE,
        INFORMANT,
        FUSION_CENTER,
    ] {
        tree.holding = babylon_practice_contract::adopt(
            &catalog,
            &tree.holding,
            &TreeNodeId::new(slug).expect("an authored slug"),
            EventCost {
                hours: 1_000,
                money_micros: 1_000_000_000_000,
            },
        )
        .expect("the node is next in line");
    }
    pd
}

/// The state force's detention of `supporter` as the organizer sees it in the period it began:
/// the notice names the state force and its price, and the view names the fusion center.
fn assert_view_of_the_state_detention(
    session: &Session,
    supporter: OrganizationMemberId,
    began: u64,
    support: i128,
) {
    let view = detention::organizer_view(session);
    let notices = &view.meeting.as_ref().expect("the book").detentions;
    let [notice] = notices.as_slice() else {
        panic!("one detention before the meeting: {notices:?}");
    };
    assert_eq!(
        (
            notice.member,
            notice.force,
            notice.node(),
            notice.no_support,
            notice.support_micros
        ),
        (
            supporter,
            Some(ForceKind::StatePolice),
            FUSION_CENTER,
            None,
            support
        )
    );
    let fusion = OrganizerStateNodeUse {
        node: TreeNodeId::new(FUSION_CENTER).expect("an authored slug"),
        first_period: began,
    };
    assert!(
        view.state_nodes_used.contains(&fusion),
        "the fusion center is dated from the detention: {:?}",
        view.state_nodes_used
    );
    assert!(
        view.state_nodes_used
            .iter()
            .all(|used| used.node.as_str() != DETAIN_KNOWN_ORGANIZERS),
        "City PD has detained no member, so its detention node is not named"
    );
}

#[test]
fn a_meeting_that_pays_support_for_a_state_detention_pays_the_county_the_state_forces_price() {
    let foundation = game_foundation("national-state-force-bail");
    let household = detention::other_household(&foundation);
    let pd = holding_the_fusion_center(
        foundation
            .register
            .city_pd()
            .expect("the game opens with City PD")
            .clone(),
    );
    let city_pd_hourly = pd
        .detention
        .as_ref()
        .expect("the game plays the act")
        .terms
        .support_hourly_micros;
    let county = AccountId::Public(PublicAccountId::from_bytes(pd.config.public_account_id));
    // Designed for this test only: the state force's support costs a dollar an hour more than
    // City PD's, so the price shows whose terms set it. The campaign carries no federal force,
    // so the State cannot adopt federal charges during the walk and the state force stays the
    // highest tier that weighs.
    let state_hourly = city_pd_hourly + 1_000_000;
    let mut forces = StateForces {
        federal: None,
        ..foundation.forces
    };
    forces
        .state_police
        .as_mut()
        .and_then(|force| force.detention.as_mut())
        .expect("the game's state force detains")
        .support_hourly_micros = Some(state_hourly);
    let register = foundation
        .register
        .clone()
        .with_city_pd(&foundation.catalog, pd, foundation.graph.stable_resolver())
        .expect("City PD binds holding the fusion center");
    let mut session = fixture::controlled_session(foundation, register, None)
        .with_forces(forces)
        .expect("the session carries the forces");
    let (supporter, began) = walk_to_a_detention(&mut session, household, Named::Once);
    let held_by = session
        .material()
        .city_pd()
        .and_then(|pd| pd.detention.as_ref())
        .and_then(|record| {
            record
                .held
                .iter()
                .find(|row| row.detention.participant_id == supporter.to_bytes())
        })
        .map(|row| row.detention.force_kind());
    assert_eq!(
        held_by,
        Some(ForceKind::StatePolice),
        "the state force weighs the best-documented member first"
    );
    let support = state_hourly * 8;
    assert!(organization_cash(&session) >= support);
    assert_view_of_the_state_detention(&session, supporter, began, support);

    // The meeting of the period after the detention began pays support at the state's price.
    contact_paying(&mut session, Some(supporter));
    let register = session.material();
    let meeting = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .and_then(|entries| entries.meeting.as_ref())
        .expect("the meeting sat");
    let [row] = meeting.detentions.as_slice() else {
        panic!("one detention before the meeting: {:?}", meeting.detentions);
    };
    assert_eq!(
        (row.answer, row.item.support_micros),
        (DetentionAnswer::PaySupport, support)
    );
    let bail = OrganizationPaymentOrder {
        organization: OrganizationAccountId::from_bytes(
            register
                .organizer_config()
                .and_then(|config| config.collection.as_ref())
                .expect("the campaign collects")
                .organization_account_id,
        ),
        payee: county,
        amount: Currency::from_micro_units(support),
    };
    assert_eq!(
        register
            .pay_fight()
            .and_then(|section| section.orders())
            .map(|orders| orders.organization_payments.clone()),
        Some(vec![bail]),
        "the state detention's bail is the organization's order to the county"
    );

    // The next opening pays the county from the organization's account.
    let (_, receipts) = contact_paying(&mut session, None);
    let [paid] = receipts.organization_payments.as_slice() else {
        panic!(
            "one organization payment: {:?}",
            receipts.organization_payments
        );
    };
    assert_eq!(paid.order, bail);
    let transfer =
        &receipts.money_transfers[usize::try_from(paid.transfer_ordinal).expect("small")];
    assert_eq!(transfer.credit.location, MoneyLocation::Cash(county));
    assert_eq!(transfer.credit.delta.micro_units(), support);
}
