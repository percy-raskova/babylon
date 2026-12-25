//! The support of the tests of the orders: the opening of a period, the engine's own entries, and a world with an
//! organization's account.

use babylon_circuit_worlds::{doubled, Runner, World};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, AdjustmentRule, CashAccount, CircuitAccounting, HistoricalCostBook,
    InstitutionLocation, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    MaterialCircuitTransition, MonetaryBook, OrderedCloseError, OrganizationAccountId,
    PeriodOrders, PlaceStaffing, PlaceStaffingError, PoolMembers, SiteId, StaffingState,
    StockCover, UnitId, WorkplaceStanding,
};
use std::collections::BTreeSet;

/// The account of the one organization the tests open: slot 0 of Task 2's `organization_account`.
pub(crate) const ORGANIZATION: OrganizationAccountId = OrganizationAccountId::from_bytes([40; 32]);

/// The opening of one period and everything a close and its staffing read.
pub(crate) struct Period {
    pub world: World,
    pub catalog: MaterialCatalog,
    pub state: MaterialCircuitState,
    pub staffing: StaffingState,
    pub members: Vec<PoolMembers>,
    pub standing: WorkplaceStanding,
}

/// A refusal of one step, by where it came from.
#[derive(Debug, PartialEq)]
pub(crate) enum Refused {
    Close(OrderedCloseError),
    Place(PlaceStaffingError),
    Finish(MaterialCircuitError),
}

/// A closed, staffed and finished period.
pub(crate) struct Closed {
    pub transition: MaterialCircuitTransition,
    pub placed: PlaceStaffing,
    /// What each workplace's machines wore in the period.
    pub wear: Vec<(SiteId, Currency)>,
    /// What each maker sold from goods made before the period.
    pub sold_from_stock: Vec<(SiteId, StockCover)>,
}

/// `dollars` of money, in the engine's micro-units.
pub(crate) fn dollars(amount: i128) -> Currency {
    Currency::from_micro_units(amount * 1_000_000)
}

/// Period 1 of a world: `doubled::opening_state_of`, `staffing_of`, `pool_members_of`, `catalog_of(world,
/// &world.opening_figures(), &world.rules)`, `WorkplaceStanding::opening()`.
pub(crate) fn opening(world: &World) -> Period {
    Period {
        world: world.clone(),
        catalog: doubled::catalog_of(world, &world.opening_figures(), &world.rules)
            .expect("the world's catalog"),
        state: doubled::opening_state_of(world).expect("the world's opening"),
        staffing: doubled::staffing_of(world).expect("the world's staffing").1,
        members: doubled::pool_members_of(world).expect("the world's members"),
        standing: WorkplaceStanding::opening(),
    }
}

/// The opening of the runner's next period: its state, staffing, members, standing, and the catalog
/// `doubled::catalog_of(runner.world(), &runner.shocks().figures(p), &runner.rules_at(p))`, p = next period.
pub(crate) fn of_runner(runner: &Runner) -> Period {
    let next = runner.next_period();
    Period {
        world: runner.world().clone(),
        catalog: doubled::catalog_of(
            runner.world(),
            &runner.shocks().figures(next),
            &runner.rules_at(next),
        )
        .expect("the runner's catalog"),
        state: runner.state().clone(),
        staffing: runner.staffing().clone(),
        members: runner.members().to_vec(),
        standing: runner.standing().clone(),
    }
}

/// `World { rules: vec![AdjustmentRule::SeekingInPlace], ..World::scene() }`: the fight's worlds staff in place.
pub(crate) fn fund_world() -> World {
    World {
        rules: vec![AdjustmentRule::SeekingInPlace],
        ..World::scene()
    }
}

/// Whether the period's catalog asks for the stop rule, which then needs its memory.
pub(crate) fn stop_on(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.adjustments.contains(&AdjustmentRule::StopWithoutPay))
}

/// The same state with one more cash account, `Organization(account)` holding `cash`, its location, and the cost
/// book opened again from the new book. Only for an opening state: asserts period 1 and no purchase or shift in
/// the book.
pub(crate) fn with_organization(
    state: &MaterialCircuitState,
    account: OrganizationAccountId,
    cash: Currency,
) -> MaterialCircuitState {
    assert_eq!(state.period, 1, "only an opening state is given an account");
    let mut state = state.clone();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the world holds money");
    };
    let mut snapshot = economy.book.snapshot();
    assert!(
        snapshot.purchases.is_empty() && snapshot.shifts.is_empty(),
        "an opening book holds no purchase and no shift"
    );
    snapshot.accounts.push(CashAccount {
        id: AccountId::Organization(account),
        cash,
    });
    economy.book = MonetaryBook::open(snapshot.accounts).expect("the book opens with the account");
    let costs = economy.costs.snapshot();
    economy.costs = HistoricalCostBook::open(
        &economy.book,
        costs.stocks,
        costs.freight,
        costs.equity,
        costs.equipment,
    )
    .expect("the cost book opens again");
    let treasury = economy
        .financial
        .locations
        .iter()
        .find(|row| matches!(row.account, AccountId::Public(_)))
        .expect("the world has a public account with a location")
        .location;
    economy.financial.locations.push(InstitutionLocation {
        account: AccountId::Organization(account),
        location: treasury,
    });
    economy.financial.locations.sort_by_key(|row| row.account);
    state
}

/// The new entry (standing `Some` when the catalog asks for the stop rule), then `staff_in_places` and
/// `finish_with_place_staffing`.
pub(crate) fn close(period: &Period, orders: &PeriodOrders) -> Result<Closed, Refused> {
    close_under_contracts(period, orders, &BTreeSet::new())
}

/// `close`, where a contract covers each workplace and unit of `contracted` (PF11).
pub(crate) fn close_under_contracts(
    period: &Period,
    orders: &PeriodOrders,
    contracted: &BTreeSet<(SiteId, UnitId)>,
) -> Result<Closed, Refused> {
    let standing = stop_on(&period.catalog).then_some(&period.standing);
    let closed =
        engine::close_material_period_with_orders(&period.catalog, &period.state, standing, orders)
            .map_err(Refused::Close)?;
    let placed = closed
        .staff_in_places_under_contracts(
            &period.catalog,
            &period.staffing,
            &period.members,
            &doubled::places(),
            contracted,
            &std::collections::BTreeMap::new(),
        )
        .map_err(Refused::Place)?;
    let transition = closed
        .finish_with_place_staffing(&period.catalog, &placed)
        .map_err(Refused::Finish)?;
    Ok(Closed {
        wear: transition
            .equipment_wear
            .iter()
            .map(|row| (row.site_id, row.transferred))
            .collect(),
        sold_from_stock: engine::sold_from_stock(&period.catalog, &transition)
            .expect("the plans' processes are the catalog's"),
        transition,
        placed,
    })
}

/// The opening after `closed`: its state, `placed.state`, `placed.members`, `placed.standing`, same catalog.
pub(crate) fn next(period: &Period, closed: &Closed) -> Period {
    Period {
        world: period.world.clone(),
        catalog: period.catalog.clone(),
        state: closed.transition.state.clone(),
        staffing: closed.placed.state.clone(),
        members: closed.placed.members.clone(),
        standing: closed.placed.standing.clone(),
    }
}

/// The cash of an account in a state.
pub(crate) fn cash(state: &MaterialCircuitState, account: AccountId) -> Currency {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world holds money");
    };
    economy
        .book
        .cash(account)
        .expect("the account is in the book")
}
