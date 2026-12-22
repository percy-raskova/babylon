//! The money a doctrine declaration pays (PER-409): the business it buys from, what the
//! organization's account can spend on it, and the order that moves the price at the next opening.
//!
//! A node with a money price (serve the people, closed cells) is space and supplies the
//! organization buys in its own county with no goods handed over. The declaration owes the price
//! in the period it resolves (`OrganizerPeriodJournalEntries::doctrine_payment`); the pay fight's
//! weighing of that close writes it among the next period's orders as one
//! `OrganizationPaymentOrder`, which the next opening pays with the period's bail and before any
//! strike pay. The weighing reserves it: each fund's strike pay has only what the organization
//! holds after the period's own payments.
use std::collections::BTreeMap;

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::{DomesticCounty, EconomicLocation};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitState, MerchantRole,
    OrganizationAccountId, OrganizationPaymentOrder,
};
use babylon_practice_contract::{OrganizerConfig, OrganizerPeriodJournal};

use super::organization_meeting;
use super::MaterialWorldError;
use super::PayFightRegister;

/// The organization's home county: the location of the household its collection mandate names,
/// the organizer's own, which the state carries as a final-demand principal with its location.
/// None where the campaign names no such household or the household lives in no county.
#[must_use]
pub(super) fn home_county(
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
) -> Option<DomesticCounty> {
    let collection = config.collection.as_ref()?;
    state
        .final_demand_principals
        .iter()
        .find(|principal| principal.id.as_bytes() == collection.household_principal_id)
        .and_then(|principal| match principal.location {
            EconomicLocation::County(county) => Some(county),
            EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_) => None,
        })
}

/// The business a doctrine declaration's money price pays, by a rule that reads only the world:
/// the retail merchant site with the lowest id whose location is the organization's home county
/// ([`home_county`]) and whose own account the monetary book holds.
///
/// A retail merchant is the catalog's one clean business tag for a shop that sells to the public,
/// the kind of business an organization rents a room and buys supplies from. The payment buys no
/// goods: it is a gift in the cost book, as bail is.
///
/// None where the campaign gives the organization no account, where the world keeps no money,
/// where the household has no county, or where no retail site of that county has an account:
/// then nothing can be paid, and [`funds`] gives the declaration nothing to spend.
#[must_use]
pub(super) fn payee(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
) -> Option<AccountId> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return None;
    };
    let home = EconomicLocation::County(home_county(state, config)?);
    catalog
        .merchants
        .iter()
        .filter(|merchant| merchant.role == MerchantRole::Retail && merchant.location == home)
        .map(|merchant| AccountId::Site(merchant.site_id))
        .filter(|account| economy.book.cash(*account).is_ok())
        .min()
}

/// What a declaration of this period can spend (PER-409): what the organization's account holds
/// after the close, the meeting's own figure (`organization_meeting::support_funds`), where the
/// world can carry the payment to a business; nothing otherwise.
///
/// Nothing is already claimed from the account at this point of the period: the orders of the
/// last weighing (last period's bail, purchase and strike pay) were paid at this period's opening,
/// before the close the cash is read after, and the meeting's bail of this period resolves after
/// the practice. The meeting's support pays from what the declaration left
/// (`resolve_organization_period`), so the declaration and the bail together never pass the cash.
///
/// # Errors
/// `Wire` for an organization account the book does not hold.
pub(super) fn funds(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
    pay_fight: Option<&PayFightRegister>,
) -> Result<i128, MaterialWorldError> {
    if payee(catalog, state, config).is_none() {
        return Ok(0);
    }
    organization_meeting::support_funds(state, config, pay_fight)
}

/// The order that pays the price the declaration of `period` owes, to [`payee`]. None where the
/// period declared no node with a money price.
///
/// # Errors
/// `Wire` for a payment the world cannot carry: no payee, or a payer that is not the campaign's
/// organization account. [`funds`] gives a declaration nothing in such a world, so a payment
/// there is a broken journal.
pub(super) fn order(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    config: Option<&OrganizerConfig>,
    journal: Option<&OrganizerPeriodJournal>,
    period: u64,
) -> Result<Option<OrganizationPaymentOrder>, MaterialWorldError> {
    let Some(payment) = journal
        .and_then(OrganizerPeriodJournal::latest)
        .filter(|entries| entries.period == period)
        .and_then(|entries| entries.doctrine_payment.as_ref())
    else {
        return Ok(None);
    };
    let config = config.ok_or(MaterialWorldError::Wire)?;
    let account = config
        .collection
        .as_ref()
        .map(|collection| collection.organization_account_id);
    if account != Some(payment.payer_account_id) || payment.amount_micros <= 0 {
        return Err(MaterialWorldError::Wire);
    }
    let payee = payee(catalog, state, config).ok_or(MaterialWorldError::Wire)?;
    Ok(Some(OrganizationPaymentOrder {
        organization: OrganizationAccountId::from_bytes(payment.payer_account_id),
        payee,
        amount: Currency::from_micro_units(payment.amount_micros),
    }))
}

/// `rows` as the weighing takes them: in increasing order of organization and payee, one row for
/// each pair, the amounts of a pair summed exactly.
///
/// Bail pays a public account and a purchase a site's; a filing's fee (`campaign_fee`) pays the
/// county's account, which bail may also pay, and the sum keeps the rows valid when they do.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn merged(
    rows: impl IntoIterator<Item = OrganizationPaymentOrder>,
) -> Result<Vec<OrganizationPaymentOrder>, MaterialWorldError> {
    let mut sums: BTreeMap<(OrganizationAccountId, AccountId), i128> = BTreeMap::new();
    for row in rows {
        let sum = sums.entry((row.organization, row.payee)).or_insert(0);
        *sum = sum
            .checked_add(row.amount.micro_units())
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(sums
        .into_iter()
        .map(|((organization, payee), amount)| OrganizationPaymentOrder {
            organization,
            payee,
            amount: Currency::from_micro_units(amount),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use babylon_material_circuit::{PublicAccountId, SiteId};

    use super::*;

    fn row(organization: u8, payee: AccountId, micros: i128) -> OrganizationPaymentOrder {
        OrganizationPaymentOrder {
            organization: OrganizationAccountId::from_bytes([organization; 32]),
            payee,
            amount: Currency::from_micro_units(micros),
        }
    }

    #[test]
    fn rows_merge_in_key_order_and_a_shared_payee_is_one_exact_row() {
        let county = AccountId::Public(PublicAccountId::from_bytes([9; 32]));
        let shop = AccountId::Site(SiteId::from_bytes([5; 32]));
        let rows = merged([
            row(7, shop, 200_000_000),
            row(7, county, 192_000_000),
            row(3, shop, 1),
        ])
        .expect("small sums");
        let keys: Vec<_> = rows
            .iter()
            .map(|row| (row.organization, row.payee))
            .collect();
        let mut sorted = keys.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(keys, sorted, "increasing order of organization and payee");
        assert_eq!(rows.len(), 3);
        assert_eq!(
            merged([row(7, shop, 200_000_000), row(7, shop, 3)]).expect("small sums"),
            vec![row(7, shop, 200_000_003)],
            "two payments to one payee are one row of their exact sum"
        );
        assert_eq!(
            merged([row(7, shop, i128::MAX), row(7, shop, 1)]),
            Err(MaterialWorldError::Arithmetic)
        );
    }
}
