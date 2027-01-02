//! Real close controls for gift ownership, scarce work and delayed household food.

use crate::Currency;
use babylon_material_circuit::AccountId;
use babylon_material_circuit::AidOutcome;
use babylon_material_circuit::AidResolveInput;
use babylon_material_circuit::AidTransport;
use babylon_material_circuit::CashAccount;
use babylon_material_circuit::CashTransferPurpose;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::FinalDemandPrincipal;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::HistoricalCostBook;
use babylon_material_circuit::HouseholdCohort;
use babylon_material_circuit::HouseholdConsumptionReceipt;
use babylon_material_circuit::HouseholdKind;
use babylon_material_circuit::HouseholdNeed;
use babylon_material_circuit::HouseholdNeedBasis;
use babylon_material_circuit::HouseholdStock;
use babylon_material_circuit::HouseholdTimeAccounting;
use babylon_material_circuit::HouseholdTimeBasis;
use babylon_material_circuit::HouseholdTimeBook;
use babylon_material_circuit::HouseholdTimeCommitment;
use babylon_material_circuit::HouseholdTimePolicy;
use babylon_material_circuit::HouseholdUnmetTimeBurden;
use babylon_material_circuit::InstitutionLocation;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitError;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::MaterialCircuitTransition;
use babylon_material_circuit::MonetaryBook;
use babylon_material_circuit::MoneyLocation;
use babylon_material_circuit::MoneyTransferPurpose;
use babylon_material_circuit::OrderId;
use babylon_material_circuit::OrganizationAccountId;
use babylon_material_circuit::StockCarryingValue;
use babylon_material_circuit::{AidMandate, AidReceiving};

fn recipient() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([76; 32])
}
fn aid_opening(routed: bool) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = crate::opening();
    let mut catalog = catalog.into_definition();
    state.final_demand_principals.push(FinalDemandPrincipal {
        id: recipient(),
        location: state.final_demand_principals[0].location,
    });
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("monetary control");
    };
    let rows = economy
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    rows.household_purchases[0].enabled = false;
    rows.households.push(HouseholdCohort {
        principal_id: recipient(),
        kind: HouseholdKind::Ordinary,
        households: 1,
        persons: 1,
    });
    rows.household_stocks.push(HouseholdStock {
        principal_id: recipient(),
        good_id: crate::good(2),
        unit_id: crate::units(),
        quantity: 0,
    });
    catalog.household_needs.push(HouseholdNeed {
        principal_id: recipient(),
        good_id: crate::good(2),
        unit_id: crate::units(),
        basis: HouseholdNeedBasis::Persons,
        units_per_basis: 1,
    });
    let mut recipient_purchase = rows.household_purchases[0].clone();
    recipient_purchase.principal_id = recipient();
    recipient_purchase.enabled = false;
    rows.household_purchases.push(recipient_purchase);
    let mut cash = economy.book.snapshot();
    cash.accounts.push(CashAccount {
        id: AccountId::Household(recipient()),
        cash: crate::money(0),
    });
    economy.book =
        MonetaryBook::from_snapshot(cash).expect("the snapshot admits the derived value");
    let mut stocks = economy.costs.snapshot().stocks;
    stocks.push(StockCarryingValue {
        owner: AccountId::Household(recipient()),
        good_id: crate::good(2),
        unit_id: crate::units(),
        amount: crate::money(0),
    });
    economy.costs = HistoricalCostBook::open(&economy.book, stocks, vec![], vec![], vec![])
        .expect("the fixture opens the authored source");
    catalog.household_time_policy = [crate::household(), recipient()]
        .into_iter()
        .map(|principal_id| HouseholdTimePolicy {
            principal_id,
            labor_unit_id: crate::hours(),
            eligible_persons: if principal_id == crate::household() {
                4
            } else {
                1
            },
            hours_per_eligible_person: 8,
            protected: HouseholdTimeCommitment {
                basis: HouseholdTimeBasis::Households,
                hours_per_basis: 2,
            },
            routine_provisioning: HouseholdTimeCommitment {
                basis: HouseholdTimeBasis::Households,
                hours_per_basis: 3,
            },
            unmet_burdens: vec![HouseholdUnmetTimeBurden {
                good_id: crate::good(2),
                unit_id: crate::units(),
                hours_per_unmet_unit: 5,
            }],
            hours_without_a_home: 0,
        })
        .collect();
    economy.household_time = HouseholdTimeAccounting::Modeled(HouseholdTimeBook::default());
    catalog.aid_mandates = vec![mandate(routed)];
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    (catalog, state)
}
fn input(quantity: u64) -> AidResolveInput {
    AidResolveInput {
        mandate_id: [91; 32],
        source_hash: [92; 32],
        admitted_period: 0,
        donor_actor: 10,
        recipient_actor: 20,
        quantity,
        cash: crate::money(6),
    }
}
fn close_aid(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    inputs: &[AidResolveInput],
) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
    babylon_material_circuit::advance_material_circuit_with_aid(catalog, state, inputs)
}
fn consumed(
    rows: &MaterialCircuitTransition,
    principal: FinalDemandPrincipalId,
) -> &HouseholdConsumptionReceipt {
    rows.household_consumption
        .iter()
        .find(|r| r.principal_id == principal)
        .expect("the fixture holds the searched element")
}

#[test]
fn local_gift_conserves_cash_and_basis_without_a_sale_and_debits_actual_time() {
    let (catalog, state) = aid_opening(false);
    let before = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("the canonical material state encodes");
    let ordinary = close_aid(&catalog, &state, &[]).expect("the fixture closes the pending aid");
    let gifted =
        close_aid(&catalog, &state, &[input(2)]).expect("the fixture closes the pending aid");
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
            .expect("the canonical material state encodes"),
        before
    );
    assert_eq!(consumed(&ordinary, recipient()).consumed_quantity, 0);
    assert_eq!(consumed(&gifted, recipient()).consumed_quantity, 1);
    assert_eq!(consumed(&gifted, crate::household()).consumed_quantity, 4);
    let grant = gifted
        .aid
        .iter()
        .find(|r| r.outcome == AidOutcome::Granted)
        .expect("the fixture holds the searched element");
    assert_eq!(
        (
            grant.quantity,
            grant.carrying_amount,
            grant.cash_amount,
            grant.contribution_hours
        ),
        (2, crate::money(8), crate::money(0), 4)
    );
    assert_eq!(
        crate::economy(&gifted.state)
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        crate::economy(&state)
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow")
    );
    assert_eq!(
        crate::economy(&gifted.state)
            .book
            .cash(AccountId::Household(recipient()))
            .expect("the fixture book holds the payer account"),
        crate::money(6)
    );
    let donor = gifted
        .income
        .iter()
        .find(|r| r.account == AccountId::Household(crate::household()))
        .expect("the fixture holds the searched element");
    let receiver = gifted
        .income
        .iter()
        .find(|r| r.account == AccountId::Household(recipient()))
        .expect("the fixture holds the searched element");
    assert_eq!(donor.statement.gift_expense, crate::money(14));
    assert_eq!(receiver.statement.gift_income, crate::money(14));
    assert_eq!(receiver.statement.sales, crate::money(0));
    assert_eq!(receiver.statement.public_transfer_income, crate::money(0));
    assert_eq!(crate::economy(&gifted.state).aid.freight.len(), 0);
    let HouseholdTimeAccounting::Modeled(time) = &crate::economy(&gifted.state).household_time
    else {
        panic!("modeled");
    };
    assert_eq!(time.contributions[0].contribution.hours, 4);
    let restarted = babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &babylon_material_circuit::encode_material_circuit_state(&catalog, &gifted.state)
            .expect("the canonical material state encodes"),
    )
    .expect("the canonical material bytes decode");
    assert_eq!(restarted, gifted.state);
    assert_eq!(
        close_aid(
            &catalog,
            &babylon_material_circuit::decode_material_circuit_state(&catalog, &before)
                .expect("the canonical material bytes decode"),
            &[input(2)]
        )
        .expect("the fixture closes the pending aid"),
        gifted
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a conformance scenario builds its whole fixture and asserts the full trajectory in one test"
)]
fn routed_gift_shares_commercial_capacity_and_grants_only_after_actual_arrival() {
    let (catalog, mut state) = aid_opening(true);
    let total = crate::economy(&state)
        .book
        .total_cash_and_reserves()
        .expect("the fixture book totals without overflow");
    let CircuitAccounting::Monetary(accounts) = &mut state.accounting else {
        panic!("monetary");
    };
    let mut cash = accounts.book.snapshot();
    // Both workplaces still fund their full payroll. The retailer then has six
    // spendable units and can reserve two real purchases at the supplier quote.
    cash.accounts
        .iter_mut()
        .find(|a| a.id == AccountId::Site(crate::site(2)))
        .expect("the fixture holds the searched element")
        .cash = crate::money(10);
    cash.accounts
        .iter_mut()
        .find(|a| a.id == AccountId::Site(crate::site(3)))
        .expect("the fixture holds the searched element")
        .cash = crate::money(10);
    accounts.book =
        MonetaryBook::from_snapshot(cash).expect("the snapshot admits the derived value");
    accounts.costs = HistoricalCostBook::open(
        &accounts.book,
        accounts.costs.snapshot().stocks,
        vec![],
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
    assert_eq!(
        accounts
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        total
    );
    crate::recurring_mut(&mut state)
        .replenishment
        .iter_mut()
        .find(|r| r.buyer_site_id == crate::site(3))
        .expect("the fixture holds the searched element")
        .target_stock = 6;
    state
        .corridor_capacities
        .iter_mut()
        .filter(|r| r.corridor_id == crate::corridor(2))
        .for_each(|r| r.available_grams = 2);
    let first =
        close_aid(&catalog, &state, &[input(2)]).expect("the fixture closes the pending aid");
    assert_eq!(consumed(&first, recipient()).consumed_quantity, 0);
    assert_ne!(first.dispatches.len(), 0);
    let commercial = first
        .procurement
        .iter()
        .find(|r| r.buyer_site_id == crate::site(3))
        .expect("the fixture holds the searched element");
    assert_eq!(
        (
            commercial.desired_quantity,
            commercial.admitted_quantity,
            commercial.unit_price
        ),
        (2, 2, crate::money(3))
    );
    assert_eq!(
        first
            .member_labor_use
            .iter()
            .map(|r| r.attended_hours)
            .sum::<u64>(),
        16
    );
    assert_eq!(
        crate::economy(&first.state)
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        total
    );
    let dispatch = first
        .aid
        .iter()
        .find(|r| r.outcome == AidOutcome::Dispatched)
        .expect("the fixture holds the searched element");
    assert_eq!(dispatch.quantity, 1);
    assert_eq!(
        first
            .dispatches
            .iter()
            .filter(|r| r.route_id == crate::route(2))
            .map(|r| r.quantity)
            .sum::<u64>(),
        1
    );
    assert_eq!(dispatch.contribution_hours, 2);
    let cash_grant = first
        .aid
        .iter()
        .find(|row| row.outcome == AidOutcome::CashGranted)
        .expect("original dispatch cash grant");
    assert_eq!(
        cash_grant.cash_amount,
        crate::money(6),
        "selected cash is independent of the one dispatched food unit"
    );
    assert_eq!(cash_grant.period, 1);
    assert_eq!(cash_grant.dispatch_period, 1);
    assert!(
        first
            .aid
            .iter()
            .any(|row| row.outcome == AidOutcome::Unshipped
                && row.quantity == 1
                && row.cash_amount == crate::money(0)),
        "unshipped food ends without a cash refund"
    );

    assert_eq!(
        crate::economy(&first.state)
            .book
            .cash(AccountId::Household(recipient()))
            .expect("the fixture book holds the payer account"),
        crate::money(6)
    );
    let restored = babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
            .expect("the canonical material state encodes"),
    )
    .expect("the canonical material bytes decode");
    let second = close_aid(&catalog, &restored, &[]).expect("the fixture closes the pending aid");
    assert_eq!(consumed(&second, recipient()).consumed_quantity, 1);
    assert_eq!(
        crate::economy(&second.state)
            .book
            .cash(AccountId::Household(recipient()))
            .expect("the fixture book holds the payer account"),
        crate::money(6)
    );
    assert_eq!(crate::economy(&second.state).aid.freight.len(), 0);
    assert_eq!(crate::economy(&second.state).aid.freight.len(), 0);
    assert!(second
        .aid
        .iter()
        .any(|r| r.outcome == AidOutcome::Granted && r.quantity == 1 && r.contribution_hours == 0));
}

#[test]
fn physical_loss_preserves_settled_cash_and_never_grants_phantom_food() {
    let (catalog, state) = aid_opening(true);
    let mut catalog = catalog.into_definition();
    catalog
        .route_stages
        .iter_mut()
        .find(|r| r.route_id == crate::route(2))
        .expect("the fixture holds the searched element")
        .loss_ppm = 1_000_000;
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    let first =
        close_aid(&catalog, &state, &[input(2)]).expect("the fixture closes the pending aid");
    let second =
        close_aid(&catalog, &first.state, &[]).expect("the fixture closes the pending aid");
    assert_eq!(consumed(&second, recipient()).consumed_quantity, 0);
    assert_eq!(
        crate::economy(&second.state)
            .book
            .cash(AccountId::Household(recipient()))
            .expect("the fixture book holds the payer account"),
        crate::money(6)
    );
    assert!(second.aid.iter().any(|r| r.outcome == AidOutcome::Lost));
    assert!(
        !second
            .money_transfers
            .iter()
            .any(|r| r.purpose == MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)),
        "food loss must neither revoke settled cash nor make another transfer"
    );
    assert_eq!(crate::economy(&second.state).aid.freight.len(), 0);
}

#[test]
fn generic_residual_protects_own_food_and_shared_actor_aliases_cannot_double_spend() {
    let (catalog, state) = aid_opening(false);
    let mut catalog = catalog.into_definition();
    let mut second = catalog.aid_mandates[0].clone();
    second.id = [93; 32];
    second.donor_actor = 11;
    catalog.aid_mandates.push(second);
    let catalog = MaterialCatalog::try_new(catalog).expect("valid catalog");
    let mut alias = input(2);
    alias.mandate_id = [93; 32];
    alias.donor_actor = 11;
    let result = close_aid(&catalog, &state, &[input(2), alias])
        .expect("the fixture closes the pending aid");
    assert_eq!(consumed(&result, crate::household()).consumed_quantity, 4);
    assert_eq!(
        result
            .aid
            .iter()
            .filter(|r| r.outcome == AidOutcome::Granted)
            .map(|r| r.quantity)
            .sum::<u64>(),
        3
    );
    assert_eq!(
        result
            .aid_contributions
            .iter()
            .map(|r| r.hours)
            .sum::<u64>(),
        6
    );
    assert_eq!(
        crate::economy(&result.state)
            .book
            .cash(AccountId::Household(recipient()))
            .expect("the fixture book holds the payer account"),
        crate::money(12) // Two independently selected cash gifts of six.
    );
}

#[test]
fn stale_changed_duplicate_and_uncaptured_aid_refuse_atomically() {
    let (catalog, state) = aid_opening(false);
    let before = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("the canonical material state encodes");
    assert!(close_aid(&catalog, &state, &[input(2)]).is_ok());
    let mut stale_input = input(2);
    stale_input.admitted_period = 1;
    assert_eq!(
        close_aid(&catalog, &state, &[stale_input]),
        Err(MaterialCircuitError::PeriodInvariant)
    );
    let mut changed = input(2);
    changed.source_hash = [94; 32];
    assert_eq!(
        close_aid(&catalog, &state, &[changed]),
        Err(MaterialCircuitError::AidAuthority)
    );
    assert_eq!(
        close_aid(&catalog, &state, &[input(2), input(2)]),
        Err(MaterialCircuitError::AidAuthority)
    );
    let mut absent = input(2);
    absent.mandate_id = [95; 32];
    assert_eq!(
        close_aid(&catalog, &state, &[absent]),
        Err(MaterialCircuitError::AidAuthority)
    );
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
            .expect("the canonical material state encodes"),
        before
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "a conformance scenario builds its whole fixture and asserts the full trajectory in one test"
)]
fn real_organization_funds_pay_gift_cash_while_household_goods_keep_their_owner() {
    let (catalog, mut state) = aid_opening(false);
    let total = crate::economy(&state)
        .book
        .total_cash_and_reserves()
        .expect("the fixture book totals without overflow");
    let payer = AccountId::Organization(OrganizationAccountId::from_bytes([96; 32]));
    let CircuitAccounting::Monetary(accounts) = &mut state.accounting else {
        panic!("monetary");
    };
    let mut snapshot = accounts.book.snapshot();
    snapshot
        .accounts
        .iter_mut()
        .find(|a| a.id == AccountId::Site(crate::site(3)))
        .expect("the fixture holds the searched element")
        .cash = crate::money(2);
    snapshot
        .accounts
        .iter_mut()
        .find(|a| a.id == AccountId::Household(crate::household()))
        .expect("the fixture holds the searched element")
        .cash = crate::money(6);
    snapshot.accounts.push(CashAccount {
        id: payer,
        cash: crate::money(0),
    });
    accounts.book =
        MonetaryBook::from_snapshot(snapshot).expect("the snapshot admits the derived value");
    accounts
        .book
        .transfer_cash(
            AccountId::Household(crate::household()),
            payer,
            crate::money(6),
            CashTransferPurpose::MutualAid,
        )
        .expect("the fixture transfer stays funded");
    let mut definition = catalog.into_definition();
    definition.aid_mandates[0].payer = payer;
    let catalog = MaterialCatalog::try_new(definition).expect("valid catalog");
    accounts.costs = HistoricalCostBook::open(
        &accounts.book,
        accounts.costs.snapshot().stocks,
        vec![],
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
    assert_eq!(
        accounts
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        total
    );
    // A cash namespace alone is not authenticated institution geography.
    assert_eq!(
        close_aid(&catalog, &state, &[input(4)]),
        Err(MaterialCircuitError::FinancialInvariant)
    );
    let location = state
        .final_demand_principals
        .iter()
        .find(|p| p.id == crate::household())
        .expect("the fixture holds the searched element")
        .location;
    let CircuitAccounting::Monetary(accounts) = &mut state.accounting else {
        panic!("monetary");
    };
    accounts.financial.locations.push(InstitutionLocation {
        account: payer,
        location,
    });
    let donor_account = AccountId::Household(crate::household());
    let after_funding = crate::economy(&state)
        .book
        .cash(donor_account)
        .expect("the fixture book holds the payer account");
    assert_eq!(after_funding, crate::money(0));
    // Food is independent. The existing six cash units partially settle the
    // selected eight; the remaining two end without reservation or retry.
    let mut selected = input(4);
    selected.cash = crate::money(8);
    let result = close_aid(&catalog, &state, &[selected]).expect("independent partial settlement");
    assert!(result
        .aid
        .iter()
        .any(|row| row.outcome == AidOutcome::CashRequested && row.cash_amount == crate::money(8)));
    assert!(result
        .aid
        .iter()
        .any(|row| row.outcome == AidOutcome::CashGranted && row.cash_amount == crate::money(6)));
    let continued = close_aid(&catalog, &result.state, &[]).expect("ordinary continuation");
    assert!(
        continued.aid.is_empty(),
        "no automatic cash remainder retry"
    );
    assert!(continued
        .money_transfers
        .iter()
        .all(|row| row.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)));
    let mut unfunded = input(0);
    unfunded.admitted_period = 1;
    unfunded.cash = crate::money(2);
    let attempted = close_aid(&catalog, &result.state, &[unfunded])
        .expect("new explicit unfunded cash attempt");
    assert!(attempted
        .aid
        .iter()
        .any(|row| row.outcome == AidOutcome::CashUnfunded && row.cash_amount == crate::money(0)));
    assert!(attempted
        .money_transfers
        .iter()
        .all(|row| row.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)));
    let donor_postings = result
        .money_transfers
        .iter()
        .flat_map(|row| [&row.debit, &row.credit]);
    let closing_cash = donor_postings
        .filter(|posting| posting.location == MoneyLocation::Cash(donor_account))
        .try_fold(after_funding.micro_units(), |cash, posting| {
            cash.checked_add(posting.delta.micro_units())
        })
        .expect("the fixture input satisfies the fallible conversion");
    let paid_wages = result
        .money_transfers
        .iter()
        .filter(|row| matches!(row.purpose, MoneyTransferPurpose::WagePayment(_)))
        .filter(|row| row.credit.location == MoneyLocation::Cash(donor_account))
        .try_fold(0_i128, |paid, row| {
            paid.checked_add(row.credit.delta.micro_units())
        })
        .expect("the fixture input satisfies the fallible conversion");
    // Site 3 has only two cash units after the conserved opening redistribution.
    // Actual payroll is 4 + 8 + 2; unfunded attendance cannot mint the other two.
    assert_eq!(paid_wages, crate::money(14).micro_units());
    assert_eq!(closing_cash, after_funding.micro_units() + paid_wages);
    assert!(result
        .money_transfers
        .iter()
        .filter(|row| matches!(
            row.purpose,
            MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)
        ))
        .flat_map(|row| [&row.debit, &row.credit])
        .all(|posting| posting.location != MoneyLocation::Cash(donor_account)));
    assert_eq!(
        crate::economy(&result.state)
            .book
            .cash(payer)
            .expect("the fixture book holds the payer account"),
        crate::money(0)
    );
    assert_eq!(
        crate::economy(&result.state)
            .book
            .cash(AccountId::Household(crate::household()))
            .expect("the fixture book holds the payer account"),
        Currency::from_micro_units(closing_cash)
    );
    assert_eq!(
        crate::economy(&result.state)
            .book
            .cash(AccountId::Household(recipient()))
            .expect("the fixture book holds the payer account"),
        crate::money(6)
    );
    let organization = result
        .income
        .iter()
        .find(|r| r.account == payer)
        .expect("the fixture holds the searched element");
    let donor = result
        .income
        .iter()
        .find(|r| r.account == AccountId::Household(crate::household()))
        .expect("the fixture holds the searched element");
    assert_eq!(organization.statement.gift_expense, crate::money(6));
    assert_eq!(donor.statement.gift_expense, crate::money(16)); // Four requested units now dispatch independently of six cash.
    assert!(result.aid.iter().all(|r| r.payer == payer));
    assert_eq!(
        crate::economy(&result.state)
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        total
    );
}

fn mandate(routed: bool) -> AidMandate {
    AidMandate {
        id: [91; 32],
        source_hash: [92; 32],
        donor_actor: 10,
        donor_contributor_id: 100,
        recipient_actor: 20,
        payer: AccountId::Household(crate::household()),
        donor: crate::household(),
        recipient: recipient(),
        good_id: crate::good(2),
        unit_id: crate::units(),
        labor_unit_id: crate::hours(),
        hours_per_unit: 2,
        maximum_quantity: 4,
        maximum_cash: crate::money(30),
        initial_quantity: 1,
        initial_cash: crate::money(0),
        food_receiving: AidReceiving::Accept,
        cash_receiving: AidReceiving::Accept,
        transport: if routed {
            AidTransport::Routed {
                route_id: crate::route(2),
                from_node_id: crate::node(2),
                to_node_id: crate::node(3),
            }
        } else {
            AidTransport::Local
        },
    }
}

#[test]
fn serialized_pending_gift_refuses_invented_arrival_cash_owner_and_principal() {
    let (catalog, opening) = aid_opening(true);
    let first =
        close_aid(&catalog, &opening, &[input(2)]).expect("the fixture closes the pending aid");
    let before = babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
        .expect("the canonical material state encodes");
    let mut wrong_arrival = first.state.clone();
    let CircuitAccounting::Monetary(accounts) = &mut wrong_arrival.accounting else {
        panic!("monetary");
    };
    accounts.aid.freight[0].stage_arrival_period += 1;
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &wrong_arrival),
        Err(MaterialCircuitError::AidInvariant)
    );
    let mut wrong_owner = first.state.clone();
    let CircuitAccounting::Monetary(accounts) = &mut wrong_owner.accounting else {
        panic!("monetary");
    };
    accounts.aid.freight[0].donor = recipient();
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &wrong_owner),
        Err(MaterialCircuitError::AidInvariant)
    );
    let mut wrong_principal = first.state.clone();
    let CircuitAccounting::Monetary(accounts) = &mut wrong_principal.accounting else {
        panic!("monetary");
    };
    accounts.aid.freight[0].commitment_id = OrderId::from_bytes([97; 32]);
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &wrong_principal),
        Err(MaterialCircuitError::AidInvariant)
    );
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &before)
            .expect("the canonical material bytes decode"),
        first.state
    );
    let mut trailing = before;
    trailing.push(0);
    assert!(babylon_material_circuit::decode_material_circuit_state(&catalog, &trailing).is_err());
}

#[test]
fn pending_physical_gift_refuses_quantity_above_captured_cap() {
    let (catalog, opening) = aid_opening(true);
    let first = close_aid(&catalog, &opening, &[input(2)]).expect("pending gift closes");
    let before = first.state.clone();
    let mut invented = before.clone();
    let CircuitAccounting::Monetary(economy) = &mut invented.accounting else {
        panic!("monetary fixture");
    };
    let lot = &mut economy.aid.freight[0];
    let mandate = catalog
        .aid_mandates
        .iter()
        .find(|row| row.id == lot.mandate_id)
        .expect("captured mandate");
    lot.quantity = mandate.maximum_quantity + 1;
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &invented),
        Err(MaterialCircuitError::AidInvariant)
    );
    assert_eq!(first.state, before);
}

#[test]
fn donor_own_food_need_is_protected_even_when_requested_time_and_cash_are_available() {
    let (catalog, mut state) = aid_opening(false);
    let CircuitAccounting::Monetary(accounts) = &mut state.accounting else {
        panic!("monetary");
    };
    accounts
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .household_stocks[0]
        .quantity = 5;
    let result =
        close_aid(&catalog, &state, &[input(2)]).expect("the fixture closes the pending aid");
    assert_eq!(consumed(&result, crate::household()).consumed_quantity, 4);
    assert_eq!(consumed(&result, crate::household()).unmet_quantity, 0);
    let grant = result
        .aid
        .iter()
        .find(|r| r.outcome == AidOutcome::Granted)
        .expect("the fixture holds the searched element");
    assert_eq!(grant.quantity, 1);
    assert_eq!(grant.carrying_amount, crate::money(6));
    assert!(result
        .aid
        .iter()
        .any(|r| r.outcome == AidOutcome::Unshipped && r.quantity == 1));
}

#[test]
fn physical_control_refuses_authored_aid() {
    let (catalog, mut state) = aid_opening(false);
    let mut definition = catalog.into_definition();
    definition.household_time_policy.clear();
    definition.household_needs.clear();
    let catalog = MaterialCatalog::try_new(definition).expect("catalog remains valid");
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    economy.recurring = None;
    economy.household_time = HouseholdTimeAccounting::NotModeled;
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &state).err(),
        Some(MaterialCircuitError::AidInvariant)
    );
    state.accounting = CircuitAccounting::PhysicalControl;
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &state).err(),
        Some(MaterialCircuitError::AidInvariant)
    );
}

#[test]
fn independent_cash_leg_needs_no_food_route_and_food_leg_needs_no_payer_account() {
    let (catalog, opening) = aid_opening(true);
    let mut definition = catalog.into_definition();
    definition.aid_mandates[0].transport = AidTransport::Routed {
        route_id: crate::route(99),
        from_node_id: crate::node(98),
        to_node_id: crate::node(99),
    };
    let cash_catalog =
        MaterialCatalog::try_new(definition).expect("cash-only capture preserves identity");
    let cash = close_aid(&cash_catalog, &opening, &[input(0)])
        .expect("cash-only aid does not require food route wiring");
    assert_eq!(consumed(&cash, recipient()).consumed_quantity, 0);
    assert!(cash
        .aid
        .iter()
        .any(|row| row.outcome == AidOutcome::CashGranted && row.cash_amount == crate::money(6)));
    assert!(
        cash.aid_contributions.is_empty(),
        "cash transfer alone performs no food labor"
    );
    let (catalog, opening) = aid_opening(false);
    let mut definition = catalog.into_definition();
    definition.aid_mandates[0].payer =
        AccountId::Organization(OrganizationAccountId::from_bytes([98; 32]));
    let food_catalog =
        MaterialCatalog::try_new(definition).expect("food authority remains captured");
    let mut request = input(2);
    request.cash = crate::money(0);
    let food = close_aid(&food_catalog, &opening, &[request])
        .expect("stock-only food requires no payer account");
    assert_eq!(consumed(&food, recipient()).consumed_quantity, 1);
    assert!(food
        .money_transfers
        .iter()
        .all(|row| row.purpose != MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid)));
    assert_eq!(
        food.aid_contributions
            .iter()
            .map(|row| row.hours)
            .sum::<u64>(),
        4
    );
}

#[test]
fn independent_receiving_refusal_preserves_the_other_selected_leg() {
    for refuse_food in [true, false] {
        let (catalog, opening) = aid_opening(false);
        let mut definition = catalog.into_definition();
        if refuse_food {
            definition.aid_mandates[0].food_receiving = AidReceiving::Refuse;
        } else {
            definition.aid_mandates[0].cash_receiving = AidReceiving::Refuse;
        }
        let catalog = MaterialCatalog::try_new(definition).expect("separate receiving terms");
        let result =
            close_aid(&catalog, &opening, &[input(2)]).expect("receiving refusal is per leg");
        assert_eq!(
            consumed(&result, recipient()).consumed_quantity,
            u64::from(!refuse_food)
        );
        assert_eq!(
            crate::economy(&result.state)
                .book
                .cash(AccountId::Household(recipient()))
                .expect("recipient cash"),
            crate::money(if refuse_food { 6 } else { 0 })
        );
        assert_eq!(
            crate::economy(&result.state)
                .book
                .total_cash_and_reserves()
                .expect("closing cash"),
            crate::economy(&opening)
                .book
                .total_cash_and_reserves()
                .expect("opening cash")
        );
    }
}
