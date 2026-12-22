//! The pay fight's switch on the captured national campaign (ADR323, PER-371): the organization can call a
//! stoppage only at its own member's workplace, and only in a world that weighs the pay fight.

use std::collections::BTreeSet;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::currency::Currency;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, HouseholdTimeAccounting,
    LaborCompensation, MaterialCircuitState, OrganizationAccountId, PayFightWeighings, SiteId,
    UnitId, MEMBER_DUES_BPS,
};
use babylon_practice_contract::OrganizerMeetingOrder;
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerCommitment, OrganizerRefusal,
    OrganizerStrikeTerms, ORGANIZER_MAX_ASKED_STEPS,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::PreparedMaterialWorld;
use babylon_tick::material_world::{self, MaterialWorldRegister, PayFightRegister};

use super::strike_fund::ClosedFundReceipts;
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

use crate::economic_catalog::{self, CapturedEconomicCatalog, SourceArtifactKind};
use crate::identity::CampaignId;
use crate::state_storage::{self, OpeningRegister, TypedLookup};

type Session = MaterialReplaySession<HypergraphStore>;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1632_3711))
}

/// The game's country, which weighs the pay fight (the Director's ruling of 2026-12-08), or with the switch
/// struck from its defines where it must not weigh. Its members' dues go with the weighings: the weighings order
/// them, so the switch of the dues alone takes none.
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

/// The game authors the detention act's two numbers (the Director's card of 2026-12-10 07:27Z),
/// and its prices come from the game's own observed wages: the force's and Wayne's going wage.
#[test]
fn the_game_s_city_pd_opens_with_the_authored_detention_terms_at_its_own_wages() {
    let catalog = game(PayFightWeighings::On);
    let force = catalog.city_pd_config().expect("the City PD");
    let going_wage = catalog
        .county_review_config()
        .expect("the county review")
        .going_wage_micros;
    let terms = catalog
        .detention_terms(force)
        .expect("the prices fit")
        .expect("the game authors the act");
    assert_eq!(
        Ok(terms),
        babylon_practice_contract::DetentionTerms::recommended(force, going_wage)
    );
    assert_eq!(terms.price.hours, 8);
    assert_eq!(terms.price.money_micros, 8 * force.hourly_wage_micros);
    assert_eq!(terms.support_hourly_micros, going_wage);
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
    assert_eq!(
        config.dues.map(|dues| dues.share_bps),
        Some(MEMBER_DUES_BPS),
        "the game's members pay the designed share of their pay in dues"
    );
    assert!(
        config.agitation.is_some(),
        "the shipped game's organizer may agitate, so its call needs the workplace's readiness"
    );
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

/// Agitate at the organization's workplace for `periods` periods, each closed by the engine and kept, as a
/// player must before a call (PER-56): a call that asks N steps of pay needs N units of readiness there.
fn agitate_at_the_workplace(live: &mut Session, periods: usize) {
    let site = live
        .material()
        .organizer_config()
        .and_then(|config| config.agitation)
        .expect("the game's organizer may agitate")
        .workplace_cell;
    for _ in 0..periods {
        let commitment = accepted(live, OrganizerChoice::Agitate { site });
        let opening = live.material();
        let actions = babylon_practice_contract::organizer_action_batch(
            opening.organizer_config().expect("organizer"),
            opening.organizer_state().expect("state"),
            Some(&commitment),
            live.graph_session().session_identity().clone(),
        )
        .expect("the organizer's actions");
        let candidate = live
            .prepare_advance_with_organizer(&actions, Some(&commitment))
            .expect("the period of agitation closes");
        live.commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
            Ok::<_, &'static str>(ReplayCommitDisposition::Committed)
        })
        .expect("the close is kept");
    }
}

/// A call asking `asked_steps` at the organization's own workplace.
const fn call_at_the_workplace(asked_steps: u16) -> OrganizerChoice {
    OrganizerChoice::CallStrike {
        asked_steps,
        workplace: None,
    }
}

/// The refusal the contract gives `choice` on the session's current state, if any.
fn refused(session: &Session, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    babylon_practice_contract::preview_organizer(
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
    .expect("the choice previews")
    .refusal
}

/// A closed register stored against its opening and read back.
fn stored_and_read_back(
    live: &Session,
    authority: &OpeningRegister,
    closed: &MaterialWorldRegister,
) -> MaterialWorldRegister {
    let encoded =
        state_storage::encode_register_with_opening(authority, closed, authority.lookup())
            .expect("the store encodes the close");
    let mut entries = authority.lookup().entries().to_vec();
    entries.extend_from_slice(&encoded.lookup_delta);
    let lookup = TypedLookup::from_entries(entries).expect("the lookup with the close's entries");
    state_storage::decode_admitted_with_resolver(
        live.catalog(),
        authority,
        &encoded.package,
        &lookup,
        [0; 32],
        Some(live.graph_session().stable_resolver()),
        state_storage::class_hours_frame(closed).expect("the close's ledger frame"),
    )
    .expect("the store reads the close back")
}

/// The organizer's view after one period of agitation at the workplace (PER-403): the notice of the call names
/// the dues' share and discloses the fund's cash and the orders on it for the period that opens, and the view
/// carries every stock of readiness the act raised.
fn assert_view_of_the_fund_and_the_readiness(live: &Session) {
    let register = live.material();
    let config = register.organizer_config().expect("organizer");
    let snapshot = crate::organizer_runtime::captured_organizer_snapshot(
        live.catalog(),
        register,
        None,
        live.duration(),
    )
    .expect("the organizer's snapshot");
    assert_eq!(
        crate::organizer_runtime::aid_snapshot_matches(live.catalog(), register, &snapshot),
        Ok(true),
        "the register answers for the view it disclosed"
    );
    let view = snapshot.view;
    let fund = view
        .strike
        .and_then(|notice| notice.fund)
        .expect("the game's members pay dues");
    assert_eq!(fund.dues_share_bps, Some(MEMBER_DUES_BPS));
    let flows = fund.flows.expect("the world discloses the fund's money");
    let organization = OrganizationAccountId::from_bytes(
        config
            .collection
            .as_ref()
            .expect("the organization's collection terms")
            .organization_account_id,
    );
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the country holds money");
    };
    assert_eq!(
        economy
            .book
            .cash(AccountId::Organization(organization))
            .map(Currency::micro_units),
        Ok(flows.cash_micros)
    );
    assert_eq!(flows.period, register.state().period);
    assert_eq!(
        usize::try_from(flows.dues_households).ok(),
        Some(material_world::strike_members(config).len()),
        "the close ordered the dues of every member household"
    );
    assert_eq!(
        (flows.strike_pay_households, flows.strike_pay_micros),
        (0, 0),
        "no call stands, so no strike pay is ordered"
    );
    let book = register
        .organizer_state()
        .and_then(|state| state.agitation.as_ref())
        .expect("the game's organizer may agitate");
    assert!(!book.rows().is_empty(), "the act raised readiness");
    assert_eq!(view.agitation_readiness, book.rows());
}

#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation and closes two periods, about three minutes"]
fn the_national_close_weighs_the_organizers_call_and_the_register_is_stored_whole() {
    let catalog = game(PayFightWeighings::On);
    let terms = catalog
        .organizer_config()
        .and_then(|config| config.strike)
        .expect("the call's terms");
    let mut live = catalog
        .create_foundation(
            ReplaySessionId::try_from("pay-fight/national").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    assert!(live
        .material()
        .canonical_bytes()
        .starts_with(b"babylon.material-world-register.pf\0"));
    let authority =
        OpeningRegister::from_opening(live.material()).expect("the store walks the opening");
    let call = call_at_the_workplace(1);
    assert_eq!(
        refused(&live, call),
        Some(OrganizerRefusal::ReadinessShort),
        "nobody has agitated: the workplace is not ready for a call"
    );
    // One act leaves four units, and three after the fade the call resolves behind: enough for one step.
    agitate_at_the_workplace(&mut live, 1);
    assert_view_of_the_fund_and_the_readiness(&live);
    let opening = live.material();
    let commitment = accepted(&live, call);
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
    let read = stored_and_read_back(&live, &authority, closed);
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
/// the organizer's receipt, which carries the campaign's content digest, and so the defines' bytes. The book
/// keeps its receipts in the order of those identities, so the order is set aside with them: the receipts are
/// put in the order of who gave the hours.
fn without_contribution_identities(register: &MaterialWorldRegister) -> MaterialCircuitState {
    let mut state = register.state().clone();
    if let CircuitAccounting::Monetary(circuit) = &mut state.accounting {
        if let HouseholdTimeAccounting::Modeled(book) = &mut circuit.household_time {
            for receipt in &mut book.contributions {
                receipt.contribution.use_id = [0; 32];
            }
            book.contributions.sort_by_key(|receipt| {
                (
                    receipt.period,
                    receipt.contribution.contributor_id,
                    receipt.contribution.actor_id,
                )
            });
        }
    }
    state
}

/// The Director's ruling of 2026-12-08 turns the weighings on in the shipped game; until the player calls a
/// stoppage, the first period closes as it closed without them: the weighings' book only keeps what each
/// workplace made and no call stands. By the ruling of 2026-12-10 the organization's members pay dues, so the
/// weighings write one kind of order for the next period, and only that: each member household's share of its
/// pay. A world that does not weigh takes no dues.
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
    let members = material_world::strike_members(
        weighed
            .organizer_config()
            .expect("the campaign's organizer"),
    );
    let orders = section.orders().expect("the dues of the next period");
    assert!(
        orders.rates.is_empty() && orders.withheld.is_empty() && orders.fund_payments.is_empty(),
        "no rate, no stoppage and no strike pay"
    );
    assert_eq!(
        orders
            .wage_shares
            .iter()
            .map(|share| (share.payer, share.share_bps))
            .collect::<Vec<_>>(),
        members
            .iter()
            .map(|member| (*member, MEMBER_DUES_BPS))
            .collect::<Vec<_>>(),
        "each member household pays the designed share of its pay"
    );
    assert!(!members.is_empty());
    assert_eq!(unweighed.pay_fight(), None);
    assert_eq!(
        unweighed.organizer_config().and_then(|config| config.dues),
        None,
        "a world that does not weigh takes no dues"
    );
}

/// PER-403: the runtime keeps a close's receipts on the fund, and the organizer reads from them that one
/// household was paid `strike_pay_micros` and that no dues were taken, none being ordered for the first period.
fn assert_the_fund_reads_what_it_paid(prepared: &PreparedMaterialWorld, strike_pay_micros: i128) {
    let closed = prepared.register();
    let kept = ClosedFundReceipts::of_close(prepared)
        .expect("the close's receipts decode")
        .expect("the game's campaign keeps a strike fund");
    assert_eq!(
        super::strike_fund::closed(
            closed.organizer_config().expect("organizer"),
            closed.pay_fight(),
            closed.organizer_state().zip(closed.organizer_journal()),
            &kept
        ),
        Some(babylon_practice_contract::OrganizerStrikeFundClosed {
            period: closed.completed_tick(),
            dues_households: 0,
            dues_micros: 0,
            strike_pay_households: 1,
            strike_pay_micros,
        })
    );
}

/// Strike pay is a payment from the organization's fund among the orders of a period (PF3). On the game's own
/// foundation the close pays it from the account the organization's collections fill to its member household, as
/// a transfer that makes no money; the period's receipts carry it in format 24, and the closed register is stored
/// whole.
#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation and closes a period, about a minute and a half"]
fn the_national_close_pays_strike_pay_from_the_organizations_fund_and_keeps_its_receipt() {
    use babylon_material_circuit::{FundPaymentOrder, PeriodOrders};
    use babylon_tick::material_world::MaterialReceiptFormat;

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
    assert_the_fund_reads_what_it_paid(candidate.material(), 400_000);
    assert_eq!(total_after, total, "and no money was made or lost");
    let read = stored_and_read_back(&live, &authority, closed);
    assert_eq!(read.canonical_bytes(), closed.canonical_bytes());
}

/// What one close of the game's country shows of the stoppage at the organization's workplace.
struct StruckClose {
    /// The hours the organization's own households withheld there.
    member_withheld: u64,
    /// The hours every other household withheld there.
    other_withheld: u64,
    /// The hours the organization's own households worked there.
    member_attended: u64,
    /// What the fund paid, a payment a household.
    fund_paid: Vec<Currency>,
    /// The rates set by order: an employer that gave way.
    rate_orders: usize,
    /// What the workplace paid its owners.
    paid_to_owners: Currency,
    /// The fund after the close.
    fund: Currency,
    /// All the money in the country after the close.
    money: Currency,
    /// The strike pay ordered for the next period.
    next_fund_pay: Vec<Currency>,
    /// What stoppages there have cost the employer within the year.
    employer_count: Currency,
    /// The workplace's own profit of the period: its sales less the costs consumed in making them.
    site_profit: Currency,
    /// The dues the close took, a payment a household.
    dues_paid: Vec<Currency>,
}

/// Close one period of the game's country with the organizer's choice, read the stoppage and keep the close.
fn close_struck_period(
    live: &mut Session,
    choice: Option<OrganizerChoice>,
    key: (SiteId, UnitId),
    organization: OrganizationAccountId,
    members: &BTreeSet<FinalDemandPrincipalId>,
) -> StruckClose {
    let commitment = choice.map(|choice| accepted(live, choice));
    let opening = live.material();
    let actions = babylon_practice_contract::organizer_action_batch(
        opening.organizer_config().expect("organizer"),
        opening.organizer_state().expect("state"),
        commitment.as_ref(),
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let candidate = live
        .prepare_advance_with_organizer(&actions, commitment.as_ref())
        .expect("the period closes");
    let receipts = material_world::decode_material_receipts(candidate.material().receipt_bytes())
        .expect("the period's receipts read back");
    let register = candidate.material().register();
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the country holds money");
    };
    let hours = |own: bool| {
        receipts
            .withheld
            .iter()
            .filter(|row| row.site_id == key.0 && members.contains(&row.payee) == own)
            .map(|row| row.withheld_hours)
            .sum::<u64>()
    };
    let owners = receipts
        .distributions
        .iter()
        .filter(|row| row.issuer_site_id == key.0)
        .collect::<Vec<_>>();
    let section = register.pay_fight().expect("the country keeps the book");
    let closed = StruckClose {
        member_withheld: hours(true),
        other_withheld: hours(false),
        member_attended: receipts
            .member_labor_use
            .iter()
            .filter(|row| (row.site_id, row.unit_id) == key && members.contains(&row.payee))
            .map(|row| row.attended_hours)
            .sum(),
        fund_paid: receipts
            .fund_payments
            .iter()
            .map(|row| row.order.amount)
            .collect(),
        rate_orders: receipts.rates.len(),
        paid_to_owners: Currency::from_micro_units(
            owners.iter().map(|row| row.paid.micro_units()).sum(),
        ),
        fund: economy
            .book
            .cash(AccountId::Organization(organization))
            .expect("the organization's account"),
        money: economy
            .book
            .total_cash_and_reserves()
            .expect("the book totals"),
        next_fund_pay: section.orders().map_or_else(Vec::new, |orders| {
            orders.fund_payments.iter().map(|row| row.amount).collect()
        }),
        employer_count: section
            .book()
            .employer_count(key.0, register.state().period - 1)
            .expect("the employer's count"),
        site_profit: receipts
            .income
            .iter()
            .find(|row| row.account == AccountId::Site(key.0))
            .expect("the workplace's income statement")
            .statement
            .operating_income()
            .expect("the workplace's profit"),
        dues_paid: receipts.wage_shares.iter().map(|row| row.amount).collect(),
    };
    live.commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
        Ok::<_, &'static str>(ReplayCommitDisposition::Committed)
    })
    .expect("the close is kept");
    closed
}

fn dollars(micros: i128) -> Currency {
    Currency::from_micro_units(micros)
}

/// The stoppage of the largest call, period by period: everybody out for two periods, the fund's three periods
/// of dues paid in the first, and back in the third.
fn assert_out_two_periods_and_back(closes: &[StruckClose]) {
    let [called, first_out, second_out, back, after] = closes else {
        panic!("five periods closed");
    };
    assert_eq!(
        (called.member_withheld, called.other_withheld),
        (0, 0),
        "the period of the call is worked"
    );
    assert_eq!(
        called.next_fund_pay,
        vec![fund_at_the_call()],
        "the weighings order all the fund holds to its own household that stops"
    );
    assert_eq!(
        (
            first_out.member_withheld,
            first_out.other_withheld,
            first_out.member_attended
        ),
        (640, 974_560, 0),
        "every household that works there stops"
    );
    assert_eq!(
        first_out.fund_paid,
        vec![fund_at_the_call()],
        "the fund pays"
    );
    assert_eq!(first_out.fund, dollars(0), "and is empty");
    // The workplace pays its owners nothing whether it is struck or not, so what the owners are paid does not show
    // the stoppage. Its own profit does: PF7 reads that.
    assert_eq!(
        (called.paid_to_owners, first_out.paid_to_owners),
        (dollars(0), dollars(0)),
        "the workplace pays its owners nothing in the period of the call or the first period out"
    );
    assert_eq!(
        second_out.member_withheld, 640,
        "they stay out a second period"
    );
    assert!(second_out.other_withheld >= 974_560);
    assert_eq!(second_out.fund_paid, vec![], "with no strike pay");
    assert_eq!(
        (back.member_withheld, back.member_attended),
        (0, 640),
        "two periods out cost more than a year of what is asked: they go back"
    );
    assert_eq!(
        (after.member_withheld, after.other_withheld),
        (0, 0),
        "and nobody is out"
    );
}

/// What the organization's fund holds when the largest call is put, at the close of the fourth period: the dollar
/// its defines give it and the dues of the second, third and fourth periods.
fn fund_at_the_call() -> Currency {
    dollars(717_297_687)
}

/// Members pay dues (the Director's ruling of 2026-12-10): two percent of the pay of the organization's own
/// household, net of the tax on wages, each period it is paid. A period out has no pay and owes nothing. The dues
/// are the fund's only income, and each is a transfer that makes no money.
fn assert_the_members_dues_fill_the_fund(closes: &[StruckClose]) {
    let [called, first_out, second_out, back, after] = closes else {
        panic!("five periods closed");
    };
    // 603 of the household's 640 hours were worked in the period of the call: $15,165.43, $11,524.21 after tax.
    assert_eq!(called.dues_paid, vec![dollars(230_484_261)]);
    assert_eq!(called.fund, fund_at_the_call());
    assert_eq!(
        (&first_out.dues_paid, &second_out.dues_paid),
        (&vec![dollars(0)], &vec![dollars(0)]),
        "out, the household has no pay and owes no dues"
    );
    // Back at work for all 640 hours: $16,095.98, $12,231.34 after tax, and two percent of that.
    assert_eq!(back.dues_paid, vec![dollars(244_626_745)]);
    assert_eq!(after.dues_paid, vec![dollars(244_626_745)]);
    assert_eq!(
        (back.fund, after.fund),
        (dollars(244_626_745), dollars(489_253_490)),
        "the fund grows again by the dues, from nothing"
    );
}

/// PF7 on the workplace's own profit (the Director's ruling of 2026-12-10). At work it made $3.45M, $6.64M,
/// $10.25M and $8.62M in its first four periods, a mean of $7.24M, while it paid its owners nothing. The first
/// period out it sold what it had in stock and made $0.42M; the second it made nothing. So the two periods cost
/// its employer $6.82M and $7.24M, $14.07M in all, against a year of what is asked, $63.77M: it does not give
/// way.
fn assert_the_stoppage_costs_the_workplace_its_profit(
    closes: &[StruckClose],
    year_of_ask: Currency,
) {
    let [called, first_out, second_out, back, after] = closes else {
        panic!("five periods closed");
    };
    assert_eq!(
        [called, first_out, second_out, back, after].map(|closed| closed.site_profit),
        [
            dollars(8_618_903_891_048),
            dollars(416_256_384_426),
            dollars(0),
            dollars(12_506_350_326_107),
            dollars(15_214_916_915_060),
        ],
        "the workplace's own profit: at work, out, out, back, back"
    );
    assert_eq!(
        [called, first_out, second_out, back, after].map(|closed| closed.employer_count),
        [
            dollars(0),
            dollars(6_824_595_913_337),
            dollars(14_065_448_211_100),
            dollars(14_065_448_211_100),
            dollars(14_065_448_211_100),
        ],
        "each period out costs the mean profit of the periods at work less what the period made"
    );
    assert!(
        after.employer_count < year_of_ask,
        "the stoppage cost the employer less than a year of what is asked: it did not give way"
    );
}

/// The Director's rulings of 2026-12-09 and 2026-12-10 on the game's own country, every period closed by the
/// engine. The player calls a stoppage at the organization's workplace and asks the most, eight steps of pay
/// (20%). The weighings stop every household that works there (PF5). The fund holds the dollar it opened with and
/// three periods of its own household's dues, $717.30, against the $16,095.98 a period that household gives up;
/// it pays that and is empty; no money is made or lost. After two periods out the stoppage has cost each
/// household more than a year of what is asked and they go back. By PF7's count the two periods cost the employer
/// $14.07M of the workplace's own profit, less than a year of what is asked on the workplace's hours, $63.77M,
/// so it never gives way.
#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation and closes eight periods, about eleven minutes"]
fn the_players_largest_call_stops_the_workplace_the_fund_pays_what_it_has_and_the_people_go_back() {
    let catalog = game(PayFightWeighings::On);
    let config = catalog
        .organizer_config()
        .expect("the campaign's organizer")
        .clone();
    let terms = config.strike.expect("the game offers the call");
    let key = (
        SiteId::from_bytes(terms.site_id),
        UnitId::from_bytes(terms.unit_id),
    );
    let organization = OrganizationAccountId::from_bytes(
        config
            .collection
            .as_ref()
            .expect("the organization's collection terms")
            .organization_account_id,
    );
    let members = material_world::strike_members(&config);
    let mut live = catalog
        .create_foundation(
            ReplaySessionId::try_from("pay-fight/national-largest-call").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    let organizer = live
        .material()
        .organizer_state()
        .expect("the game opens its organizer");
    let pay = super::strike_pay::disclosed(&config, organizer, live.material().state())
        .expect("the game discloses its own households' pay");
    assert_eq!(
        (pay.rate_micros_per_hour, pay.member_hours),
        (25_149_973, 640),
        "the organization's four households work 640 hours a period there at $25.149973"
    );
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        panic!("the country holds money");
    };
    let money = economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals");
    assert_eq!(
        economy.book.cash(AccountId::Organization(organization)),
        Ok(dollars(1_000_000)),
        "the fund opens with the dollar its defines give it"
    );
    assert!(
        fund_at_the_call().micro_units() * 22
            < i128::from(pay.rate_micros_per_hour) * i128::from(pay.member_hours),
        "at the call the fund holds less than a twenty-second of one period of its own household's pay, $16,095.98"
    );
    let call = call_at_the_workplace(ORGANIZER_MAX_ASKED_STEPS);
    // The largest call needs eight units of the workplace's readiness (PER-56). An act raises four and the
    // stock fades each period: it stands at 4, then 7, then 10, and the fade the call resolves behind leaves
    // 3, 6 and 8. So the player agitates there three periods, and is refused before the third.
    // The call is therefore put in the fourth period, not the first. By then the workplace has grown: its
    // other households hold 974,560 hours a period there and it worked 975,156 in the period of the call,
    // where the opening's figures were 872,000 and 872,640.
    for periods in 0..3 {
        assert_eq!(
            refused(&live, call),
            Some(OrganizerRefusal::ReadinessShort),
            "after {periods} periods of agitation the workplace is not ready for eight steps"
        );
        agitate_at_the_workplace(&mut live, 1);
    }
    assert_eq!(refused(&live, call), None, "after three it is");
    let closes: Vec<StruckClose> = [Some(call), None, None, None, None]
        .into_iter()
        .map(|choice| close_struck_period(&mut live, choice, key, organization, &members))
        .collect();
    for (closed, period) in closes.iter().zip(1..) {
        assert_eq!(
            closed.money, money,
            "period {period} makes and loses no money"
        );
        assert_eq!(
            closed.rate_orders, 0,
            "no employer gave way in period {period}"
        );
    }
    assert_out_two_periods_and_back(&closes);
    assert_the_members_dues_fill_the_fund(&closes);
    let asked = live
        .material()
        .pay_fight()
        .and_then(|section| section.book().asks().get(&key).copied())
        .expect("the call still stands");
    assert_eq!(
        (asked.rate_before, asked.asked_rate, asked.hours_before),
        (dollars(25_149_973), dollars(30_179_965), 975_156),
        "eight steps of 250 basis points on the rate, on the hours the workplace worked"
    );
    let rise = asked
        .asked_rate
        .checked_sub(asked.rate_before)
        .expect("what is asked is above the rate");
    let year_of_ask = babylon_material_circuit::year_of_ask(rise, asked.hours_before)
        .expect("a year of what is asked");
    assert_eq!(year_of_ask, dollars(63_765_349_423_776));
    assert_the_stoppage_costs_the_workplace_its_profit(&closes, year_of_ask);
}
