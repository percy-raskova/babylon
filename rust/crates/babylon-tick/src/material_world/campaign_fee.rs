//! The fee a filing pays (MCL 46.411; elections and government design B.6, F.3 step 3): the payee,
//! what the organization's account can spend on it, and the order that moves it at the next
//! opening.
//!
//! A candidacy for the county's Commission pays the county clerk $100. The filing owes the fee in
//! the period it resolves (`OrganizerPeriodJournalEntries::campaign_payment`); the pay fight's
//! weighing of that close writes it among the next period's orders as one
//! `OrganizationPaymentOrder`, with the period's bail, before any strike pay. It is an
//! organization payment, as bail is, so no cash purpose is added.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, MaterialCircuitState, OrganizationAccountId, OrganizationPaymentOrder,
    PublicAccountId,
};
use babylon_practice_contract::{
    CountyReviewConfig, OrganizerChoice, OrganizerConfig, OrganizerPeriodJournal,
};

use super::organization_meeting;
use super::MaterialWorldError;
use super::PayFightRegister;

/// The account a filing's fee pays: the county's own, the account of the county review whose
/// county the campaign's election terms name. None where the campaign holds no election, or the
/// world keeps no county review of that county: then nothing can be paid, and [`funds`] gives a
/// filing nothing to spend.
#[must_use]
pub(super) fn payee(
    config: &OrganizerConfig,
    county: Option<&CountyReviewConfig>,
) -> Option<AccountId> {
    let terms = config.election.as_ref()?;
    let county = county.filter(|county| Some(county.county) == terms.county())?;
    Some(AccountId::Public(PublicAccountId::from_bytes(
        county.public_account_id,
    )))
}

/// Whether `choice` pays the fee, and so reads the fee's funds.
#[must_use]
pub(super) const fn pays_fee(choice: OrganizerChoice) -> bool {
    matches!(choice, OrganizerChoice::FileCandidacy { .. })
}

/// What a filing of this period can spend: what the organization's account holds after the close,
/// the meeting's own figure (`organization_meeting::support_funds`), where the county's account
/// can take the fee; nothing otherwise. The meeting's support pays from what the filing left.
///
/// # Errors
/// `Wire` for an organization account the book does not hold.
pub(super) fn funds(
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
    pay_fight: Option<&PayFightRegister>,
    county: Option<&CountyReviewConfig>,
) -> Result<i128, MaterialWorldError> {
    if payee(config, county).is_none() {
        return Ok(0);
    }
    organization_meeting::support_funds(state, config, pay_fight)
}

/// The order that pays the fee the filing of `period` owes, to [`payee`]. None where the period
/// filed nothing.
///
/// # Errors
/// `Wire` for a payment the world cannot carry: no payee, or a payer that is not the campaign's
/// organization account. [`funds`] gives a filing nothing in such a world, so a payment there is
/// a broken journal.
pub(super) fn order(
    config: Option<&OrganizerConfig>,
    journal: Option<&OrganizerPeriodJournal>,
    county: Option<&CountyReviewConfig>,
    period: u64,
) -> Result<Option<OrganizationPaymentOrder>, MaterialWorldError> {
    let Some(payment) = journal
        .and_then(OrganizerPeriodJournal::latest)
        .filter(|entries| entries.period == period)
        .and_then(|entries| entries.campaign_payment.as_ref())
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
    let payee = payee(config, county).ok_or(MaterialWorldError::Wire)?;
    Ok(Some(OrganizationPaymentOrder {
        organization: OrganizationAccountId::from_bytes(payment.payer_account_id),
        payee,
        amount: Currency::from_micro_units(payment.amount_micros),
    }))
}
