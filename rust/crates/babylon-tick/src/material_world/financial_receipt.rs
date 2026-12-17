//! Authenticated public/ownership evidence and matched cash postings.
use super::MaterialWorldError;
use super::ReceiptCursor;

use super::monetary_receipt;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CapitalContributionReceipt, CashTransferPurpose,
    CompanyDistributionReceipt, CompanyId, ContributionId, DistributionReceipt,
    MaterialCircuitTransition, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
    PublicAccountId, PublicBudgetReceipt, PublicProgramReceipt, PublicTransferTreatment, SiteId,
    TaxBasis, TaxReceipt,
};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;
type Result<T> = StdResult<T, MaterialWorldError>;
fn write_account(out: &mut Vec<u8>, id: AccountId) {
    let (tag, bytes) = monetary_receipt::account_parts(id);
    out.push(tag);
    out.extend_from_slice(&bytes);
}
fn read_account(c: &mut ReceiptCursor<'_>) -> Result<AccountId> {
    let [tag] = c.take()?;
    monetary_receipt::account(tag, c.take()?)
}
fn money(c: &mut ReceiptCursor<'_>) -> Result<Currency> {
    Ok(Currency::from_micro_units(i128::from_be_bytes(c.take()?)))
}

pub(super) const COMPANY_BYTES: usize = 8 + 32 + 33 + 2 * 16 + 4 * 16;
pub(super) fn encode_companies(
    rows: &[CompanyDistributionReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for row in rows {
        if row.period != tick {
            return Err(MaterialWorldError::Wire);
        }
        out.extend_from_slice(&row.period.to_be_bytes());
        out.extend_from_slice(&row.company.as_bytes());
        write_account(out, row.beneficiary);
        for value in [row.weight, row.total_weight] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        for amount in [
            row.eligible_earnings,
            row.protected_contributions,
            row.declared,
            row.paid,
        ] {
            out.extend_from_slice(&amount.micro_units().to_be_bytes());
        }
    }
    Ok(())
}
pub(super) fn decode_company(
    c: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<CompanyDistributionReceipt> {
    let period = c.u64()?;
    if period != tick {
        return Err(MaterialWorldError::Wire);
    }
    Ok(CompanyDistributionReceipt {
        period,
        company: CompanyId::from_bytes(c.take()?),
        beneficiary: read_account(c)?,
        weight: u128::from_be_bytes(c.take()?),
        total_weight: u128::from_be_bytes(c.take()?),
        eligible_earnings: money(c)?,
        protected_contributions: money(c)?,
        declared: money(c)?,
        paid: money(c)?,
    })
}
pub(super) const PUBLIC_BUDGETS_BYTES: usize = 126;
pub(super) fn encode_public_budgets(
    rows: &[PublicBudgetReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for r in rows {
        r.validate().map_err(|_| MaterialWorldError::Wire)?;
        if r.period != tick {
            return Err(MaterialWorldError::Wire);
        }
        out.extend_from_slice(&r.period.to_be_bytes());
        out.extend_from_slice(&r.public_account.as_bytes());
        write_account(out, r.recipient);
        out.push(r.treatment as u8);
        out.extend_from_slice(&r.priority.to_be_bytes());
        out.extend_from_slice(&r.requested.micro_units().to_be_bytes());
        out.extend_from_slice(&r.paid.micro_units().to_be_bytes());
        out.extend_from_slice(&r.unfunded.micro_units().to_be_bytes());
    }
    Ok(())
}
pub(super) fn decode_public_budgets(
    c: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<PublicBudgetReceipt> {
    let r = PublicBudgetReceipt {
        period: c.u64()?,
        public_account: PublicAccountId::from_bytes(c.take()?),
        recipient: read_account(c)?,
        treatment: match c.take::<1>()? {
            [1] => PublicTransferTreatment::HouseholdIncomeSupport,
            [2] => PublicTransferTreatment::ProviderOperatingGrant,
            [3] => PublicTransferTreatment::AgencyAppropriation,
            [4] => PublicTransferTreatment::AgencyPayroll,
            _ => return Err(MaterialWorldError::Wire),
        },
        priority: u32::from_be_bytes(c.take()?),
        requested: money(c)?,
        paid: money(c)?,
        unfunded: money(c)?,
    };
    r.validate().map_err(|_| MaterialWorldError::Wire)?;
    if r.period != tick {
        return Err(MaterialWorldError::Wire);
    }
    Ok(r)
}
pub(super) const TAXES_BYTES: usize = 140;
pub(super) fn encode_taxes(rows: &[TaxReceipt], tick: u64, out: &mut Vec<u8>) -> Result<()> {
    for r in rows {
        r.validate().map_err(|_| MaterialWorldError::Wire)?;
        if r.period != tick {
            return Err(MaterialWorldError::Wire);
        }
        out.extend_from_slice(&r.period.to_be_bytes());
        write_account(out, r.payer);
        out.extend_from_slice(&r.public_recipient.as_bytes());
        out.push(r.basis as u8);
        out.extend_from_slice(&r.rate_bps.to_be_bytes());
        out.extend_from_slice(&r.taxable_amount.micro_units().to_be_bytes());
        out.extend_from_slice(&r.assessed.micro_units().to_be_bytes());
        out.extend_from_slice(&r.collected.micro_units().to_be_bytes());
        out.extend_from_slice(&r.uncollected.micro_units().to_be_bytes());
    }
    Ok(())
}
pub(super) fn decode_taxes(c: &mut ReceiptCursor<'_>, tick: u64) -> Result<TaxReceipt> {
    let r = TaxReceipt {
        period: c.u64()?,
        payer: read_account(c)?,
        public_recipient: PublicAccountId::from_bytes(c.take()?),
        basis: match c.take::<1>()? {
            [1] => TaxBasis::WageIncome,
            [2] => TaxBasis::PositiveOperatingIncome,
            _ => return Err(MaterialWorldError::Wire),
        },
        rate_bps: u16::from_be_bytes(c.take()?),
        taxable_amount: money(c)?,
        assessed: money(c)?,
        collected: money(c)?,
        uncollected: money(c)?,
    };
    r.validate().map_err(|_| MaterialWorldError::Wire)?;
    if r.period != tick {
        return Err(MaterialWorldError::Wire);
    }
    Ok(r)
}
pub(super) const DISTRIBUTIONS_BYTES: usize = 137;
pub(super) fn encode_distributions(
    rows: &[DistributionReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for r in rows {
        r.validate().map_err(|_| MaterialWorldError::Wire)?;
        if r.period != tick {
            return Err(MaterialWorldError::Wire);
        }
        out.extend_from_slice(&r.period.to_be_bytes());
        out.extend_from_slice(&r.issuer_site_id.as_bytes());
        write_account(out, r.beneficiary);
        out.extend_from_slice(&r.shares.to_be_bytes());
        out.extend_from_slice(&r.total_shares.to_be_bytes());
        out.extend_from_slice(&r.eligible_earnings.micro_units().to_be_bytes());
        out.extend_from_slice(&r.declared_total.micro_units().to_be_bytes());
        out.extend_from_slice(&r.paid.micro_units().to_be_bytes());
    }
    Ok(())
}
pub(super) fn decode_distributions(
    c: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<DistributionReceipt> {
    let r = DistributionReceipt {
        period: c.u64()?,
        issuer_site_id: SiteId::from_bytes(c.take()?),
        beneficiary: read_account(c)?,
        shares: c.u64()?,
        total_shares: c.u64()?,
        eligible_earnings: money(c)?,
        declared_total: money(c)?,
        paid: money(c)?,
    };
    r.validate().map_err(|_| MaterialWorldError::Wire)?;
    if r.period != tick {
        return Err(MaterialWorldError::Wire);
    }
    Ok(r)
}
pub(super) const CONTRIBUTIONS_BYTES: usize = 153;
pub(super) fn encode_contributions(
    rows: &[CapitalContributionReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for r in rows {
        r.validate().map_err(|_| MaterialWorldError::Wire)?;
        if r.period != tick {
            return Err(MaterialWorldError::Wire);
        }
        out.extend_from_slice(&r.period.to_be_bytes());
        out.extend_from_slice(&r.id.as_bytes());
        write_account(out, r.contributor);
        out.extend_from_slice(&r.issuer_site_id.as_bytes());
        out.extend_from_slice(&r.requested.micro_units().to_be_bytes());
        out.extend_from_slice(&r.paid.micro_units().to_be_bytes());
        out.extend_from_slice(&r.unfunded.micro_units().to_be_bytes());
    }
    Ok(())
}
pub(super) fn decode_contributions(
    c: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<CapitalContributionReceipt> {
    let r = CapitalContributionReceipt {
        period: c.u64()?,
        id: ContributionId::from_bytes(c.take()?),
        contributor: read_account(c)?,
        issuer_site_id: SiteId::from_bytes(c.take()?),
        requested: money(c)?,
        paid: money(c)?,
        unfunded: money(c)?,
    };
    r.validate().map_err(|_| MaterialWorldError::Wire)?;
    if r.period != tick {
        return Err(MaterialWorldError::Wire);
    }
    Ok(r)
}

fn ordered<T, K: Ord>(rows: &[T], key: impl Fn(&T) -> K) -> Result<()> {
    if rows.windows(2).any(|r| key(&r[0]) >= key(&r[1])) {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}
type PostingTotals = BTreeMap<(u8, AccountId, AccountId), Currency>;
fn accumulate(
    totals: &mut PostingTotals,
    key: (u8, AccountId, AccountId),
    amount: Currency,
) -> Result<()> {
    if amount.micro_units() == 0 {
        return Ok(());
    }
    if amount.micro_units() < 0 {
        return Err(MaterialWorldError::Wire);
    }
    let entry = totals.entry(key).or_insert(Currency::from_micro_units(0));
    *entry = entry
        .checked_add(amount)
        .map_err(|_| MaterialWorldError::Wire)?;
    Ok(())
}
/// The rows of format 23 that explain cash postings beside the older families: the public programs and the
/// adjustments. Both are empty in an older format.
#[derive(Clone, Copy)]
pub(super) struct OpeningPostings<'a> {
    /// What each public program paid.
    programs: &'a [PublicProgramReceipt],
    /// The adjustments; an owner's money put into a workplace it restarts is a capital contribution.
    adjustments: &'a [AdjustmentReceipt],
}

impl<'a> OpeningPostings<'a> {
    pub(super) fn of_transition(transition: &'a MaterialCircuitTransition) -> Self {
        Self::of(&transition.public_programs, &transition.adjustments)
    }

    pub(super) fn of(
        programs: &'a [PublicProgramReceipt],
        adjustments: &'a [AdjustmentReceipt],
    ) -> Self {
        Self {
            programs,
            adjustments,
        }
    }
}

pub(super) fn validate(
    public: &[PublicBudgetReceipt],
    taxes: &[TaxReceipt],
    distributions: &[DistributionReceipt],
    contributions: &[CapitalContributionReceipt],
    companies: &[CompanyDistributionReceipt],
    opening: OpeningPostings<'_>,
    money: &[MoneyTransferReceipt],
) -> Result<()> {
    ordered(public, |r| {
        (r.public_account, r.priority, r.recipient, r.treatment)
    })?;
    let mut identities = BTreeSet::new();
    if public
        .iter()
        .any(|r| !identities.insert((r.public_account, r.recipient, r.treatment)))
    {
        return Err(MaterialWorldError::Wire);
    }
    ordered(taxes, |r| (r.payer, r.basis, r.public_recipient))?;
    ordered(contributions, |r| r.id)?;
    babylon_material_circuit::validate_distribution_receipts(distributions)
        .map_err(|_| MaterialWorldError::Wire)?;
    babylon_material_circuit::validate_company_distributions(companies)
        .map_err(|_| MaterialWorldError::Wire)?;
    let mut expected = PostingTotals::new();
    for row in companies {
        accumulate(
            &mut expected,
            (3, AccountId::Company(row.company), row.beneficiary),
            row.paid,
        )?;
    }
    for r in public {
        accumulate(
            &mut expected,
            (1, AccountId::Public(r.public_account), r.recipient),
            r.paid,
        )?;
    }
    // A program receipt explains what its public account paid its recipient; one that paid nothing
    // explains no transfer.
    // An owner that restarts its workplace puts money into it: a capital contribution no order asked for,
    // which the restart's own row explains.
    for row in opening.adjustments {
        if let AdjustmentReceipt::Restart(r) = row {
            if let Some(owner) = r.owner {
                accumulate(
                    &mut expected,
                    (4, owner, AccountId::Site(r.site_id)),
                    r.money,
                )?;
            }
        }
    }
    for r in opening.programs {
        if r.paid.micro_units() != 0 {
            accumulate(
                &mut expected,
                (
                    1,
                    AccountId::Public(r.public_account),
                    AccountId::Household(r.recipient),
                ),
                r.paid,
            )?;
        }
    }
    for r in taxes {
        accumulate(
            &mut expected,
            (2, r.payer, AccountId::Public(r.public_recipient)),
            r.collected,
        )?;
    }
    for r in distributions {
        accumulate(
            &mut expected,
            (3, AccountId::Site(r.issuer_site_id), r.beneficiary),
            r.paid,
        )?;
    }
    for r in contributions {
        accumulate(
            &mut expected,
            (4, r.contributor, AccountId::Site(r.issuer_site_id)),
            r.paid,
        )?;
    }
    let actual = actual_postings(money)?;
    if actual != expected {
        return Err(MaterialWorldError::Wire);
    }
    Ok(())
}
fn actual_postings(money: &[MoneyTransferReceipt]) -> Result<PostingTotals> {
    let mut actual = PostingTotals::new();
    for r in money {
        let tag = match r.purpose {
            MoneyTransferPurpose::Cash(CashTransferPurpose::PublicTransfer) => 1,
            MoneyTransferPurpose::Cash(CashTransferPurpose::Tax) => 2,
            MoneyTransferPurpose::Cash(CashTransferPurpose::OwnershipDistribution) => 3,
            MoneyTransferPurpose::Cash(CashTransferPurpose::CapitalContribution) => 4,
            _ => continue,
        };
        let (MoneyLocation::Cash(payer), MoneyLocation::Cash(recipient)) =
            (r.debit.location, r.credit.location)
        else {
            return Err(MaterialWorldError::Wire);
        };
        if r.debit
            .delta
            .checked_add(r.credit.delta)
            .map_err(|_| MaterialWorldError::Wire)?
            .micro_units()
            != 0
        {
            return Err(MaterialWorldError::Wire);
        }
        accumulate(&mut actual, (tag, payer, recipient), r.credit.delta)?;
    }
    Ok(actual)
}

#[cfg(test)]
mod agency_tests {
    use super::*;
    use babylon_material_circuit::OrganizationAccountId;

    #[test]
    fn a_force_s_payroll_receipt_roundtrips() {
        let row = PublicBudgetReceipt {
            period: 7,
            public_account: PublicAccountId::from_bytes([8; 32]),
            recipient: AccountId::Site(babylon_material_circuit::SiteId::from_bytes([9; 32])),
            treatment: PublicTransferTreatment::AgencyPayroll,
            priority: 0,
            requested: Currency::from_micro_units(5),
            paid: Currency::from_micro_units(2),
            unfunded: Currency::from_micro_units(3),
        };
        let mut bytes = Vec::new();
        encode_public_budgets(std::slice::from_ref(&row), 7, &mut bytes).expect("a valid row");
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        assert_eq!(
            decode_public_budgets(&mut cursor, 7).expect("the row decodes"),
            row
        );
    }

    #[test]
    fn agency_public_receipt_roundtrips_partial_and_zero_funding() {
        for paid in [0, 3] {
            let row = PublicBudgetReceipt {
                period: 7,
                public_account: PublicAccountId::from_bytes([8; 32]),
                recipient: AccountId::Organization(OrganizationAccountId::from_bytes([9; 32])),
                treatment: PublicTransferTreatment::AgencyAppropriation,
                priority: 1,
                requested: Currency::from_micro_units(5),
                paid: Currency::from_micro_units(paid),
                unfunded: Currency::from_micro_units(5 - paid),
            };
            let mut bytes = Vec::new();
            encode_public_budgets(std::slice::from_ref(&row), 7, &mut bytes)
                .expect("the authored fixture is valid");
            let mut cursor = ReceiptCursor {
                bytes: &bytes,
                position: 0,
            };
            assert_eq!(
                decode_public_budgets(&mut cursor, 7).expect("the authored fixture is valid"),
                row
            );
            assert_eq!(cursor.position, bytes.len());
        }
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;
    use babylon_material_circuit::{
        FinalDemandPrincipalId, MoneyPosting, RestartReceipt, RestartTest,
    };

    fn owner() -> AccountId {
        AccountId::Household(FinalDemandPrincipalId::from_bytes([1; 32]))
    }

    fn site() -> SiteId {
        SiteId::from_bytes([2; 32])
    }

    fn put_in(amount: i128) -> MoneyTransferReceipt {
        MoneyTransferReceipt {
            purpose: MoneyTransferPurpose::Cash(CashTransferPurpose::CapitalContribution),
            debit: MoneyPosting {
                location: MoneyLocation::Cash(owner()),
                delta: Currency::from_micro_units(-amount),
            },
            credit: MoneyPosting {
                location: MoneyLocation::Cash(AccountId::Site(site())),
                delta: Currency::from_micro_units(amount),
            },
        }
    }

    fn restart(money: i128) -> AdjustmentReceipt {
        AdjustmentReceipt::Restart(RestartReceipt {
            period: 4,
            site_id: site(),
            test: RestartTest::Restarted,
            inputs_short: false,
            owner: Some(owner()),
            money: Currency::from_micro_units(money),
            batch_cost: Currency::from_micro_units(money),
            turned: 0,
        })
    }

    fn verdict(adjustments: &[AdjustmentReceipt], money: &[MoneyTransferReceipt]) -> Result<()> {
        validate(
            &[],
            &[],
            &[],
            &[],
            &[],
            OpeningPostings::of(&[], adjustments),
            money,
        )
    }

    #[test]
    fn the_money_an_owner_puts_into_a_restart_is_explained_by_its_row() {
        assert_eq!(verdict(&[restart(70)], &[put_in(70)]), Ok(()));
        // No row, another amount, or a row with no money moved: refused.
        assert_eq!(verdict(&[], &[put_in(70)]), Err(MaterialWorldError::Wire));
        assert_eq!(
            verdict(&[restart(60)], &[put_in(70)]),
            Err(MaterialWorldError::Wire)
        );
        assert_eq!(verdict(&[restart(70)], &[]), Err(MaterialWorldError::Wire));
    }
}
