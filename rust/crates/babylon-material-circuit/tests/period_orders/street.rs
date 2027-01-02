//! The street economy inside the close (ADR490): what is sold and taken moves whole between the accounts, the cost
//! book reads it as given without return, and no street closes as before.

use super::support::{self, Period};
use babylon_circuit_worlds::{doubled, Household, Kind, Place, Workplace};
use babylon_material_circuit::{
    self as engine, AccountId, CashTransferPurpose, FinalDemandPrincipalId, MaterialCircuitError,
    MaterialCircuitTransition, MoneyLocation, MoneyTransferPurpose, PeriodCloseInputs,
    PeriodOrders, StreetBook, StreetGroup, StreetTerms,
};
use std::collections::{BTreeMap, BTreeSet};

/// The one household of the world that opens with money.
fn buyers() -> FinalDemandPrincipalId {
    Household::Owner(Place::A).principal()
}

fn workers(kind: Kind) -> FinalDemandPrincipalId {
    let place = Place::A;
    Household::Workers(Workplace { place, kind }).principal()
}

fn group(principal: FinalDemandPrincipalId, short: i128, spends: i128) -> StreetGroup {
    StreetGroup {
        principal,
        homes: 1,
        short,
        spends,
        jailed: 0,
        spent: 0,
        earned: 0,
        took: 0,
        robbed: 0,
    }
}

/// Buyers with $40 for drugs, and farm workers who lack $50.
fn street() -> StreetBook {
    StreetBook {
        terms: StreetTerms {
            sellers_bps: 5_000,
            runners_bps: 2_500,
            selling_bps: 10_000,
            taken_bps: 2_000,
            shops_bps: 0,
        },
        groups: vec![
            group(buyers(), 0, 40_000_000),
            group(workers(Kind::Farm), 50_000_000, 0),
        ],
        runners: buyers(),
        supplier: Household::Owner(Place::B).principal(),
        shops: Vec::new(),
        jailed: Vec::new(),
        to_runners: 0,
        to_supplier: 0,
        from_shops: 0,
    }
}

fn close(
    period: &Period,
    street: Option<&StreetBook>,
) -> Result<(MaterialCircuitTransition, Option<StreetBook>), MaterialCircuitError> {
    let inputs = PeriodCloseInputs {
        street,
        standing: support::stop_on(&period.catalog).then_some(&period.standing),
        ..PeriodCloseInputs::none()
    };
    let closed =
        engine::close_material_period_with_inputs(&period.catalog, &period.state, &inputs)?;
    let after = closed.street().cloned();
    let placed = closed
        .staff_in_places_under_contracts(
            &period.catalog,
            &period.staffing,
            &period.members,
            &doubled::places(),
            &BTreeSet::new(),
            &BTreeMap::new(),
        )
        .expect("the staffing");
    Ok((
        closed.finish_with_place_staffing(&period.catalog, &placed)?,
        after,
    ))
}

#[test]
fn what_is_sold_and_taken_moves_whole_between_the_accounts() {
    let period = support::opening(&support::fund_world());
    let (closed, after) = close(&period, Some(&street())).expect("the close");
    let moved: Vec<_> = closed
        .money_transfers
        .iter()
        .filter_map(|row| match row.purpose {
            MoneyTransferPurpose::Cash(
                purpose @ (CashTransferPurpose::StreetSale | CashTransferPurpose::Theft),
            ) => Some((
                purpose,
                row.debit.location,
                row.credit.location,
                row.credit.delta,
            )),
            _ => None,
        })
        .collect();
    let purse = |principal| MoneyLocation::Cash(AccountId::Household(principal));
    let (sale, theft) = (CashTransferPurpose::StreetSale, CashTransferPurpose::Theft);
    let farm = purse(workers(Kind::Farm));
    let outside = purse(Household::Owner(Place::B).principal());
    // The buyers run the trade too, so their quarter of the $40 stays with them. A fifth of the $30 the workers
    // still lack is taken from two homes, half of it from their own.
    assert_eq!(moved.len(), 3, "{moved:?}");
    for row in [
        (sale, purse(buyers()), farm, support::dollars(20)),
        (sale, purse(buyers()), outside, support::dollars(10)),
        (theft, purse(buyers()), farm, support::dollars(3)),
    ] {
        assert!(moved.contains(&row), "{row:?} in {moved:?}");
    }
    let after = after.expect("the street");
    assert_eq!(after.groups[1].earned, 20_000_000);
    assert_eq!(after.groups[1].took, 6_000_000);
    let statement = |principal| {
        let account = AccountId::Household(principal);
        let row = closed.income.iter().find(|row| row.account == account);
        row.expect("the household's statement").statement.clone()
    };
    assert_eq!(statement(buyers()).gift_expense, support::dollars(33));
    let farm = statement(workers(Kind::Farm));
    assert_eq!(farm.gift_income, support::dollars(23));
}

#[test]
fn no_street_closes_as_before() {
    let period = support::opening(&support::fund_world());
    let (none, street) = close(&period, None).expect("the close");
    assert_eq!(street, None);
    let old = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    assert_eq!(format!("{none:?}"), format!("{:?}", old.transition));
}

#[test]
fn a_street_that_names_no_account_is_refused() {
    let period = support::opening(&support::fund_world());
    let mut street = street();
    street.groups[1].principal = FinalDemandPrincipalId::from_bytes([42; 32]);
    assert_eq!(
        close(&period, Some(&street)).err(),
        Some(MaterialCircuitError::StreetInvariant)
    );
}
