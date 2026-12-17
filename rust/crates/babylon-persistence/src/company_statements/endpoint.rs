//! Two-sided elimination of intercompany holdings and reciprocal claims at a single boundary.
use super::carrying::CompanyCarryingLedger;
use super::{CompanyBalance, CompanyStatementsError};
use crate::site_financial_statements::{self, SiteBalanceSheet};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountClaim, AccountClaimKind, AccountId, CircuitAccounting, CompanyBasisAsset, CompanyId,
    EquipmentAssetId, HistoricalCostSnapshot, MaterialCircuitState, SiteId,
};
use std::collections::BTreeMap;

pub(super) fn group(id: AccountId, members: &BTreeMap<SiteId, CompanyId>) -> Option<CompanyId> {
    match id {
        AccountId::Company(c) => Some(c),
        AccountId::Site(site) => members.get(&site).copied(),
        _ => None,
    }
}
/// What the members of one group owe each other at a boundary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReciprocalClaims {
    /// Wages and bills between businesses.
    pub receivables: i128,
    /// Advances on equipment not yet delivered.
    pub advances: i128,
}
impl ReciprocalClaims {
    fn add(line: &mut i128, amount: Currency) -> Result<(), CompanyStatementsError> {
        *line = line
            .checked_add(amount.micro_units())
            .ok_or(CompanyStatementsError::Arithmetic)?;
        Ok(())
    }

    /// The advances and bills whose creditor and debtor are members of one group, by group.
    pub(super) fn between_members(
        claims: &[AccountClaim],
        members: &BTreeMap<SiteId, CompanyId>,
    ) -> Result<BTreeMap<CompanyId, Self>, CompanyStatementsError> {
        let mut groups = BTreeMap::<CompanyId, Self>::new();
        for claim in claims {
            let Some(company) = group(claim.creditor, members)
                .filter(|company| group(claim.debtor, members) == Some(*company))
            else {
                continue;
            };
            let row = groups.entry(company).or_default();
            match claim.kind {
                AccountClaimKind::EquipmentAdvance => Self::add(&mut row.advances, claim.amount)?,
                AccountClaimKind::Bill => Self::add(&mut row.receivables, claim.amount)?,
                // A public account owes it, and a public account is no group's member.
                AccountClaimKind::PublicDebt => {
                    return Err(CompanyStatementsError::ActivityMismatch)
                }
            }
        }
        Ok(groups)
    }

    pub(super) fn total(self) -> Result<i128, CompanyStatementsError> {
        self.receivables
            .checked_add(self.advances)
            .ok_or(CompanyStatementsError::Arithmetic)
    }

    /// Take both sides of these claims out of a group's summed books.
    pub(super) fn eliminate(
        self,
        books: &mut CompanyBalance,
    ) -> Result<(), CompanyStatementsError> {
        let receivables = Currency::from_micro_units(self.receivables);
        let advances = Currency::from_micro_units(self.advances);
        let both = Currency::from_micro_units(self.total()?);
        books.receivables = books.receivables.checked_sub(receivables)?;
        books.advances = books.advances.checked_sub(advances)?;
        books.assets = books.assets.checked_sub(both)?;
        books.liabilities = books.liabilities.checked_sub(both)?;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Endpoint {
    pub parent: CompanyBalance,
    pub subsidiaries: CompanyBalance,
    pub consolidated: CompanyBalance,
    pub holdings: i128,
    /// Every claim between members: wages, bills and advances on equipment.
    pub claims: i128,
    pub unrealized: i128,
}
pub(super) struct Boundary {
    pub groups: BTreeMap<CompanyId, Endpoint>,
    pub legal: BTreeMap<AccountId, SiteBalanceSheet>,
}
impl Boundary {
    pub(super) fn collect(
        state: &MaterialCircuitState,
        members: &BTreeMap<SiteId, CompanyId>,
        carry: &CompanyCarryingLedger,
    ) -> Result<Self, CompanyStatementsError> {
        let CircuitAccounting::Monetary(m) = &state.accounting else {
            return Err(CompanyStatementsError::MonetaryBooksUnavailable);
        };
        let cost = m.costs.snapshot();
        let money = m.book.snapshot();
        let claims = site_financial_statements::account_claims(state)
            .map_err(CompanyStatementsError::SiteBooks)?;
        let legal = site_financial_statements::collect_selected(
            &money,
            &cost,
            &claims,
            |id| group(id, members).map(|_| id),
            |_, _| Ok(()),
        )
        .map_err(CompanyStatementsError::SiteBooks)?;
        let mut reciprocal = ReciprocalClaims::between_members(&claims, members)?;
        let mut groups = BTreeMap::<CompanyId, Endpoint>::new();
        for (&id, sheet) in &legal {
            let c = group(id, members).ok_or(CompanyStatementsError::ActivityMismatch)?;
            let g = groups.entry(c).or_default();
            let b = CompanyBalance::from_sheet(sheet)?;
            match id {
                AccountId::Company(_) => g.parent = b,
                AccountId::Site(_) => g.subsidiaries.add(&b)?,
                _ => return Err(CompanyStatementsError::ActivityMismatch),
            }
        }
        for row in &cost.equity {
            if let Some(c) =
                group(row.owner, members).filter(|c| members.get(&row.issuer_site_id) == Some(c))
            {
                let g = groups
                    .get_mut(&c)
                    .ok_or(CompanyStatementsError::TreasuryMismatch(c))?;
                g.holdings = g
                    .holdings
                    .checked_add(row.amount.micro_units())
                    .ok_or(CompanyStatementsError::Arithmetic)?;
            }
        }
        for row in &money.shifts {
            if let Some(c) =
                group(row.employer, members).filter(|c| group(row.payee, members) == Some(*c))
            {
                let amount = row
                    .outstanding_wages()
                    .map_err(|_| CompanyStatementsError::ActivityMismatch)?;
                ReciprocalClaims::add(&mut reciprocal.entry(c).or_default().receivables, amount)?;
            }
        }
        for (&c, g) in &mut groups {
            let between = reciprocal.remove(&c).unwrap_or_default();
            let mut b = g.parent.clone();
            b.add(&g.subsidiaries)?;
            between.eliminate(&mut b)?;
            let holdings = Currency::from_micro_units(g.holdings);
            b.investments = b.investments.checked_sub(holdings)?;
            b.assets = b.assets.checked_sub(holdings)?;
            b.equity = b.equity.checked_sub(holdings)?;
            g.claims = between.total()?;
            g.consolidated = b;
        }
        if let Some((&c, _)) = reciprocal.first_key_value() {
            return Err(CompanyStatementsError::TreasuryMismatch(c));
        }
        eliminate_unrealized_margin(&cost, members, carry, &mut groups)?;
        for (&c, g) in &groups {
            if g.consolidated
                .assets
                .checked_sub(g.consolidated.liabilities)?
                != g.consolidated.equity
            {
                return Err(CompanyStatementsError::TreasuryMismatch(c));
            }
        }
        Ok(Self { groups, legal })
    }
}

fn eliminate_unrealized_margin(
    cost: &HistoricalCostSnapshot,
    members: &BTreeMap<SiteId, CompanyId>,
    carry: &CompanyCarryingLedger,
    groups: &mut BTreeMap<CompanyId, Endpoint>,
) -> Result<(), CompanyStatementsError> {
    if carry.balances.is_empty() {
        return Ok(());
    }
    let mut basis = BTreeMap::new();
    for row in &cost.stocks {
        if let AccountId::Site(s) = row.owner {
            basis.insert(
                CompanyBasisAsset::Stock(s, row.good_id, row.unit_id),
                row.amount,
            );
        }
    }
    for row in &cost.freight {
        if let AccountId::Site(s) = row.owner {
            basis.insert(CompanyBasisAsset::Freight(s, row.lot_id), row.amount);
        }
    }
    for row in &cost.equipment {
        let asset = match row.asset {
            EquipmentAssetId::Installed(id) => CompanyBasisAsset::Equipment(row.owner, id),
            EquipmentAssetId::Installation(id) => CompanyBasisAsset::Installation(row.owner, id),
        };
        basis.insert(asset, row.amount);
    }
    for (&asset, &margin) in &carry.balances {
        let legal = basis
            .get(&asset)
            .ok_or(CompanyStatementsError::BasisMismatch)?;
        if legal.checked_sub(margin)?.micro_units() < 0 {
            return Err(CompanyStatementsError::BasisMismatch);
        }
        let company = members
            .get(&asset.site())
            .ok_or(CompanyStatementsError::BasisMismatch)?;
        let g = groups
            .get_mut(company)
            .ok_or(CompanyStatementsError::BasisMismatch)?;
        let b = &mut g.consolidated;
        let class = match asset {
            CompanyBasisAsset::Stock(..) => &mut b.inventory,
            CompanyBasisAsset::Freight(..) => &mut b.freight,
            CompanyBasisAsset::Equipment(..) | CompanyBasisAsset::Installation(..) => {
                &mut b.equipment
            }
            _ => return Err(CompanyStatementsError::BasisMismatch),
        };
        *class = class.checked_sub(margin)?;
        b.assets = b.assets.checked_sub(margin)?;
        b.equity = b.equity.checked_sub(margin)?;
        b.retained_earnings = b.retained_earnings.checked_sub(margin)?;
        g.unrealized = g
            .unrealized
            .checked_add(margin.micro_units())
            .ok_or(CompanyStatementsError::Arithmetic)?;
    }
    Ok(())
}
