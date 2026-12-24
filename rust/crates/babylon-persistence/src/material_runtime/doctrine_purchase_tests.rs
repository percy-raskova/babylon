//! A doctrine node's money price on the real tick of the national game (PER-409): a declaration
//! the organization's account can pay is adopted, its act shows the price, and the next opening
//! moves exactly the price to a business of the organization's county before any strike pay; a
//! declaration one micro short is refused and nothing moves.
//!
//! The shipped organizer gives 8 hours a period, short of the 8 hours serve the people costs on
//! top of the held line's upkeep, so these openings give the organizer's own body 8 hours more.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, HistoricalCostBook, MaterialCircuitState,
    MerchantRole, MoneyLocation, MoneyTransferPurpose, OrganizationAccountId,
    OrganizationPaymentOrder, PublicAccountId,
};
use babylon_practice_contract::{
    DoctrineLines, EventKind, EventPractice, OrganizerChoice, OrganizerConfig,
    OrganizerDoctrineTerms, OrganizerOutcome, PeriodEvents, TreeKind, TreeNodeId,
    FROM_THE_MASSES_TO_THE_MASSES, SERVE_THE_PEOPLE, SOCIAL_INVESTIGATION,
};
use babylon_tick::material_world::{
    self, ClassHoursRegister, MaterialTickReceipts, MaterialWorldRegister,
};
use babylon_tick::replay_session::ReplayCommitDisposition;

use super::city_pd_bail_tests as bail;
use super::city_pd_witness_tests as fixture;
use super::city_pd_witness_tests::Session;
use super::MaterialRuntimeFoundation;

/// Serve the people's money price, in micros: 200 dollars.
const PRICE: i128 = 200_000_000;

/// The hours these openings add to the organizer's own standing hours.
const MORE_HOURS: u64 = 8;

/// Whether the members' dues reach the organization's account.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dues {
    Taken,
    Off,
}

/// The nodes with a price in money have no work in play yet (ADR411 N1), so these tests play the whole
/// tree.
const WHOLE_TREE: OrganizerDoctrineTerms = OrganizerDoctrineTerms {
    lines: DoctrineLines::Whole,
};

/// The game's opening with `micros` more in the organization's account, moved from the county's
/// public account as a gift, the organizer's own body given `MORE_HOURS` more a period, the
/// whole tree in play, and the members' dues as `dues` says.
fn opening(
    foundation: &MaterialRuntimeFoundation,
    micros: i128,
    dues: Dues,
) -> MaterialWorldRegister {
    let register = &foundation.register;
    let pd = register.city_pd().expect("the game opens with City PD");
    let mut config = register.organizer_config().expect("organizer").clone();
    let mut state = register.state().clone();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the game keeps money");
    };
    let county = AccountId::Public(PublicAccountId::from_bytes(pd.config.public_account_id));
    let organization = organization_account(&config);
    let before = economy.book.total_cash_and_reserves().expect("total cash");
    if micros > 0 {
        economy
            .book
            .transfer_cash(
                county,
                organization,
                Currency::from_micro_units(micros),
                CashTransferPurpose::PublicTransfer,
            )
            .expect("the county holds it");
    }
    assert_eq!(
        economy.book.total_cash_and_reserves().expect("total cash"),
        before
    );
    // The cost book takes the move as a gift, as the close posts one.
    let mut costs = economy.costs.snapshot();
    for row in &mut costs.accounts {
        let delta = if row.account == county {
            -micros
        } else if row.account == organization {
            micros
        } else {
            continue;
        };
        row.retained_earnings = row
            .retained_earnings
            .checked_add(Currency::from_micro_units(delta))
            .expect("small sums");
    }
    economy.costs = HistoricalCostBook::from_snapshot(costs).expect("the opening's cost book");
    let body = config.controlled_actor_id;
    for participant in &mut config.participants {
        if participant
            .commitments
            .iter()
            .any(|row| row.actor_id == body)
        {
            participant.available_hours += MORE_HOURS;
            for commitment in &mut participant.commitments {
                if commitment.actor_id == body {
                    commitment.hours += MORE_HOURS;
                }
            }
        }
    }
    if let Some(terms) = config.organization.as_mut() {
        terms.member_hours_cap += MORE_HOURS;
    }
    if dues == Dues::Off {
        config.dues = None;
    }
    config.doctrine = Some(WHOLE_TREE);
    let organizer =
        babylon_practice_contract::initial_organizer_state(&config).expect("the opening organizer");
    let resolver = foundation.graph.stable_resolver();
    let catalog = &foundation.catalog;
    let opening = MaterialWorldRegister::try_new(catalog, 0, state)
        .expect("the opening")
        .with_organizer_resolved(
            catalog,
            config,
            organizer,
            register.organizer_journal().expect("journal").clone(),
            resolver,
        )
        .expect("the organizer binds")
        .with_public_venue(
            catalog,
            register.public_venue().expect("venue").clone(),
            Some(resolver),
        )
        .expect("the venue binds")
        .with_city_pd(catalog, pd.clone(), resolver)
        .expect("City PD binds")
        .with_county_review(
            catalog,
            register.county_review().expect("county review").clone(),
            Some(resolver),
        )
        .expect("the county review binds")
        .with_pay_fight(
            catalog,
            register
                .pay_fight()
                .expect("the game weighs the pay fight")
                .clone(),
            Some(resolver),
        )
        .expect("the pay fight binds");
    with_class_ledger(foundation, opening)
}

/// Where the game keeps the class layer's ledger (PER-412), as the foundation's register says, the
/// rebuilt opening opens it on its own, moved money, as the runtime does.
fn with_class_ledger(
    foundation: &MaterialRuntimeFoundation,
    opening: MaterialWorldRegister,
) -> MaterialWorldRegister {
    if foundation.register.class_hours().is_none() {
        return opening;
    }
    let catalog = &foundation.catalog;
    let ledger =
        ClassHoursRegister::open(catalog, opening.state()).expect("the opening's ledger opens");
    opening
        .with_class_hours(catalog, ledger, Some(foundation.graph.stable_resolver()))
        .expect("the opening ledger fits")
}

fn organization_account(config: &OrganizerConfig) -> AccountId {
    AccountId::Organization(OrganizationAccountId::from_bytes(
        config
            .collection
            .as_ref()
            .expect("the campaign collects")
            .organization_account_id,
    ))
}

fn node(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("an authored slug")
}

fn declare(slug: &str) -> OrganizerChoice {
    OrganizerChoice::DeclareDoctrine {
        node: node(slug).identity(TreeKind::Doctrine),
    }
}

/// Commit one period with `choice` admitted; return its events and material receipts.
fn play(session: &mut Session, choice: OrganizerChoice) -> (PeriodEvents, MaterialTickReceipts) {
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

fn economy_cash(state: &MaterialCircuitState, account: AccountId) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps money");
    };
    economy
        .book
        .cash(account)
        .expect("the account")
        .micro_units()
}

fn total_money(session: &Session) -> i128 {
    let CircuitAccounting::Monetary(economy) = &session.material().state().accounting else {
        panic!("the game keeps money");
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

/// The rule restated from the world: the retail site with the lowest id in the county of the
/// organizer's household, among the sites whose own account the book holds.
fn county_shop(session: &Session) -> AccountId {
    let config = session.material().organizer_config().expect("organizer");
    let household = config
        .collection
        .as_ref()
        .expect("the campaign collects")
        .household_principal_id;
    let state = session.material().state();
    let home = state
        .final_demand_principals
        .iter()
        .find(|principal| principal.id.as_bytes() == household)
        .map(|principal| principal.location)
        .expect("the organizer's household has a location");
    assert!(matches!(home, EconomicLocation::County(_)), "{home:?}");
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the game keeps money");
    };
    session
        .catalog()
        .merchants
        .iter()
        .filter(|row| row.role == MerchantRole::Retail && row.location == home)
        .map(|row| AccountId::Site(row.site_id))
        .filter(|account| economy.book.cash(*account).is_ok())
        .min()
        .expect("the organizer's county has a retail business")
}

/// Declare social investigation and from the masses, then serve the people; return the last
/// period's events.
fn declare_serve_the_people(session: &mut Session) -> PeriodEvents {
    for slug in [SOCIAL_INVESTIGATION, FROM_THE_MASSES_TO_THE_MASSES] {
        play(session, declare(slug));
        let outcome = session
            .material()
            .organizer_journal()
            .and_then(|journal| journal.latest())
            .map(|entries| entries.receipts[0].outcome);
        assert_eq!(outcome, Some(OrganizerOutcome::DoctrineDeclared), "{slug}");
    }
    play(session, declare(SERVE_THE_PEOPLE)).0
}

#[test]
fn serve_the_people_pays_its_price_to_a_business_of_the_county_at_the_next_opening() {
    let foundation = bail::game_foundation("national-doctrine-purchase");
    let register = opening(&foundation, 0, Dues::Taken);
    let mut session = fixture::controlled_session(foundation, register, None);
    let shop = county_shop(&session);
    let events = declare_serve_the_people(&mut session);
    let register = session.material();
    let config = register.organizer_config().expect("organizer");
    let organization = organization_account(config);
    let entries = register
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries");
    let receipt = &entries.receipts[0];
    let held = bail::organization_cash(&session);
    assert!(held >= PRICE, "the members' dues fill the account: {held}");
    assert_eq!(receipt.outcome, OrganizerOutcome::DoctrineDeclared);
    let payment = entries
        .doctrine_payment
        .as_ref()
        .expect("the declaration owes");
    assert_eq!(payment.amount_micros, PRICE);
    assert_eq!(payment.receipt_id, receipt.receipt_id);
    let act = events
        .events()
        .iter()
        .find(|event| {
            event.kind == EventKind::Act
                && event.practice
                    == Some(EventPractice::TreeNode(
                        node(SERVE_THE_PEOPLE).identity(TreeKind::Doctrine),
                    ))
        })
        .expect("the adoption act");
    assert_eq!(
        (act.cost.hours, act.cost.money_micros),
        (8, PRICE),
        "the adoption act shows the price"
    );
    let purchase = OrganizationPaymentOrder {
        organization: match organization {
            AccountId::Organization(id) => id,
            _ => unreachable!("an organization's account"),
        },
        payee: shop,
        amount: Currency::from_micro_units(PRICE),
    };
    let orders = register
        .pay_fight()
        .and_then(|section| section.orders())
        .expect("the weighing wrote the next period's orders");
    assert_eq!(
        orders.organization_payments,
        vec![purchase],
        "the price is the organization's order of the next opening"
    );
    let strike_pay: i128 = orders
        .fund_payments
        .iter()
        .map(|row| row.amount.micro_units())
        .sum();
    assert!(
        strike_pay <= held - PRICE,
        "strike pay is ordered only from what the price left: {strike_pay} of {held}"
    );

    // The next opening pays it, before any strike pay, and makes no money.
    let money = total_money(&session);
    let (_, receipts) = play(&mut session, OrganizerChoice::Reinforce);
    let [paid] = receipts.organization_payments.as_slice() else {
        panic!(
            "one organization payment: {:?}",
            receipts.organization_payments
        );
    };
    assert_eq!(paid.order, purchase);
    let transfer =
        &receipts.money_transfers[usize::try_from(paid.transfer_ordinal).expect("small")];
    assert_eq!(
        transfer.purpose,
        MoneyTransferPurpose::Cash(CashTransferPurpose::OrganizationPayment)
    );
    assert_eq!(transfer.debit.location, MoneyLocation::Cash(organization));
    assert_eq!(transfer.debit.delta.micro_units(), -PRICE);
    assert_eq!(transfer.credit.location, MoneyLocation::Cash(shop));
    assert_eq!(transfer.credit.delta.micro_units(), PRICE);
    assert!(
        receipts
            .fund_payments
            .iter()
            .all(|fund| paid.transfer_ordinal < fund.transfer_ordinal),
        "the price before strike pay"
    );
    assert_eq!(total_money(&session), money, "the payment makes no money");
}

#[test]
fn a_declaration_one_micro_short_is_refused_and_nothing_moves() {
    let foundation = bail::game_foundation("national-doctrine-purchase-short");
    let opening_cash = {
        let config = foundation.register.organizer_config().expect("organizer");
        economy_cash(foundation.register.state(), organization_account(config))
    };
    // With no dues and no collection, nothing reaches the account in the three periods of the
    // walk, so it holds one micro less than the price when serve the people resolves.
    let register = opening(&foundation, PRICE - 1 - opening_cash, Dues::Off);
    let mut session = fixture::controlled_session(foundation, register, None);
    declare_serve_the_people(&mut session);
    assert_eq!(bail::organization_cash(&session), PRICE - 1);
    let entries = session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries");
    assert_eq!(
        entries.receipts[0].outcome,
        OrganizerOutcome::DoctrineFundsShort
    );
    assert_eq!(entries.receipts[0].hours_spent, 0);
    assert_eq!(entries.doctrine_payment, None);
    let held = session
        .material()
        .organizer_state()
        .and_then(|state| state.doctrine.as_ref())
        .expect("the campaign keeps a book");
    assert!(
        held.adoptions()
            .iter()
            .all(|row| row.node != node(SERVE_THE_PEOPLE)),
        "nothing was declared"
    );
    assert!(
        session
            .material()
            .pay_fight()
            .and_then(|section| section.orders())
            .is_none_or(|orders| orders.organization_payments.is_empty()),
        "no payment is ordered"
    );
    let (_, receipts) = play(&mut session, OrganizerChoice::Reinforce);
    assert_eq!(receipts.organization_payments, vec![]);
    assert_eq!(
        bail::organization_cash(&session),
        PRICE - 1,
        "nothing moved"
    );
}
