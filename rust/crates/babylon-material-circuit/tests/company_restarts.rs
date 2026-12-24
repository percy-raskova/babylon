//! A company holds back what its stopped plants asked of it before it pays its shareholders (ADR464).
//!
//! The fixture is the doubled world at the restart's figures. The businesses of place A belong to one company, whose
//! one shareholder is the household that owned them.

use babylon_circuit_worlds::doubled;
use babylon_circuit_worlds::{Household, Kind, Place, ShockBook, Workplace, World};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, AdjustmentReceipt, AdjustmentRule, CapitalAccount, CashAccount,
    CircuitAccounting, CompanyId, CompanyPayoutPolicy, HeldForRestartReceipt, HistoricalCostBook,
    MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition, MonetaryBook, PlaceStaffing,
    PoolMembers, StaffingState, StopHold, WorkplaceStanding, WorkplaceStandingRow,
};

const COMPANY: AccountId = AccountId::Company(company());

const fn company() -> CompanyId {
    CompanyId::from_bytes([90; 32])
}

fn shareholder() -> AccountId {
    AccountId::Household(Household::Owner(Place::A).principal())
}

fn money(micro_units: i128) -> Currency {
    Currency::from_micro_units(micro_units)
}

/// The world, with every business of place A in the hands of the company. It holds nothing at the opening.
fn world_with_a_company() -> (World, MaterialCatalog, MaterialCircuitState) {
    let mut world = World::scene();
    world.rules = World::switches_at(world.scale).to_vec();
    world.rules.push(AdjustmentRule::CompaniesPassOn);
    let figures = ShockBook::default().figures(1);
    let mut definition = doubled::catalog_of(&world, &figures, &world.rules)
        .expect("the catalog")
        .into_definition();
    definition.company_payouts = vec![CompanyPayoutPolicy {
        company: company(),
        earnings_bps: 10_000,
        claims: vec![(shareholder(), 1)],
    }];
    if let Some(policy) = definition.market_clearing.as_mut() {
        policy.company_restart_return_bps = Some(1_000);
    }
    let catalog = MaterialCatalog::try_new(definition).expect("a catalog with a company");
    let mut state = doubled::opening_state_of(&world).expect("the opening");
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the opening is monetary");
    };
    for claim in &mut economy.financial.ownership {
        if claim.beneficiary == shareholder() {
            claim.beneficiary = COMPANY;
        }
    }
    let mut book = economy.book.snapshot();
    book.accounts.push(CashAccount {
        id: COMPANY,
        cash: money(0),
    });
    economy.book = MonetaryBook::from_snapshot(book).expect("a book with the company");
    let mut costs = economy.costs.snapshot();
    for row in &mut costs.equity {
        if row.owner == shareholder() {
            row.owner = COMPANY;
        }
    }
    costs.accounts.push(CapitalAccount {
        account: COMPANY,
        opening_capital: money(0),
        retained_earnings: money(0),
        contributed_capital: money(0),
    });
    economy.costs = HistoricalCostBook::from_snapshot(costs).expect("costs with the company");
    (world, catalog, state)
}

/// A period closed, and the people of each workplace as it opens the next.
struct Closed {
    transition: MaterialCircuitTransition,
    placed: PlaceStaffing,
}

fn close(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    (staffing, members): (&StaffingState, &[PoolMembers]),
    standing: &WorkplaceStanding,
) -> Closed {
    let closed = engine::close_material_period_with_standing(catalog, state, standing)
        .expect("the period closes");
    let placed = closed
        .staff_in_places(catalog, staffing, members, &doubled::places())
        .expect("staffing in places");
    let transition = closed
        .finish_with_place_staffing(catalog, &placed)
        .expect("the next period opens");
    Closed { transition, placed }
}

/// The first two closes, where the clinic of place A asked the company for `asks` dollars at the close before them.
fn two_closes(asks: u64) -> [MaterialCircuitTransition; 2] {
    let (world, catalog, state) = world_with_a_company();
    let standing = WorkplaceStanding::from_rows(vec![WorkplaceStandingRow {
        site_id: Workplace {
            place: Place::A,
            kind: Kind::Clinic,
        }
        .site_id(),
        hold: StopHold::Free,
        periods_since_work: 0,
        quiet_periods: 0,
        restart_asks: asks,
    }])
    .expect("one row");
    let staffing = doubled::staffing_of(&world).expect("staffing").1;
    let members = doubled::pool_members_of(&world).expect("members");
    let first = close(&catalog, &state, (&staffing, &members), &standing);
    let kept = &first.placed.standing;
    assert!(
        kept.rows().iter().all(|row| row.restart_asks == 0),
        "the clinic works, so it asks nothing for the next close"
    );
    let people = (&first.placed.state, first.placed.members.as_slice());
    let second = close(&catalog, &first.transition.state, people, kept);
    [first.transition, second.transition]
}

fn paid_out(closed: &MaterialCircuitTransition) -> i128 {
    closed
        .company_distributions
        .iter()
        .map(|row| row.paid.micro_units())
        .sum()
}

fn cash(closed: &MaterialCircuitTransition, account: AccountId) -> i128 {
    let CircuitAccounting::Monetary(economy) = &closed.state.accounting else {
        panic!("the state is monetary");
    };
    economy
        .book
        .cash(account)
        .expect("an account")
        .micro_units()
}

fn held(closed: &MaterialCircuitTransition) -> Vec<HeldForRestartReceipt> {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::HeldForRestart(row) => Some(*row),
            _ => None,
        })
        .collect()
}

#[test]
fn a_company_holds_back_what_a_plant_asked_and_pays_out_the_rest() {
    let [plain, _] = two_closes(0);
    assert_eq!(held(&plain), []);
    assert_eq!(cash(&plain, COMPANY), 0, "it passes on all it was paid");
    let whole = paid_out(&plain);
    assert!(whole > 1_000_000, "{whole}");

    let [one, _] = two_closes(1);
    let row = held(&one)[0];
    assert_eq!((row.company, row.plants), (company(), 1));
    assert_eq!((row.asked, row.held), (money(1_000_000), money(1_000_000)));
    assert_eq!(row.put_in, money(0));
    // The dollar stays the company's own, and its shareholder has a dollar less: no money is lost between turns.
    assert_eq!(cash(&one, COMPANY), 1_000_000);
    assert_eq!(
        cash(&one, shareholder()),
        cash(&plain, shareholder()) - 1_000_000
    );
    assert_eq!(paid_out(&one), whole - 1_000_000);

    // A plant that asks more than the company has: all of it is held, and nothing is paid out.
    let [all, _] = two_closes(1_000_000_000);
    assert_eq!(held(&all)[0].held, money(whole));
    assert_eq!((cash(&all, COMPANY), paid_out(&all)), (whole, 0));
}

#[test]
fn what_no_plant_took_is_paid_out_at_the_next_close() {
    let [first, second] = two_closes(1);
    assert_eq!(cash(&first, COMPANY), 1_000_000);
    // The clinic asked nothing at that close, so nothing is held at the next and the dollar is paid out with the rest.
    assert_eq!(held(&second), []);
    assert_eq!(cash(&second, COMPANY), 0);
    let earned: i128 = second
        .distributions
        .iter()
        .filter(|row| row.beneficiary == COMPANY)
        .map(|row| row.paid.micro_units())
        .sum();
    assert_eq!(paid_out(&second), earned + 1_000_000);
}
