//! Homes and rent inside the close (ADR430): rent moves whole from tenants to a landlord and on to its owner,
//! a rent strike's money is held apart, and no homes close as before.

use super::support::{self, Period, ORGANIZATION};
use babylon_circuit_worlds::{doubled, Household, Kind, Place, Workplace};
use babylon_material_circuit::{
    self as engine, AccountId, CashTransferPurpose, FinalDemandPrincipalId, HomeOwners,
    HomesAfterTerms, HomesBook, HomesGroup, HomesLandlord, HomesTenancy, HomesTerms, HomesWaiting,
    LandlordDecided, MaterialCircuitError, MaterialCircuitTransition, MoneyLocation,
    MoneyTransferPurpose, OrganizationAccountId, PeriodCloseInputs, PeriodOrders, StrikeEnd,
};
use std::collections::BTreeSet;

const STRIKE: OrganizationAccountId = OrganizationAccountId::from_bytes([41; 32]);

/// The one household of the world that opens with money, and one that opens with none.
fn tenants() -> FinalDemandPrincipalId {
    Household::Owner(Place::A).principal()
}

fn owner() -> FinalDemandPrincipalId {
    Household::Workers(Workplace {
        place: Place::A,
        kind: Kind::Farm,
    })
    .principal()
}

fn landlord() -> AccountId {
    AccountId::Organization(ORGANIZATION)
}

fn period() -> Period {
    let mut period = support::opening(&support::fund_world());
    period.state = support::with_organization(&period.state, ORGANIZATION, support::dollars(0));
    period.state = support::with_organization(&period.state, STRIKE, support::dollars(0));
    period
}

/// Three homes, two of them let at $20 to a group of four households, `striking` of them on rent strike.
fn homes(striking: u64) -> HomesBook {
    HomesBook {
        terms: HomesTerms {
            removals: 1,
            rent_share_bps: 5_000,
            catch_up_bps: 5_000,
            strike_cut_bps: 1_000,
            court_periods: 3,
            lender_periods: 3,
            meeting_homes: 12,
            officer_hours: 4,
            neighbor_hours: 2,
            after: HomesAfterTerms::default(),
        },
        groups: vec![HomesGroup {
            principal: tenants(),
            households: 4,
            owned: 2,
            unhoused: 0,
            waiting: HomesWaiting::default(),
            out_of_work: (0, 1),
            wages: 0,
            money: 0,
        }],
        landlords: vec![HomesLandlord {
            account: ORGANIZATION,
            strike_account: STRIKE,
            lender: None,
            owners: vec![(owner(), 1)],
            homes: 3,
            asking: 20_000_000,
            sitting: 20_000_000,
            floor: 1_000_000,
            mortgage: 0,
            reserve: 4_000_000,
            missed: 0,
            receiver: false,
            strike_periods: 0,
            decided: LandlordDecided::default(),
            tenants: vec![HomesTenancy {
                group: 0,
                homes: 2,
                committee: striking,
                striking,
                ..HomesTenancy::default()
            }],
            cash: 0,
            collected: 0,
            taken: 0,
            new_filings: 0,
            new_orders: 0,
            evicted: 0,
            turned_away: 0,
            stood_empty: 0,
            bought: 0,
            closed_bps: 0,
            open_empty: 0,
            strike_end: StrikeEnd::None,
        }],
        owners: HomeOwners::default(),
        door: None,
        taking_in: 0,
    }
}

fn close(
    period: &Period,
    homes: Option<&HomesBook>,
) -> Result<(MaterialCircuitTransition, Option<HomesBook>), MaterialCircuitError> {
    let inputs = PeriodCloseInputs {
        homes,
        standing: support::stop_on(&period.catalog).then_some(&period.standing),
        ..PeriodCloseInputs::none()
    };
    let closed =
        engine::close_material_period_with_inputs(&period.catalog, &period.state, &inputs)?;
    let after = closed.homes().cloned();
    let placed = closed
        .staff_in_places_under_contracts(
            &period.catalog,
            &period.staffing,
            &period.members,
            &doubled::places(),
            &BTreeSet::new(),
            &std::collections::BTreeMap::new(),
        )
        .expect("the staffing");
    Ok((
        closed.finish_with_place_staffing(&period.catalog, &placed)?,
        after,
    ))
}

#[test]
fn rent_goes_to_the_landlord_and_on_to_its_owner() {
    let (closed, after) = close(&period(), Some(&homes(0))).expect("the close");
    let moved: Vec<_> = closed
        .money_transfers
        .iter()
        .filter_map(|row| match row.purpose {
            MoneyTransferPurpose::Cash(
                purpose @ (CashTransferPurpose::Rent | CashTransferPurpose::RentTake),
            ) => Some((
                purpose,
                row.debit.location,
                row.credit.location,
                row.credit.delta,
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        moved,
        vec![
            (
                CashTransferPurpose::Rent,
                MoneyLocation::Cash(AccountId::Household(tenants())),
                MoneyLocation::Cash(landlord()),
                support::dollars(40)
            ),
            (
                CashTransferPurpose::RentTake,
                MoneyLocation::Cash(landlord()),
                MoneyLocation::Cash(AccountId::Household(owner())),
                support::dollars(36)
            ),
        ]
    );
    assert_eq!(
        support::cash(&closed.state, landlord()),
        support::dollars(4)
    );
    assert_eq!(after.expect("the homes").landlords[0].cash, 4_000_000);
    // The books: the landlord lived off property, and paid its owner out of it.
    let book = closed
        .income
        .iter()
        .find(|row| row.account == landlord())
        .expect("the landlord's statement");
    assert_eq!(book.statement.distribution_income, support::dollars(40));
    assert_eq!(book.distributions_paid, support::dollars(36));
    assert_eq!(book.statement.gift_income, support::dollars(0));
}

#[test]
fn a_rent_strikes_money_is_held_apart() {
    let (closed, _) = close(&period(), Some(&homes(1))).expect("the close");
    let strike = AccountId::Organization(STRIKE);
    assert_eq!(support::cash(&closed.state, strike), support::dollars(20));
    assert_eq!(
        support::cash(&closed.state, landlord()),
        support::dollars(4)
    );
}

#[test]
fn no_homes_close_as_before() {
    let period = period();
    let (none, homes) = close(&period, None).expect("the close");
    assert_eq!(homes, None);
    let old = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    assert_eq!(format!("{none:?}"), format!("{:?}", old.transition));
}

#[test]
fn homes_that_do_not_add_up_are_refused() {
    let refused = Some(MaterialCircuitError::HousingInvariant);
    let period = period();
    let mut more_let_than_homes = homes(0);
    more_let_than_homes.landlords[0].homes = 1;
    let mut no_account = homes(0);
    no_account.landlords[0].account = OrganizationAccountId::from_bytes([42; 32]);
    for homes in [more_let_than_homes, no_account] {
        assert_eq!(close(&period, Some(&homes)).err(), refused);
    }
}
