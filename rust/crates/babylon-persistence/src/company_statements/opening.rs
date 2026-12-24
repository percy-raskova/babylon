//! Eliminate each authenticated parent holding against its wholly owned operating site.
use super::endpoint::ReciprocalClaims;
use super::{CompanyBalance, CompanyOpening, CompanyStatementsError, EliminatedMember};
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::national_economy::companies::{CompanyKey, CompanyTreasury};
use crate::site_financial_statements::{self, SiteBalanceSheet};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, CompanyId, MaterialCircuitState, SiteId,
};
use std::collections::BTreeMap;

/// Project the authenticated founding legal books after the opening treasury sweep.
/// # Errors
/// Refuses missing capture or any mismatch among ownership, funding, legal equity and native cash.
pub fn project_opening(
    capture: &CapturedEconomicCatalog,
    state: &MaterialCircuitState,
) -> Result<Vec<CompanyOpening>, CompanyStatementsError> {
    let roster = capture
        .national_companies()
        .ok_or(CompanyStatementsError::MembershipNotCaptured)?;
    let finances = capture
        .national_company_finances()
        .ok_or(CompanyStatementsError::TreasuryNotCaptured)?;
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(CompanyStatementsError::MonetaryBooksUnavailable);
    };
    let costs = economy.costs.snapshot();
    let claims = site_financial_statements::account_claims(state)
        .map_err(CompanyStatementsError::SiteBooks)?;
    let groups: BTreeMap<_, _> = roster
        .members
        .iter()
        .map(|member| (member.site, member.company.id()))
        .collect();
    let mut reciprocal = ReciprocalClaims::between_members(&claims, &groups)?;
    let mut sheets = site_financial_statements::collect_selected(
        &economy.book.snapshot(),
        &costs,
        &claims,
        |id| matches!(id, AccountId::Company(_) | AccountId::Site(_)).then_some(id),
        |_, _| Ok(()),
    )
    .map_err(CompanyStatementsError::SiteBooks)?;
    let holdings: BTreeMap<_, _> = costs
        .equity
        .iter()
        .map(|row| ((row.owner, row.issuer_site_id), row.amount))
        .collect();
    let mut funding: BTreeMap<_, _> = finances.members.iter().map(|r| (r.site, r)).collect();
    let mut owners = BTreeMap::new();
    for claim in &economy.financial.ownership {
        let row = owners
            .entry(claim.issuer_site_id)
            .or_insert(Some(claim.beneficiary));
        if *row != Some(claim.beneficiary) {
            *row = None;
        }
    }
    let names = workplace_names(capture);
    let mut members: BTreeMap<CompanyId, Vec<(EliminatedMember, CompanyBalance)>> = BTreeMap::new();
    for member in &roster.members {
        let site = member.site;
        let company = member.company.id();
        let refusal = CompanyStatementsError::MemberMismatch(site);
        let source = funding.remove(&site).ok_or(refusal)?;
        let sheet = sheets.remove(&AccountId::Site(site)).ok_or(refusal)?;
        let owner = AccountId::Company(company);
        let investment = *holdings.get(&(owner, site)).ok_or(refusal)?;
        let (swept_cash, swept_capital) = swept(&sheet)?;
        if owners.get(&site) != Some(&Some(owner))
            || source.company != company
            || swept_cash != source.remaining_cash
            || swept_capital != source.remaining_capital
            || investment != swept_capital
        {
            return Err(refusal);
        }
        members.entry(company).or_default().push((
            EliminatedMember {
                site,
                name: names.get(&site).copied().ok_or(refusal)?.to_owned(),
                cash: sheet.cash,
                investment,
            },
            CompanyBalance::from_sheet(&sheet)?,
        ));
    }
    if let Some((&site, _)) = funding.first_key_value() {
        return Err(CompanyStatementsError::MemberMismatch(site));
    }
    let mut keys: BTreeMap<_, _> = roster
        .companies
        .iter()
        .map(|r| (r.key.id(), r.key))
        .collect();
    let mut reports = Vec::with_capacity(finances.treasuries.len());
    for treasury in &finances.treasuries {
        let company = treasury.company;
        let refusal = CompanyStatementsError::TreasuryMismatch(company);
        let parent = CompanyBalance::from_sheet(
            &sheets.remove(&AccountId::Company(company)).ok_or(refusal)?,
        )?;
        let entries = members.remove(&company).ok_or(refusal)?;
        let key = keys.remove(&company).ok_or(refusal)?;
        let between = reciprocal.remove(&company).unwrap_or_default();
        reports.push(consolidate(treasury, key, parent, entries, between)?);
    }
    if let Some((&company, _)) = reciprocal.first_key_value() {
        return Err(CompanyStatementsError::TreasuryMismatch(company));
    }
    if let Some((&company, _)) = members.first_key_value() {
        return Err(CompanyStatementsError::TreasuryMismatch(company));
    }
    if let Some((&company, _)) = keys.first_key_value() {
        return Err(CompanyStatementsError::TreasuryMismatch(company));
    }
    Ok(reports)
}

/// A member's cash and capital as the treasury sweep left them.
///
/// The founding seeds two things after the sweep. Equipment stands on order, and its buyer has paid its
/// maker an advance out of the cash the sweep left (PER-379). A lender's claim on a public account's
/// opening debt is its own opening capital, beside what the sweep left (ADR362 R9).
fn swept(sheet: &SiteBalanceSheet) -> Result<(Currency, Currency), CompanyStatementsError> {
    let cash = sheet
        .cash
        .checked_add(sheet.equipment_advances_paid)?
        .checked_sub(sheet.equipment_advances_received)?;
    let capital = sheet.total_equity.checked_sub(sheet.public_debt_held)?;
    Ok((cash, capital))
}

fn consolidate(
    treasury: &CompanyTreasury,
    key: CompanyKey,
    parent: CompanyBalance,
    entries: Vec<(EliminatedMember, CompanyBalance)>,
    between: ReciprocalClaims,
) -> Result<CompanyOpening, CompanyStatementsError> {
    let company = treasury.company;
    let refusal = CompanyStatementsError::TreasuryMismatch(company);
    let mut rows = Vec::with_capacity(entries.len());
    let mut entries = entries.into_iter();
    let (first, mut subsidiaries) = entries.next().ok_or(refusal)?;
    let mut eliminated = first.investment;
    rows.push(first);
    for (member, sheet) in entries {
        subsidiaries.add(&sheet)?;
        eliminated = eliminated.checked_add(member.investment)?;
        rows.push(member);
    }
    // The members' capital is what the sweep left them and the public debt they open holding.
    let swept_capital = subsidiaries.equity.checked_sub(subsidiaries.public_debt)?;
    if parent.cash != treasury.cash
        || parent.equity != treasury.original_capital
        || swept_capital != treasury.subsidiary_capital
        || eliminated != swept_capital
    {
        return Err(refusal);
    }
    let mut consolidated = parent.clone();
    consolidated.add(&subsidiaries)?;
    between.eliminate(&mut consolidated)?;
    consolidated.investments = consolidated.investments.checked_sub(eliminated)?;
    consolidated.assets = consolidated.assets.checked_sub(eliminated)?;
    consolidated.equity = consolidated.equity.checked_sub(eliminated)?;
    if consolidated.assets.checked_sub(consolidated.liabilities)? != consolidated.equity {
        return Err(refusal);
    }
    Ok(CompanyOpening {
        company,
        key,
        parent,
        subsidiaries,
        eliminated_member_investment: eliminated,
        consolidated,
        members: rows,
    })
}

/// The name the opening gives each workplace: its county, its trade and who owns it.
fn workplace_names(capture: &CapturedEconomicCatalog) -> BTreeMap<SiteId, &str> {
    let sites = &capture.opening().sites;
    sites
        .iter()
        .map(|seed| (seed.site_id, seed.label.as_str()))
        .collect()
}
