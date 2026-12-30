use super::bills::Owing;
use super::cut;
use super::debt;
use super::follow::{self, KeptBack, RowOffer};
use super::grant_returns::{self, Returns};
use super::kept::Kept;
use super::programs;
use super::set_aside::SetAside;
use super::CapitalContributionReceipt;
use super::DebtBook;
use super::DebtPeriod;
use super::DistributionPolicy;
use super::DistributionReceipt;
use super::PreferenceTaking;
use super::ProgramClaims;
use super::PublicAllocation;
use super::PublicBudget;
use super::PublicBudgetReceipt;
use super::PublicDebtReceipt;
use super::PublicDebtTerms;
use super::PublicProgramReceipt;
use super::PublicSpendingRule;
use super::PublicTransferTreatment;
use super::Result;
use super::TaxReceipt;
use crate::valuation::CostClose;
use crate::EquipmentWearReceipt;
use crate::GrantOpening;
use crate::ReplenishmentPolicy;
use crate::SiteId;
use crate::{
    AccountId, CashTransferPurpose, CircuitAccounting, MaterialCircuitState, MonetaryBook,
    MoneyTransferReceipt, PublicAccountId,
};

use crate::{AdjustmentRule, CompanyDistributionReceipt, MaterialCatalog, MaterialCircuitError};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use std::collections::{BTreeMap, BTreeSet};

/// The period's book, costs and movements while one public account pays.
struct FundingRun<'a> {
    period: u64,
    book: &'a mut MonetaryBook,
    costs: &'a mut CostClose,
    movements: &'a mut Vec<MoneyTransferReceipt>,
}
/// What a budget with a debt book pays with.
struct BookedFunding<'a> {
    terms: &'a PublicDebtTerms,
    book: &'a mut DebtBook,
    lenders: &'a [SiteId],
    policies: &'a [ReplenishmentPolicy],
}
/// One account's offers are sized only after earlier payers have paid.
struct FundingPlan<'a> {
    budget: &'a PublicBudget,
    rows: &'a [PublicAllocation],
    caps: Option<&'a [Option<Currency>]>,
    free: Currency,
    debt: Option<(&'a PublicDebtTerms, &'a mut DebtBook)>,
    policies: &'a [ReplenishmentPolicy],
}
/// A claim on a public account: a standing row or a program's due.
enum Source<'a> {
    Standing(&'a PublicAllocation),
    Program(&'a PublicProgramReceipt),
}
struct Claim<'a> {
    rank: u32,
    recipient: AccountId,
    /// Standing rows by treatment, then programs by key.
    order: (u8, u8, &'a str),
    amount: Currency,
    source: Source<'a>,
}

/// Each public account's dues, in the dues' own order, grouped once so that no budget scans them all.
fn group_by_payer(
    dues: Vec<(PublicProgramReceipt, Currency)>,
) -> BTreeMap<PublicAccountId, Vec<(PublicProgramReceipt, Currency)>> {
    let mut grouped: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for due in dues {
        grouped.entry(due.0.public_account).or_default().push(due);
    }
    grouped
}

/// What an account's standing rows ask for in one period.
fn standing_of(rows: &[PublicAllocation]) -> Result<Currency> {
    rows.iter()
        .try_fold(super::zero(), |sum, r| super::add(sum, r.amount_per_period))
}

/// What an account with a debt book keeps of its free cash as it funds. What its grants leave repays what it owes
/// (ADR362 R3). One that owes nothing and passes on keeps a period of its rows and passes the rest on, as an account
/// without a book does (ADR471 G5).
fn kept_back(
    passes_on: bool,
    book: &DebtBook,
    rows: &[PublicAllocation],
    free: Currency,
) -> Result<KeptBack> {
    let kept = if passes_on && book.owed()? == super::zero() {
        standing_of(rows)?
    } else {
        free
    };
    Ok(KeptBack { free, kept })
}

fn office_balance(
    office: PublicAccountId,
    book: &MonetaryBook,
    budgets: &[PublicBudget],
) -> Result<Currency> {
    let index = budgets
        .binary_search_by_key(&office, |b| b.public_account)
        .map_err(|_| MaterialCircuitError::FinancialInvariant)?;
    super::available(
        book.cash(AccountId::Public(office))?,
        budgets[index].cash_floor,
    )
}

/// In ADR381 a workplace grant covers only what its cash lacks of what it
/// keeps. A municipal office can always replace at most one operating period
/// less its unspent balance, including when workplace caps are disabled.
fn grant_caps(
    rows: &[PublicAllocation],
    keeps: Option<&BTreeMap<SiteId, Currency>>,
    book: &MonetaryBook,
    budgets: &[PublicBudget],
) -> Result<Option<Vec<Option<Currency>>>> {
    if keeps.is_none() && !rows.iter().any(|r| r.municipal_recipient().is_some()) {
        return Ok(None);
    }
    rows.iter()
        .map(|r| match (r.treatment, r.recipient, keeps) {
            (
                PublicTransferTreatment::ProviderOperatingGrant,
                AccountId::Site(site),
                Some(keeps),
            ) => {
                let kept = keeps.get(&site).copied().unwrap_or_else(super::zero);
                Ok(Some(follow::shortfall(kept, book.cash(r.recipient)?)?))
            }
            (PublicTransferTreatment::CityOfficeGrant, AccountId::Public(office), _) => {
                let left = office_balance(office, book, budgets)?;
                Ok(Some(follow::shortfall(r.amount_per_period, left)?))
            }
            _ => Ok(None),
        })
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

pub(crate) struct FinancialClose {
    pub public_budgets: Vec<PublicBudgetReceipt>,
    pub programs: Vec<PublicProgramReceipt>,
    pub preference: Vec<PreferenceTaking>,
    /// The set-aside that waits for the grant it comes out of (ADR484).
    set_aside: Option<SetAside>,
    pub taxes: Vec<TaxReceipt>,
    pub distributions: Vec<DistributionReceipt>,
    pub company_distributions: Vec<CompanyDistributionReceipt>,
    pub contributions: Vec<CapitalContributionReceipt>,
    /// What the opening did to the public debt books (ADR362), in account order.
    pub debt: Vec<PublicDebtReceipt>,
}
impl FinancialClose {
    pub(crate) fn opening(
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
        claims: ProgramClaims<'_>,
        grants: Option<&GrantOpening>,
    ) -> Result<Self> {
        let mut result = Self {
            public_budgets: vec![],
            programs: vec![],
            preference: vec![],
            set_aside: None,
            taxes: vec![],
            distributions: vec![],
            company_distributions: vec![],
            contributions: vec![],
            debt: vec![],
        };
        result.contribute(state, costs, movements)?;
        result.public_funding(catalog, state, costs, movements, claims, grants)?;
        Ok(result)
    }
    fn contribute(
        &mut self,
        state: &mut MaterialCircuitState,
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
    ) -> Result<()> {
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            return Ok(());
        };
        // A receipt funded in this pass cannot finance another due contribution.
        let mut remaining: BTreeMap<_, _> = e
            .book
            .snapshot()
            .accounts
            .into_iter()
            .map(|r| (r.id, r.cash))
            .collect();
        let mut future = vec![];
        for r in std::mem::take(&mut e.financial.contributions) {
            if r.due_period != state.period {
                future.push(r);
                continue;
            }
            let balance = remaining
                .get_mut(&r.contributor)
                .ok_or(MaterialCircuitError::FinancialInvariant)?;
            let paid = r.amount.min(*balance);
            *balance = super::sub(*balance, paid)?;
            if paid > super::zero() {
                movements.push(e.book.transfer_cash(
                    r.contributor,
                    AccountId::Site(r.issuer_site_id),
                    paid,
                    CashTransferPurpose::CapitalContribution,
                )?);
                costs.contribution(r.contributor, r.issuer_site_id, paid)?;
            }
            self.contributions.push(CapitalContributionReceipt {
                period: state.period,
                id: r.id,
                contributor: r.contributor,
                issuer_site_id: r.issuer_site_id,
                requested: r.amount,
                paid,
                unfunded: super::sub(r.amount, paid)?,
            });
        }
        e.financial.contributions = future;
        Ok(())
    }
    fn public_funding(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
        claims: ProgramClaims<'_>,
        grants: Option<&GrantOpening>,
    ) -> Result<()> {
        // What the programs owe is read from the state as the period opens, before any payment.
        let (dues, taken) = match &state.accounting {
            CircuitAccounting::Monetary(e) => {
                self.set_aside = SetAside::admit(&e.financial.programs, claims.set_aside)?;
                programs::program_dues(state, &e.financial.programs, claims)?
            }
            CircuitAccounting::PhysicalControl => return Ok(()),
        };
        self.preference = taken;
        let period = state.period;
        let follows = follow::applies(catalog, period);
        let covers = follows && follow::covers_shortfalls(catalog);
        let keeps = covers.then(|| follow::keeps(catalog, state)).transpose()?;
        let dues_of = group_by_payer(dues);
        let terms = catalog
            .market_clearing
            .as_ref()
            .and_then(|policy| policy.public_debt.as_ref());
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            return Ok(());
        };
        if let Some(terms) = terms {
            super::debt::open_books(&mut e.financial.debt_books, terms);
        }
        let policies = e
            .recurring
            .as_deref()
            .map_or(&[][..], |r| r.replenishment.as_slice());
        let mut returns = grants
            .filter(|_| covers)
            .map(|opening| {
                let people = &e
                    .recurring
                    .as_ref()
                    .ok_or(MaterialCircuitError::FinancialInvariant)?
                    .households;
                Returns::new(opening, people)
            })
            .transpose()?;
        // Allocations are sorted by account, so each account's rows are contiguous and keep that order.
        let allocations = &e.financial.public_allocations;
        // The municipal office spends its opening balance first, irrespective
        // of account IDs. Its county sees only what needs replenishing. All
        // transfers between budgets still settle after the last offer.
        let offices: BTreeSet<_> = allocations
            .iter()
            .filter_map(PublicAllocation::municipal_recipient)
            .collect();
        let budgets = &e.financial.public_budgets;
        let municipal = |b: &&PublicBudget| offices.contains(&b.public_account);
        for budget in budgets
            .iter()
            .filter(municipal)
            .chain(budgets.iter().filter(|b| !municipal(b)))
        {
            let account = budget.public_account;
            let cash = e.book.cash(AccountId::Public(account))?;
            let free = super::available(cash, budget.cash_floor)?;
            let start = allocations.partition_point(|r| r.public_account < account);
            let end = allocations.partition_point(|r| r.public_account <= account);
            let rows = &allocations[start..end];
            // Each grant's cap, read as this account funds, after the accounts before it have paid (ADR381).
            let caps = grant_caps(rows, keeps.as_ref(), &e.book, budgets)?;
            let mut run = FundingRun {
                period,
                book: &mut e.book,
                costs: &mut *costs,
                movements: &mut *movements,
            };
            match budget.rule {
                PublicSpendingRule::CappedInOrder if follows => {
                    let debt = terms.zip(
                        e.financial
                            .debt_books
                            .iter_mut()
                            .find(|b| b.public_account() == account),
                    );
                    let plan = FundingPlan {
                        budget,
                        rows,
                        caps: caps.as_deref(),
                        free,
                        debt,
                        policies,
                    };
                    self.fund_following(&mut run, plan, returns.as_mut())?;
                }
                PublicSpendingRule::CappedInOrder => {
                    self.fund_capped(&mut run, rows, caps.as_deref(), budget.period_cap.min(free))?;
                }
                PublicSpendingRule::CashInProportion => {
                    let owed = dues_of.get(&account).map_or(&[][..], Vec::as_slice);
                    self.fund_in_proportion(&mut run, rows, owed, free)?;
                }
            }
        }
        let mut run = FundingRun {
            period,
            book: &mut e.book,
            costs,
            movements,
        };
        self.settle_public_transfers(&mut run, returns)?;
        self.programs
            .sort_by(|a, b| (&a.program, a.recipient).cmp(&(&b.program, b.recipient)));
        Ok(())
    }
    /// Protect the account's bills and the principal repaid out of its excess
    /// before reserving a return. New credit never contributes to the pool.
    fn fund_following(
        &mut self,
        run: &mut FundingRun<'_>,
        plan: FundingPlan<'_>,
        returns: Option<&mut Returns<'_>>,
    ) -> Result<()> {
        let FundingPlan {
            budget,
            rows,
            caps,
            free,
            debt,
            policies,
        } = plan;
        let reserved = if let (Some(pool), Some(caps)) = (returns, caps) {
            let protected = match &debt {
                Some((_, book)) => super::add(book.owed()?, standing_of(rows)?)?,
                None => super::zero(),
            };
            pool.reserve(rows, caps, budget.period_cap, free, protected)?
        } else {
            grant_returns::none()
        };
        let spendable = super::sub(free, reserved.funded)?;
        let books = debt.map(|(terms, book)| {
            let borrower = terms
                .borrowers
                .iter()
                .find(|b| b.account == budget.public_account);
            let lenders = borrower.map_or(&[][..], |b| b.lenders.as_slice());
            let passes_on = borrower.is_some_and(|b| b.passes_on);
            (
                BookedFunding {
                    terms,
                    book,
                    lenders,
                    policies,
                },
                passes_on,
            )
        });
        let kept = books
            .as_ref()
            .map(|(books, passes_on)| kept_back(*passes_on, books.book, rows, free))
            .transpose()?;
        let withheld = if kept.is_some() {
            reserved.funded
        } else {
            reserved.nominal
        };
        let offers = if withheld == super::zero() {
            follow::row_offers(budget.period_cap, rows, caps, kept)?
        } else {
            follow::row_offers_after_returns(budget.period_cap, rows, caps, kept, withheld)?
        };
        match books {
            Some((books, _)) => self.fund_with_book(run, rows, &offers, spendable, books),
            None => self.fund_from_receipts(run, rows, &offers, spendable),
        }
    }

    /// ADR331 G9. Every body funds its rows before it receives another body's
    /// grant or return. Otherwise the payer's ID could buy a turn of extra spending.
    fn settle_public_transfers(
        &mut self,
        run: &mut FundingRun<'_>,
        returns: Option<Returns<'_>>,
    ) -> Result<()> {
        if let Some(pool) = returns {
            self.public_budgets.extend(pool.receipts(run.period)?);
        }
        for receipt in &self.public_budgets {
            if !matches!(receipt.recipient, AccountId::Public(_)) || receipt.paid == super::zero() {
                continue;
            }
            let sender = AccountId::Public(receipt.public_account);
            run.movements.push(run.book.transfer_cash(
                sender,
                receipt.recipient,
                receipt.paid,
                CashTransferPurpose::PublicTransfer,
            )?);
            run.costs
                .public_transfer(sender, receipt.recipient, receipt.paid)?;
        }
        // Retain the original posting order for grant returns. The public
        // receipts have their own canonical order on the wire.
        self.public_budgets
            .sort_by_key(|r| (r.public_account, r.priority, r.recipient, r.treatment));
        Ok(())
    }
    /// Today's loop: the rows in their order, each paid what is left of the cap and the free cash.
    fn fund_capped(
        &mut self,
        run: &mut FundingRun<'_>,
        rows: &[PublicAllocation],
        caps: Option<&[Option<Currency>]>,
        mut remaining: Currency,
    ) -> Result<()> {
        for (i, r) in rows.iter().enumerate() {
            let requested = caps
                .and_then(|limits| limits[i])
                .unwrap_or(r.amount_per_period);
            let amount = requested.min(remaining);
            remaining = super::sub(remaining, amount)?;
            self.pay_public(run, r, requested, amount)?;
        }
        Ok(())
    }
    /// Budgets follow receipts (PER-380): the budget is offered whole to the rows, each its share of the rows'
    /// amounts, and the rows are paid in their order what the free cash still covers. A row's receipt asks for
    /// its standing amount, or for the offer where that is more.
    fn fund_from_receipts(
        &mut self,
        run: &mut FundingRun<'_>,
        rows: &[PublicAllocation],
        offers: &[RowOffer],
        mut remaining: Currency,
    ) -> Result<()> {
        for (r, offer) in rows.iter().zip(offers) {
            let amount = offer.offer.min(remaining);
            remaining = super::sub(remaining, amount)?;
            self.pay_public(run, r, offer.requested, amount)?;
        }
        Ok(())
    }
    /// A budget that follows receipts with a debt book (ADR362): sell bonds where the account is short, pay the
    /// rows and the debt service in the book's order, settle the service, repay from idle cash, charge interest.
    fn fund_with_book(
        &mut self,
        run: &mut FundingRun<'_>,
        rows: &[PublicAllocation],
        sized: &[follow::RowOffer],
        free: Currency,
        funding: BookedFunding<'_>,
    ) -> Result<()> {
        let BookedFunding {
            terms,
            book,
            lenders,
            policies,
        } = funding;
        let offers: Vec<Currency> = sized.iter().map(|o| o.offer).collect();
        let service = book.service_due()?.micro_units();
        let first_event = self.debt.len();
        let need = offers
            .iter()
            .try_fold(service, |sum, offer| sum.checked_add(offer.micro_units()))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let mut debt_run = debt::DebtRun {
            period: run.period,
            book: &mut *run.book,
            costs: &mut *run.costs,
            movements: &mut *run.movements,
            events: &mut self.debt,
        };
        let sold = debt::sell(
            &mut debt_run,
            book,
            terms,
            lenders,
            policies,
            need,
            free.micro_units(),
        )?;
        let free = super::add(free, Currency::from_micro_units(sold))?;
        let (paid, service_paid) =
            debt::ordered_payments(rows, &offers, service, free.micro_units(), book.protects)?;
        let mut spent = service_paid;
        let (mut force_asked, mut force_paid) = (0_i128, 0_i128);
        for ((r, offer), amount) in rows.iter().zip(sized).zip(paid) {
            spent += amount;
            let reached =
                self.pay_public(run, r, offer.requested, Currency::from_micro_units(amount))?;
            if r.treatment == PublicTransferTreatment::AgencyPayroll {
                force_asked += offer.requested.micro_units();
                force_paid += reached.micro_units();
            }
        }
        let mut debt_run = debt::DebtRun {
            period: run.period,
            book: &mut *run.book,
            costs: &mut *run.costs,
            movements: &mut *run.movements,
            events: &mut self.debt,
        };
        book.force_asked = Currency::from_micro_units(force_asked);
        book.force_paid = Currency::from_micro_units(force_paid);
        debt::settle_service(&mut debt_run, book, terms, service_paid)?;
        let standing = standing_of(rows)?.micro_units();
        debt::repay(&mut debt_run, book, free.micro_units() - spent, standing)?;
        book.last = DebtPeriod::of(
            book.account,
            &self.debt[first_event..],
            service,
            service_paid,
        )?;
        let mut debt_run = debt::DebtRun {
            period: run.period,
            book: &mut *run.book,
            costs: &mut *run.costs,
            movements: &mut *run.movements,
            events: &mut self.debt,
        };
        debt::charge(&mut debt_run, book)
    }
    /// The year's vote of the places in the country (ADR331 G8), before the close writes the next budgets, which
    /// read the rows it sets.
    pub(crate) fn vote_budgets(
        &self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        wear: &[EquipmentWearReceipt],
        grants: Option<&GrantOpening>,
    ) -> Result<()> {
        super::vote::vote(catalog, state, grants, wear, &self.public_budgets)
    }
    /// Budgets follow receipts (PER-380): under the flag each capped budget's cap becomes what its account
    /// received in the period that closes, which the funding at the next open reads. Runs after the taxes and
    /// the payouts of the close.
    pub(crate) fn follow_receipts(
        &self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
    ) -> Result<()> {
        let follows = follow::asked_for(catalog);
        let spends = follow::spends_idle_cash(catalog);
        if !follows && !spends {
            return Ok(());
        }
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            return Ok(());
        };
        let mut received = follow::received(
            &self.taxes,
            &self.distributions,
            &self.company_distributions,
        )?;
        // A debt book's bound reads what its account received over the last year, this period in it (ADR362 R3).
        for book in &mut e.financial.debt_books {
            let taken = received.get(&book.account).copied();
            book.close_period(taken.unwrap_or_else(super::zero));
        }
        // ADR362 R3 limits credit by taxes and payouts. A paid place grant adds
        // spending money to the next budget, without raising the borrowing limit.
        for row in &self.public_budgets {
            if let (PublicTransferTreatment::PlaceGrant, AccountId::Public(account)) =
                (row.treatment, row.recipient)
            {
                let amount = received.entry(account).or_insert_with(super::zero);
                *amount = super::add(*amount, row.paid)?;
            }
        }
        // A municipal office carries forward what its workplace did not need.
        // Its own available balance already contains the settled county grant.
        for row in &e.financial.public_allocations {
            if let Some(office) = row.municipal_recipient() {
                let balance = office_balance(office, &e.book, &e.financial.public_budgets)?;
                received.insert(office, balance.min(row.amount_per_period));
            }
        }
        if !spends {
            follow::write_budgets(&mut e.financial.public_budgets, &received);
            return Ok(());
        }
        // Public accounts spend their idle cash (PER-380): the budget is the receipts and a share of the cash the
        // account holds, after the close's taxes and payouts, above its floor and one period of its rows.
        let standing = follow::standing(&e.financial.public_allocations)?;
        for budget in &mut e.financial.public_budgets {
            if budget.rule != PublicSpendingRule::CappedInOrder {
                continue;
            }
            let account = budget.public_account;
            let cash = e.book.cash(AccountId::Public(account))?;
            budget.period_cap = follow::idle_cash_budget(
                received.get(&account).copied().unwrap_or_else(super::zero),
                standing.get(&account).copied().unwrap_or_else(super::zero),
                super::available(cash, budget.cash_floor)?,
                follows,
            )?;
        }
        Ok(())
    }
    /// Standing rows and programs of one account, ranked together and cut in proportion.
    fn fund_in_proportion(
        &mut self,
        run: &mut FundingRun<'_>,
        rows: &[PublicAllocation],
        owed: &[(PublicProgramReceipt, Currency)],
        free: Currency,
    ) -> Result<()> {
        let mut claims: Vec<Claim<'_>> = rows
            .iter()
            .map(|r| Claim {
                rank: r.priority,
                recipient: r.recipient,
                order: (0, r.treatment as u8, ""),
                amount: r.amount_per_period,
                source: Source::Standing(r),
            })
            .collect();
        claims.extend(owed.iter().map(|(receipt, amount)| Claim {
            rank: receipt.rank,
            recipient: AccountId::Household(receipt.recipient),
            order: (1, 0, receipt.program.as_str()),
            amount: *amount,
            source: Source::Program(receipt),
        }));
        claims.sort_by(|a, b| (a.rank, a.recipient, a.order).cmp(&(b.rank, b.recipient, b.order)));
        let ranked: Vec<_> = claims.iter().map(|c| (c.rank, c.amount)).collect();
        let paid = cut::cut_in_proportion(free, &ranked)?;
        for (claim, amount) in claims.iter().zip(paid) {
            match claim.source {
                Source::Standing(r) => {
                    self.pay_public(run, r, r.amount_per_period, amount)?;
                }
                Source::Program(receipt) => self.pay_program(run, receipt, amount)?,
            }
        }
        Ok(())
    }
    fn pay_program(
        &mut self,
        run: &mut FundingRun<'_>,
        due: &PublicProgramReceipt,
        paid: Currency,
    ) -> Result<()> {
        if paid > super::zero() {
            let sender = AccountId::Public(due.public_account);
            // A program's recipient is a household principal, so the account is always a household's.
            let recipient = AccountId::Household(due.recipient);
            run.movements.push(run.book.transfer_cash(
                sender,
                recipient,
                paid,
                CashTransferPurpose::PublicTransfer,
            )?);
            run.costs.public_transfer(sender, recipient, paid)?;
        }
        let receipt = PublicProgramReceipt {
            paid,
            unfunded: super::sub(due.due, paid)?,
            ..due.clone()
        };
        receipt.validate()?;
        self.programs.push(receipt);
        Ok(())
    }
    /// Pay a grant, less what the period's set-aside takes out of it, and say what reached its recipient.
    fn pay_public(
        &mut self,
        run: &mut FundingRun<'_>,
        r: &PublicAllocation,
        requested: Currency,
        paid: Currency,
    ) -> Result<Currency> {
        // A grant capped at nothing (ADR381) asks nothing, is paid nothing and writes no receipt.
        if requested == super::zero() {
            return if paid == super::zero() {
                Ok(paid)
            } else {
                Err(MaterialCircuitError::FinancialInvariant)
            };
        }
        let paid = super::sub(paid, self.pay_set_aside(run, r, paid)?)?;
        // Transfers between budgets settle together after every account has made its offers.
        if paid > super::zero() && !matches!(r.recipient, AccountId::Public(_)) {
            let sender = AccountId::Public(r.public_account);
            run.movements.push(run.book.transfer_cash(
                sender,
                r.recipient,
                paid,
                CashTransferPurpose::PublicTransfer,
            )?);
            run.costs.public_transfer(sender, r.recipient, paid)?;
        }
        self.public_budgets.push(PublicBudgetReceipt {
            period: run.period,
            public_account: r.public_account,
            recipient: r.recipient,
            treatment: r.treatment,
            priority: r.priority,
            requested,
            paid,
            unfunded: super::sub(requested, paid)?,
        });
        Ok(paid)
    }
    /// Pay the period's set-aside out of the payroll it comes out of (ADR484), and say how much it took: nothing for
    /// every other grant.
    fn pay_set_aside(
        &mut self,
        run: &mut FundingRun<'_>,
        r: &PublicAllocation,
        paid: Currency,
    ) -> Result<Currency> {
        let grant = |aside: &mut SetAside| {
            r.public_account == aside.program.payer
                && r.recipient == AccountId::Site(aside.site())
                && r.treatment == PublicTransferTreatment::AgencyPayroll
        };
        let Some(aside) = self.set_aside.take_if(grant) else {
            return Ok(super::zero());
        };
        let (taken, owed) = aside.take(run.period, paid)?;
        for row in owed {
            self.pay_program(run, &row, row.due)?;
        }
        Ok(taken)
    }
    pub(crate) fn collect_taxes(
        &mut self,
        state: &mut MaterialCircuitState,
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
    ) -> Result<()> {
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            return Ok(());
        };
        // All bases and free cash are observed before any current tax credits. A payer's rows
        // collect in key order from one running balance, so nothing is overdrawn.
        let mut balances = BTreeMap::new();
        let mut assessments = Vec::with_capacity(e.financial.taxes.len());
        for r in &e.financial.taxes {
            let taxable_amount = costs.tax_base(r.payer, r.basis)?;
            let assessed = super::fraction(taxable_amount, u64::from(r.rate_bps), 10_000)?;
            let balance = match balances.get(&r.payer) {
                Some(balance) => *balance,
                None => e.book.cash(r.payer)?,
            };
            let collected = assessed.min(super::available(balance, r.cash_floor)?);
            balances.insert(r.payer, super::sub(balance, collected)?);
            assessments.push(TaxReceipt {
                period: state.period,
                payer: r.payer,
                public_recipient: r.public_recipient,
                basis: r.basis,
                rate_bps: r.rate_bps,
                taxable_amount,
                assessed,
                collected,
                uncollected: super::sub(assessed, collected)?,
            });
        }
        for r in assessments {
            if r.collected > super::zero() {
                let recipient = AccountId::Public(r.public_recipient);
                movements.push(e.book.transfer_cash(
                    r.payer,
                    recipient,
                    r.collected,
                    CashTransferPurpose::Tax,
                )?);
                costs.tax(r.payer, recipient, r.collected)?;
            }
            self.taxes.push(r);
        }
        Ok(())
    }
    /// Pays the owners. `handling` is what the hours that were asked of each merchant would cost it in wages (ADR383).
    pub(crate) fn distribute(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        (handling, kept_at): (&BTreeMap<SiteId, i128>, &[EconomicLocation]),
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
    ) -> Result<()> {
        // Without a period cap (ADR381) an issuer pays its owners all its fraction of its earnings that its cash pays,
        // but for the money it opens the next period on (ADR383, ADR384).
        let uncapped = catalog
            .market_clearing
            .as_ref()
            .is_some_and(|policy| policy.payouts_without_period_cap);
        let opens_on = follow::opens_on(catalog, state, handling, uncapped)?;
        let CircuitAccounting::Monetary(e) = &mut state.accounting else {
            return Ok(());
        };
        let homes = &state.final_demand_principals;
        let there = Kept::read(kept_at, homes, (&e.financial.locations, &e.employment));
        let funded = crate::equipment::fund::asked_for(catalog);
        // Makers are paid before owners: what an issuer owes on bills stays in its cash until the next open (ADR398).
        let owing = Owing::of(&e.financial.bills)?;
        // Capture every issuer before payouts. Cross-ownership never feeds back
        // into this period's eligible income or funding for another issuer.
        let budgets = e
            .financial
            .distributions
            .iter()
            .map(|r| {
                let issuer = AccountId::Site(r.issuer_site_id);
                let fund = costs.fund(issuer);
                let (earnings, owed) = owed(costs, r, funded)?;
                let kept = opens_on
                    .get(&r.issuer_site_id)
                    .map_or(r.cash_floor, |&money| r.cash_floor.max(money));
                let bills = Currency::from_micro_units(owing.by(r.issuer_site_id));
                let kept = super::add(kept, bills)?;
                let free = super::sub(super::available(e.book.cash(issuer)?, kept)?, fund)?
                    .max(super::zero());
                let declared = if uncapped {
                    owed
                } else {
                    owed.min(r.period_cap)
                }
                .min(free);
                Ok((r.issuer_site_id, earnings, declared))
            })
            .collect::<Result<Vec<_>>>()?;
        // A world that asks for `CompaniesPassOn` pays its companies after the workplaces have paid them at this
        // close (R25); every other world pays them first, from what they held when the close began.
        let pass_on = catalog.market_clearing.as_ref().is_some_and(|policy| {
            crate::adjustment::asks(&policy.adjustments, AdjustmentRule::CompaniesPassOn)
        });
        if !pass_on {
            self.company_distributions =
                super::company::pay(catalog, state.period, e, costs, movements)?;
        }
        for (issuer, earnings, declared) in budgets {
            let start = e
                .financial
                .ownership
                .partition_point(|r| r.issuer_site_id < issuer);
            let end = e
                .financial
                .ownership
                .partition_point(|r| r.issuer_site_id <= issuer);
            let claims = there.entitled(issuer, &e.financial.ownership[start..end]);
            let total = claims.iter().try_fold(0_u64, |n, r| {
                n.checked_add(r.shares)
                    .ok_or(MaterialCircuitError::Arithmetic)
            })?;
            let floors = claims.iter().try_fold(super::zero(), |n, r| {
                super::add(n, super::fraction(declared, r.shares, total)?)
            })?;
            let mut remainder = super::sub(declared, floors)?.micro_units();
            for r in claims.iter() {
                let extra = i128::from(remainder > 0);
                remainder -= extra;
                let paid = super::add(
                    super::fraction(declared, r.shares, total)?,
                    Currency::from_micro_units(extra),
                )?;
                if paid > super::zero() {
                    movements.push(e.book.transfer_cash(
                        AccountId::Site(issuer),
                        r.beneficiary,
                        paid,
                        CashTransferPurpose::OwnershipDistribution,
                    )?);
                    costs.distribution(AccountId::Site(issuer), r.beneficiary, paid)?;
                }
                self.distributions.push(DistributionReceipt {
                    period: state.period,
                    issuer_site_id: issuer,
                    beneficiary: r.beneficiary,
                    shares: r.shares,
                    total_shares: total,
                    eligible_earnings: earnings,
                    declared_total: declared,
                    paid,
                });
            }
        }
        if pass_on {
            self.company_distributions =
                super::company::pay(catalog, state.period, e, costs, movements)?;
        }
        Ok(())
    }
}

/// What an issuer has earned for its owners at this close, and the part of it that it owes them.
///
/// What it set aside for equipment (PER-370) is neither earnings nor cash of its owners; it is nothing unless the market
/// policy asks for the fund. Under that policy (`funded`) the owners are paid of the period's net income alone: what was
/// retained before stays with the workplace. The money of machines it let go is its owners' too: no income of the period,
/// but what its sales paid for their wear (ADR463).
fn owed(
    costs: &CostClose,
    policy: &DistributionPolicy,
    funded: bool,
) -> Result<(Currency, Currency)> {
    let issuer = AccountId::Site(policy.issuer_site_id);
    let before_fund = if funded {
        costs.period_surplus(policy.issuer_site_id)?
    } else {
        costs.eligible_earnings(issuer)?
    };
    let released = costs.released(issuer);
    let earnings = super::sub(before_fund, costs.fund(issuer))?.max(super::zero());
    let share = super::fraction(earnings, u64::from(policy.earnings_fraction_bps), 10_000)?;
    Ok((
        super::add(earnings, released)?,
        super::add(share, released)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::group_by_payer;
    use crate::{FinalDemandPrincipalId, PublicAccountId, PublicProgramKey, PublicProgramReceipt};
    use babylon_kernel::currency::Currency;

    fn due(account: u16, recipient: u16) -> (PublicProgramReceipt, Currency) {
        let id = |n: u16| {
            let mut bytes = [0_u8; 32];
            bytes[..2].copy_from_slice(&n.to_be_bytes());
            bytes
        };
        let amount = Currency::from_micro_units(5);
        (
            PublicProgramReceipt {
                period: 1,
                public_account: PublicAccountId::from_bytes(id(account)),
                program: PublicProgramKey::new("p").expect("a key"),
                recipient: FinalDemandPrincipalId::from_bytes(id(recipient)),
                rank: 0,
                covered_persons: 1,
                due: amount,
                paid: Currency::from_micro_units(0),
                unfunded: amount,
            },
            amount,
        )
    }

    /// Two thousand budgets with two thousand dues: grouped in one pass, each keeping its order. It
    /// is there to catch a return of a scan of every due for each budget, not to time it.
    #[test]
    fn two_thousand_budgets_group_their_dues_in_order() {
        let dues: Vec<_> = (0..2_000_u16)
            .flat_map(|n| [due(n, n), due(n, n.wrapping_add(1))])
            .collect();
        let grouped = group_by_payer(dues.clone());
        assert_eq!(grouped.len(), 2_000);
        for (account, rows) in &grouped {
            let expected: Vec<_> = dues
                .iter()
                .filter(|d| d.0.public_account == *account)
                .cloned()
                .collect();
            assert_eq!(rows, &expected);
        }
    }
}
