//! A place votes its offices' budgets at the close of each year's last period (ADR331 G8).
use super::{grant_returns, service_support, support};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::QcewOwnership as Owner;
use babylon_material_circuit::{
    CapacityRow, GrantOpening, LaborCapacityRow, LaborCompensation, MaterialCatalog,
    MaterialCircuitState, MaterialCircuitTransition, MemberLaborCapacityRow, PeriodCloseInputs,
    PublicTransferTreatment as Treatment,
};

/// The grant tests' two places with an office each, whose machines and crews stand as they are in every period.
struct Year {
    catalog: MaterialCatalog,
    state: MaterialCircuitState,
    roster: GrantOpening,
    hours: Vec<LaborCapacityRow>,
    crews: Vec<MemberLaborCapacityRow>,
}

impl Year {
    fn open() -> Self {
        let (catalog, state, roster) = grant_returns::fixture();
        Self::of(catalog, state, roster)
    }

    /// Wayne's own case: the county's municipal office keeps an account of its own, which the county fills.
    fn with_a_city_office() -> Self {
        let (catalog, state) = grant_returns::municipal_budget(1);
        let roster = GrantOpening::capture(
            grant_returns::public(2),
            &grant_returns::money(&state).financial,
            [(service_support::account(0), grant_returns::place(0))],
            [(
                support::site(1),
                grant_returns::place(0),
                Some(Owner::LocalGovernment),
            )],
        )
        .expect("a county and its city office");
        Self::of(catalog, state, roster)
    }

    fn of(catalog: MaterialCatalog, mut state: MaterialCircuitState, roster: GrantOpening) -> Self {
        let last = state.capacities.iter().map(|row| row.period).max();
        let last = last.expect("machines");
        let machines: Vec<CapacityRow> = state
            .capacities
            .iter()
            .filter(|row| row.period == last)
            .cloned()
            .collect();
        for period in last + 1..=30 {
            let more = machines.iter().cloned();
            state
                .capacities
                .extend(more.map(|row| CapacityRow { period, ..row }));
        }
        state
            .capacities
            .sort_by_key(|row| (row.process_id, row.site_id, row.period));
        let hours = state.labor.clone();
        let crews = grant_returns::books(&mut state).member_labor.clone();
        Self {
            catalog,
            state,
            roster,
            hours,
            crews,
        }
    }

    /// Closes one period with the places' roster or without it.
    fn close(&self, votes: bool) -> MaterialCircuitTransition {
        let inputs = PeriodCloseInputs {
            grant_opening: votes.then_some(&self.roster),
            ..PeriodCloseInputs::none()
        };
        let closed = babylon_material_circuit::close_material_period_with_inputs(
            &self.catalog,
            &self.state,
            &inputs,
        )
        .expect("the period closes");
        let period = closed.next_period();
        let first = self.hours.iter().map(|row| row.period).min();
        let first = first.expect("hours");
        let hours = self.hours.iter().filter(|row| row.period == first);
        let crews = self.crews.iter().filter(|row| row.period == first);
        closed
            .finish_with_workforce(
                &self.catalog,
                hours
                    .map(|row| LaborCapacityRow {
                        period,
                        ..row.clone()
                    })
                    .collect(),
                crews
                    .map(|row| MemberLaborCapacityRow {
                        period,
                        ..row.clone()
                    })
                    .collect(),
            )
            .expect("the next period opens")
    }

    fn play_to(&mut self, period: u64) {
        while self.state.period < period {
            self.state = self.close(true).state;
        }
    }
}

/// The offices' amounts as their places set them, in the rows' order.
fn amounts(state: &MaterialCircuitState) -> Vec<i128> {
    grant_returns::money(state)
        .financial
        .public_allocations
        .iter()
        .filter(|row| row.treatment == Treatment::ProviderOperatingGrant)
        .map(|row| row.amount_per_period.micro_units())
        .collect()
}

/// The first office's crew paid `hour` an hour from here on.
fn raise_pay(state: &mut MaterialCircuitState, hour: Currency) {
    let office = support::site(1);
    for terms in &mut grant_returns::books(state).employment {
        if terms.site_id == office {
            terms.compensation = LaborCompensation::Wage(hour);
        }
    }
}

/// What the first office's plan costs above its fees, as `state` stands.
fn first_office_costs(year: &Year, state: &MaterialCircuitState) -> i128 {
    let rows = babylon_material_circuit::office_costs(&year.catalog, state)
        .expect("the offices' plans read");
    rows[0].costs.micro_units() - rows[0].fees.micro_units()
}

#[test]
fn an_office_is_voted_what_its_plan_costs_at_the_years_end_and_at_no_other_close() {
    let mut year = Year::open();
    // Two hours a period at this rate cost a little more than the four people served bring in fees.
    raise_pay(&mut year.state, grant_returns::cash(4_000_100));
    for period in 2..=13 {
        year.play_to(period);
        assert_eq!(amounts(&year.state), [100, 100], "opening period {period}");
    }
    let voted = year.close(true);
    let cost = first_office_costs(&year, &voted.state);
    assert_eq!(cost, 200, "its pay less its fees");
    // The second office has no plan, so it has no figures to vote on.
    assert_eq!(amounts(&voted.state), [cost, 100]);
    assert_eq!(
        grant_returns::money(&voted.state)
            .book
            .total_cash_and_reserves(),
        grant_returns::money(&year.state)
            .book
            .total_cash_and_reserves(),
        "a vote moves no money"
    );
    let bytes =
        babylon_material_circuit::encode_material_circuit_state(&year.catalog, &voted.state)
            .expect("saved");
    let reopened = babylon_material_circuit::decode_material_circuit_state(&year.catalog, &bytes)
        .expect("reopened");
    assert_eq!(reopened, voted.state);
}

#[test]
fn a_world_without_the_places_roster_never_votes() {
    let mut year = Year::open();
    raise_pay(&mut year.state, grant_returns::cash(4_000_100));
    year.play_to(13);
    assert_eq!(amounts(&year.close(false).state), [100, 100]);
}

#[test]
fn a_city_offices_vote_moves_its_countys_grant_with_it_and_leaves_the_force_its_own_row() {
    let mut year = Year::with_a_city_office();
    raise_pay(&mut year.state, grant_returns::cash(4_000_100));
    year.play_to(13);
    let rows = |state: &MaterialCircuitState, kind: Treatment| -> Vec<i128> {
        let rows = &grant_returns::money(state).financial.public_allocations;
        rows.iter()
            .filter(|row| row.treatment == kind)
            .map(|row| row.amount_per_period.micro_units())
            .collect()
    };
    assert_eq!(rows(&year.state, Treatment::CityOfficeGrant), [100]);
    let voted = year.close(true).state;
    // Of the 200 its plan costs above its fees, the force's own payroll pays 20.
    assert_eq!(rows(&voted, Treatment::ProviderOperatingGrant), [180]);
    assert_eq!(rows(&voted, Treatment::CityOfficeGrant), [180]);
    assert_eq!(rows(&voted, Treatment::AgencyPayroll), [20]);
}
