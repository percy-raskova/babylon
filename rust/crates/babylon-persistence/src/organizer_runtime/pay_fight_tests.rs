//! The pay fight's switch on the captured national campaign (ADR323, PER-371): the organization can call a
//! stoppage only at its own member's workplace, and only in a world that weighs the pay fight.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    CircuitAccounting, HouseholdTimeAccounting, LaborCompensation, MaterialCircuitState,
    PayFightWeighings, SiteId, UnitId,
};
use babylon_practice_contract::OrganizerMeetingOrder;
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerCommitment,
    OrganizerStrikeTerms,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{MaterialWorldRegister, PayFightRegister};
use uuid::Uuid;

use crate::economic_catalog::{self, CapturedEconomicCatalog, SourceArtifactKind};
use crate::identity::CampaignId;
use crate::state_storage::{self, OpeningRegister, TypedLookup};

type Session = MaterialReplaySession<HypergraphStore>;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1632_3711))
}

/// The game's country, which weighs the pay fight (the Director's ruling of 2026-12-08), or with the switch
/// struck from its defines where it must not weigh.
fn game(weighings: PayFightWeighings) -> CapturedEconomicCatalog {
    let mut input = economic_catalog::national_game_catalog_input();
    if weighings == PayFightWeighings::Off {
        let duration = input.duration;
        let defines = input
            .sources
            .iter()
            .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
            .expect("the game's defines")
            .bytes();
        let line: &[u8] = b"pay_fight_weighings = true\n";
        let at = defines
            .windows(line.len())
            .position(|window| window == line)
            .expect("the game writes the switch");
        let mut unweighed = defines[..at].to_vec();
        unweighed.extend_from_slice(&defines[at + line.len()..]);
        input = economic_catalog::national_catalog_input_for(&unweighed)
            .expect("the defines without the switch parse");
        input.duration = duration;
    }
    CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign captures")
}

#[test]
fn the_organization_calls_only_at_its_members_workplace_and_only_where_the_fight_is_weighed() {
    let unweighed = game(PayFightWeighings::Off);
    assert_eq!(
        unweighed
            .organizer_config()
            .and_then(|config| config.strike),
        None,
        "a world that does not weigh offers no call"
    );
    assert_eq!(unweighed.initial_pay_fight(), None);
    let weighed = game(PayFightWeighings::On);
    let config = weighed
        .organizer_config()
        .expect("the campaign's organizer");
    let terms: OrganizerStrikeTerms = config.strike.expect("a world that weighs offers the call");
    let opening = weighed.opening();
    let donor = opening
        .employment
        .iter()
        .filter(|term| {
            (term.site_id, term.unit_id)
                == (
                    SiteId::from_bytes(terms.site_id),
                    UnitId::from_bytes(terms.unit_id),
                )
        })
        .collect::<Vec<_>>();
    assert!(
        !donor.is_empty(),
        "the call stands at a workplace where the organization's member works"
    );
    assert!(donor
        .iter()
        .all(|term| matches!(term.compensation, LaborCompensation::Wage(_))));
    assert_eq!(
        weighed.initial_pay_fight(),
        Some(PayFightRegister::opening())
    );
}

fn accepted(session: &Session, choice: OrganizerChoice) -> OrganizerCommitment {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    babylon_practice_contract::admit_organizer(
        config,
        state,
        &OrganizerCommand {
            meeting: OrganizerMeetingOrder::default(),
            allocation: OrganizerAllocation::None,
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: config.input_authority_id,
            expected_period: state.period,
            content_digest: config.content_digest,
            resource_digest: babylon_practice_contract::organizer_resource_digest()
                .expect("the resource digest"),
            nonce: [11; 16],
            choice,
        },
    )
    .expect("the organizer's choice is admitted")
}

#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation and closes a period, about a minute and a half"]
fn the_national_close_weighs_the_organizers_call_and_the_register_is_stored_whole() {
    let catalog = game(PayFightWeighings::On);
    let terms = catalog
        .organizer_config()
        .and_then(|config| config.strike)
        .expect("the call's terms");
    let live = catalog
        .create_foundation(
            ReplaySessionId::try_from("pay-fight/national").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    let opening = live.material();
    assert!(opening
        .canonical_bytes()
        .starts_with(b"babylon.material-world-register.pf\0"));
    let authority = OpeningRegister::from_opening(opening).expect("the store walks the opening");
    let commitment = accepted(&live, OrganizerChoice::CallStrike { asked_steps: 1 });
    let actions = babylon_practice_contract::organizer_action_batch(
        opening.organizer_config().expect("organizer"),
        opening.organizer_state().expect("state"),
        Some(&commitment),
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let candidate = live
        .prepare_advance_with_organizer(&actions, Some(&commitment))
        .expect("the period closes");
    let closed = candidate.material().register();
    assert!(closed
        .organizer_state()
        .is_some_and(|state| state.strike_call.is_some()));
    let section = closed.pay_fight().expect("the section");
    assert!(section.book().asks().contains_key(&(
        SiteId::from_bytes(terms.site_id),
        UnitId::from_bytes(terms.unit_id)
    )));
    let encoded =
        state_storage::encode_register_with_opening(&authority, closed, authority.lookup())
            .expect("the store encodes the close");
    let mut entries = authority.lookup().entries().to_vec();
    entries.extend_from_slice(&encoded.lookup_delta);
    let lookup = TypedLookup::from_entries(entries).expect("the lookup with the close's entries");
    let read = state_storage::decode_admitted_with_resolver(
        live.catalog(),
        &authority,
        &encoded.package,
        &lookup,
        [0; 32],
        Some(live.graph_session().stable_resolver()),
    )
    .expect("the store reads the close back");
    assert_eq!(read.canonical_bytes(), closed.canonical_bytes());
    assert_eq!(read.pay_fight(), Some(section));
}

/// The game's foundation, closed one period with no choice of the organizer's standing.
fn closed_without_a_call(weighings: PayFightWeighings) -> MaterialWorldRegister {
    let live = game(weighings)
        .create_foundation(
            ReplaySessionId::try_from("pay-fight/national-no-call").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    let opening = live.material();
    let actions = babylon_practice_contract::organizer_action_batch(
        opening.organizer_config().expect("organizer"),
        opening.organizer_state().expect("state"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    live.prepare_advance_with_organizer(&actions, None)
        .expect("the period closes")
        .material()
        .register()
        .clone()
}

/// The circuit's state with the identity of each hour the organizer's work took set aside: the identity follows
/// the organizer's receipt, which carries the campaign's content digest, and so the defines' bytes.
fn without_contribution_identities(register: &MaterialWorldRegister) -> MaterialCircuitState {
    let mut state = register.state().clone();
    if let CircuitAccounting::Monetary(circuit) = &mut state.accounting {
        if let HouseholdTimeAccounting::Modeled(book) = &mut circuit.household_time {
            for receipt in &mut book.contributions {
                receipt.contribution.use_id = [0; 32];
            }
        }
    }
    state
}

/// The Director's ruling of 2026-12-08 turns the weighings on in the shipped game; until the player calls a
/// stoppage, the country closes as it closed without them: the weighings' book only keeps what the close paid, no
/// call stands and no order is written for the next period.
#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation twice and closes a period each, about three minutes"]
fn without_a_call_the_shipped_game_closes_as_the_unweighed_game() {
    let weighed = closed_without_a_call(PayFightWeighings::On);
    let unweighed = closed_without_a_call(PayFightWeighings::Off);
    assert!(
        without_contribution_identities(&weighed) == without_contribution_identities(&unweighed),
        "no call, no stoppage: the country closes the same"
    );
    let section = weighed
        .pay_fight()
        .expect("the weighed game keeps its book");
    assert!(section.book().asks().is_empty(), "no call stands");
    assert_eq!(section.orders(), None, "no order for the next period");
    assert_eq!(unweighed.pay_fight(), None);
}

/// Strike pay is a payment from the organization's fund among the orders of a period (PF3). On the game's own
/// foundation the close pays it from the account the organization's collections fill to its member household, as
/// a transfer that makes no money; the period's receipts carry it in format 24, and the closed register is stored
/// whole.
#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation and closes a period, about a minute and a half"]
fn the_national_close_pays_strike_pay_from_the_organizations_fund_and_keeps_its_receipt() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        AccountId, FinalDemandPrincipalId, FundPaymentOrder, OrganizationAccountId, PeriodOrders,
    };
    use babylon_tick::material_world::{self, MaterialReceiptFormat};

    let catalog = game(PayFightWeighings::On);
    let collection = catalog
        .organizer_config()
        .and_then(|config| config.collection.clone())
        .expect("the organization's collection terms");
    let organization = OrganizationAccountId::from_bytes(collection.organization_account_id);
    let household = FinalDemandPrincipalId::from_bytes(collection.household_principal_id);
    let live = catalog
        .create_foundation(
            ReplaySessionId::try_from("pay-fight/national-strike-pay").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    let opening = live.material();
    let money = |state: &MaterialCircuitState| {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            panic!("the country holds money");
        };
        (
            economy
                .book
                .cash(AccountId::Organization(organization))
                .expect("the organization's account"),
            economy
                .book
                .total_cash_and_reserves()
                .expect("the book totals"),
        )
    };
    let (fund, total) = money(opening.state());
    assert_eq!(
        fund,
        Currency::from_micro_units(1_000_000),
        "the organization opens with the dollar its defines give it"
    );
    let authority = OpeningRegister::from_opening(opening).expect("the store walks the opening");
    let strike_pay = Currency::from_micro_units(400_000);
    let orders = PeriodOrders {
        fund_payments: vec![FundPaymentOrder {
            organization,
            household,
            amount: strike_pay,
        }],
        ..PeriodOrders::none(opening.state().period)
    };
    let actions = babylon_practice_contract::organizer_action_batch(
        opening.organizer_config().expect("organizer"),
        opening.organizer_state().expect("state"),
        None,
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let candidate = live
        .prepare_advance_with_orders(&actions, None, Some(&orders))
        .expect("the period closes with the payment");
    let closed = candidate.material().register();
    let receipts = material_world::decode_material_receipts(candidate.material().receipt_bytes())
        .expect("the period's receipts read back");
    assert_eq!(
        MaterialReceiptFormat::identify(candidate.material().receipt_bytes()),
        Some(MaterialReceiptFormat::Orders)
    );
    assert_eq!(
        receipts
            .fund_payments
            .iter()
            .map(|row| row.order)
            .collect::<Vec<_>>(),
        orders.fund_payments,
        "the receipts carry the payment"
    );
    let (fund_after, total_after) = money(closed.state());
    assert_eq!(
        fund_after,
        Currency::from_micro_units(600_000),
        "the fund paid it"
    );
    assert_eq!(total_after, total, "and no money was made or lost");
    let encoded =
        state_storage::encode_register_with_opening(&authority, closed, authority.lookup())
            .expect("the store encodes the close");
    let mut entries = authority.lookup().entries().to_vec();
    entries.extend_from_slice(&encoded.lookup_delta);
    let lookup = TypedLookup::from_entries(entries).expect("the lookup with the close's entries");
    let read = state_storage::decode_admitted_with_resolver(
        live.catalog(),
        &authority,
        &encoded.package,
        &lookup,
        [0; 32],
        Some(live.graph_session().stable_resolver()),
    )
    .expect("the store reads the close back");
    assert_eq!(read.canonical_bytes(), closed.canonical_bytes());
}
