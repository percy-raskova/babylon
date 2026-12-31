//! Employers move pay by A15 (ADR323, PF4), where the market policy sets `employers_move_pay`.
//!
//! At a close staffed in place, each workplace that pays a wage weighs its own accounts once:
//!
//! - It raises its rate one step when it could not fill the hours it asked for: after the people of its place
//!   who look for work were taken on, it still lacks persons. A business that lost money in the closed period
//!   holds its rate instead, short or not, and raises again once a period closes without a loss (ADR474).
//! - Otherwise it cuts its rate one step when it lost money in the closed period (its net income is under
//!   nothing, a sign and not a level) and the people of its place who look for work, and would take its pay
//!   at the lower rate, are at least as many as the persons it keeps at work. A person on the benefit takes no
//!   work that pays less for a period than the benefit does (A15: "Nobody takes work for less than their
//!   benefit"): the benefit is the floor.
//! - A public office has no loss of its own: it runs on its public body's money (ADR325 N3). It weighs what its
//!   grants of the closed period asked for against what its public body paid, and cuts as above only where the body
//!   left part of that unpaid (ADR472).
//! - A workplace whose people withheld hours this period moves no pay: that fight is PF7's.
//! - A workplace a contract covers does not cut until the contract's last period (PF11, ADR323 F6). It may still
//!   raise: a contract holds pay up, not down. The organization's book keeps its contracts; the tick tells the
//!   close which workplaces they cover at this close (`staff_in_places_under_contracts`).
//!
//! The comparisons are of the workplace's own amounts: persons against persons, a period's pay against a
//! period's benefit, and the sign of its own net income. No constant sets where an answer turns. The step is
//! the size of a move, not a threshold. Every sum and product is checked.

use crate::{
    AccountId, EmploymentTerms, IncomeReceipt, LaborCompensation, MaterialCircuitError,
    MonetaryCircuit, PlaceStaffing, PublicAccountId, PublicAllocation, PublicBudgetReceipt,
    PublicProgram, PublicProgramReceipt, PublicProgramTerms, PublicTransferTreatment, SiteId,
    StaffingMemberId, StaffingMemberState, StaffingPlace, StaffingPoolId, StaffingPoolState,
    UnitId,
};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// Designed (A15; ADR323, call 38): a step of pay at the national figures is 250 basis points of the rate.
/// The design reads it of the opening wage, which the state does not keep; the step here is of the rate as it
/// stands at the close, rounded down to the micro-unit.
pub const PAY_STEP_BPS: i128 = 250;

/// Why an employer moved its pay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayStepCause {
    /// It lost money, or its public body left it short, and people looking for work in its place would take its
    /// people's places at the lower rate.
    Cut,
    /// It could not fill the hours it asked for.
    Raise,
}

/// One employer's step of pay at a close (PF4): the rate of every wage row of `(site_id, unit_id)` from the first
/// hour of the next period. The source a later step turns into a capital strike event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PayStepReceipt {
    /// The period that closed.
    pub period: u64,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The rate of an hour before.
    pub old_rate: Currency,
    /// The rate of an hour from the next period.
    pub new_rate: Currency,
    /// Why.
    pub cause: PayStepCause,
}

/// What the closed period left a workplace short of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortfall {
    /// Nothing: a business that lost no money, or a public office whose grants were paid in full.
    Nothing,
    /// A business lost money.
    Loss,
    /// A public office's public body did not pay all its grants asked for.
    UnpaidGrant,
}

/// What one workplace's employer reads of its own accounts at a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Employer {
    /// Its rate of an hour: the highest wage of its rows.
    pub(crate) rate: Currency,
    /// Whether the closed period left it short of money, and how.
    pub(crate) shortfall: Shortfall,
    /// The persons it keeps at work in the next period, after the moves of its place.
    pub(crate) employed: u64,
    /// The persons it still lacks for the hours it asked for, after the moves of its place.
    pub(crate) short: u64,
    /// The hours of one person in a period.
    pub(crate) hours_per_person: u64,
    /// Whether its people withheld hours in the closed period.
    pub(crate) struck: bool,
    /// Whether a contract covers it at this close, so that it does not cut (PF11).
    pub(crate) contracted: bool,
}

/// People of a place who look for work, all drawing the same benefit a person for a period (nothing where no
/// record of layoffs covers them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Seekers {
    /// How many.
    pub(crate) persons: u64,
    /// What one of them draws for a period.
    pub(crate) benefit: Currency,
}

/// One step of `rate`: `PAY_STEP_BPS` of it, rounded down.
fn step_of(rate: Currency) -> Result<Currency, MaterialCircuitError> {
    rate.micro_units()
        .checked_mul(PAY_STEP_BPS)
        .map(|product| Currency::from_micro_units(product / 10_000))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The employer's decision: the cause and the new rate, or `None` where it keeps its rate.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn decide(
    employer: &Employer,
    seekers: &[Seekers],
) -> Result<Option<(PayStepCause, Currency)>, MaterialCircuitError> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    if employer.struck || employer.rate.micro_units() <= 0 {
        return Ok(None);
    }
    let step = step_of(employer.rate)?;
    if step.micro_units() == 0 {
        return Ok(None);
    }
    if employer.short > 0 {
        // ADR474: a business that is losing money does not raise, so pay stops where it has eaten the profit.
        if employer.shortfall == Shortfall::Loss {
            return Ok(None);
        }
        let raised = employer
            .rate
            .micro_units()
            .checked_add(step.micro_units())
            .ok_or(arithmetic)?;
        return Ok(Some((
            PayStepCause::Raise,
            Currency::from_micro_units(raised),
        )));
    }
    if employer.shortfall == Shortfall::Nothing || employer.employed == 0 || employer.contracted {
        return Ok(None);
    }
    let cut = employer
        .rate
        .micro_units()
        .checked_sub(step.micro_units())
        .ok_or(arithmetic)?;
    if cut <= 0 {
        return Ok(None);
    }
    let pay = cut
        .checked_mul(i128::from(employer.hours_per_person))
        .ok_or(arithmetic)?;
    let mut willing = 0_u64;
    for group in seekers {
        if group.benefit.micro_units() <= pay {
            willing = willing.checked_add(group.persons).ok_or(arithmetic)?;
        }
    }
    if willing < employer.employed {
        return Ok(None);
    }
    Ok(Some((PayStepCause::Cut, Currency::from_micro_units(cut))))
}

/// The rate of an hour at each workplace that pays a wage (PF1), as staffing reads it: the highest wage of its rows.
#[must_use]
pub fn workplace_rates(economy: &MonetaryCircuit) -> BTreeMap<(SiteId, UnitId), Currency> {
    let mut rates = BTreeMap::new();
    for term in &economy.employment {
        if let LaborCompensation::Wage(rate) = term.compensation {
            let held = rates.entry((term.site_id, term.unit_id)).or_insert(rate);
            *held = (*held).max(rate);
        }
    }
    rates
}

/// What the employers' decisions read of the close, each keyed once.
struct Reading<'a> {
    economy: &'a MonetaryCircuit,
    staffed: &'a PlaceStaffing,
    /// Each member's employment term.
    terms: BTreeMap<StaffingMemberId, &'a EmploymentTerms>,
    /// Each pool after the moves.
    pools: BTreeMap<StaffingPoolId, &'a StaffingPoolState>,
    /// Each pool's members after the moves.
    members: BTreeMap<StaffingPoolId, &'a [StaffingMemberState]>,
    /// Each member's record of layoffs for the next period, after the moves.
    records: BTreeMap<StaffingMemberId, &'a [u64]>,
}

impl<'a> Reading<'a> {
    fn new(economy: &'a MonetaryCircuit, staffed: &'a PlaceStaffing) -> Self {
        Self {
            economy,
            staffed,
            terms: economy
                .employment
                .iter()
                .map(|term| (term.member_id, term))
                .collect(),
            pools: staffed
                .state
                .pools()
                .iter()
                .map(|pool| (pool.binding().pool_id(), pool))
                .collect(),
            members: staffed
                .members
                .iter()
                .map(|row| (row.pool_id, row.members.as_slice()))
                .collect(),
            records: staffed
                .records
                .iter()
                .flatten()
                .map(|(member, cohorts)| (*member, cohorts.as_slice()))
                .collect(),
        }
    }

    fn pool(&self, pool: StaffingPoolId) -> Result<&'a StaffingPoolState, MaterialCircuitError> {
        self.pools
            .get(&pool)
            .copied()
            .ok_or(MaterialCircuitError::PublicProgramInvariant)
    }

    /// What one person of `member` covered by a record of layoffs at `age` (periods since the layoff, as the
    /// record counts them for the next period) draws for a period, over every program that pays after a layoff
    /// to the member's household: the program's own arithmetic, for one person. Nothing where the member pays
    /// no wage.
    fn benefit(
        &self,
        member: StaffingMemberId,
        hours_per_person: u64,
        age: usize,
    ) -> Result<Currency, MaterialCircuitError> {
        let Some(term) = self.terms.get(&member) else {
            return Ok(Currency::from_micro_units(0));
        };
        let LaborCompensation::Wage(wage) = term.compensation else {
            return Ok(Currency::from_micro_units(0));
        };
        let mut one = vec![0_u64; age];
        one.push(1);
        let mut total = 0_i128;
        for program in &self.economy.financial.programs {
            let PublicProgramTerms::AfterLayoff {
                wage_share_bps,
                half_periods,
            } = program.terms
            else {
                continue;
            };
            if !program.recipients.contains(&term.payee) {
                continue;
            }
            let (_, due) = crate::financial::layoff_due(
                wage,
                hours_per_person,
                wage_share_bps,
                half_periods,
                &one,
            )?;
            total = total
                .checked_add(due.micro_units())
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(Currency::from_micro_units(total))
    }

    /// The people of a place who look for work after the moves, by what each draws: every member's reserve,
    /// the persons a record of layoffs covers by their age and the rest at nothing.
    fn seekers(&self, place: &StaffingPlace) -> Result<Vec<Seekers>, MaterialCircuitError> {
        let invariant = MaterialCircuitError::PublicProgramInvariant;
        let mut seekers = Vec::new();
        for pool_id in &place.pools {
            let hours = self.pool(*pool_id)?.binding().policy().hours_per_person();
            let members = self.members.get(pool_id).copied().ok_or(invariant)?;
            for member in members {
                let id = member.binding().member_id();
                let cohorts = self.records.get(&id).copied().unwrap_or(&[]);
                let mut covered = 0_u64;
                for (age, &persons) in cohorts.iter().enumerate() {
                    covered = covered
                        .checked_add(persons)
                        .ok_or(MaterialCircuitError::Arithmetic)?;
                    if persons > 0 {
                        seekers.push(Seekers {
                            persons,
                            benefit: self.benefit(id, hours, age)?,
                        });
                    }
                }
                let uncovered = member.reserve().checked_sub(covered).ok_or(invariant)?;
                if uncovered > 0 {
                    seekers.push(Seekers {
                        persons: uncovered,
                        benefit: Currency::from_micro_units(0),
                    });
                }
            }
        }
        Ok(seekers)
    }
}

/// The workplaces the closed period left short of money, from every account's net income. A business is, where its
/// net income is under nothing (none where the close kept no income statement for it). A public office, a workplace that some public body grants its
/// operating money or its agency's payroll, is where a grant asked for more than the body paid (ADR472): what it
/// spends above its grants is its body's money from an earlier period, and no loss. What the body set aside out of a
/// force's payroll for its contracts (`set_aside`, ADR484) costs it police, and is no want of money.
fn short_of_money(
    allocations: &[PublicAllocation],
    income: impl IntoIterator<Item = (AccountId, Currency)>,
    grants: &[PublicBudgetReceipt],
    set_aside: &BTreeMap<PublicAccountId, i128>,
) -> BTreeMap<SiteId, Shortfall> {
    let granted = |recipient, treatment| match (recipient, treatment) {
        (
            AccountId::Site(site),
            PublicTransferTreatment::ProviderOperatingGrant
            | PublicTransferTreatment::AgencyPayroll,
        ) => Some(site),
        _ => None,
    };
    let offices: BTreeSet<SiteId> = allocations
        .iter()
        .filter_map(|row| granted(row.recipient, row.treatment))
        .collect();
    let lost = income
        .into_iter()
        .filter_map(|(account, net_income)| match account {
            AccountId::Site(site) if net_income.micro_units() < 0 => Some(site),
            _ => None,
        })
        .filter(|site| !offices.contains(site))
        .map(|site| (site, Shortfall::Loss));
    let unpaid = grants
        .iter()
        .filter(|row| {
            let aside = match row.treatment {
                PublicTransferTreatment::AgencyPayroll => set_aside.get(&row.public_account),
                _ => None,
            };
            row.unfunded.micro_units() > aside.copied().unwrap_or(0)
        })
        .filter_map(|row| granted(row.recipient, row.treatment))
        .map(|site| (site, Shortfall::UnpaidGrant));
    lost.chain(unpaid).collect()
}

/// The receipts of the closed period the employers read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClosedPeriod<'a> {
    pub(crate) period: u64,
    pub(crate) income: &'a [IncomeReceipt],
    pub(crate) public_budgets: &'a [PublicBudgetReceipt],
    pub(crate) public_programs: &'a [PublicProgramReceipt],
}

/// What each public body paid under its set-aside this period.
fn set_aside(
    programs: &[PublicProgram],
    receipts: &[PublicProgramReceipt],
) -> BTreeMap<PublicAccountId, i128> {
    let mut paid = BTreeMap::new();
    for program in programs
        .iter()
        .filter(|program| program.terms == PublicProgramTerms::SetAside)
    {
        let rows = receipts.iter().filter(|row| row.program == program.key);
        paid.insert(
            program.payer,
            rows.map(|row| row.paid.micro_units()).sum::<i128>(),
        );
    }
    paid
}

/// What the employers of a close staffed in place decide of their pay (PF4), in site and unit order. Each
/// workplace that pays a wage weighs its own accounts against the people of its own place; one in `contracted`
/// does not cut (PF11).
///
/// # Errors
/// `Arithmetic` on overflow; `PublicProgramInvariant` for a staffing whose records cover more people than look
/// for work, or a place's pool the staffing does not hold.
pub(crate) fn employers_decide(
    economy: &MonetaryCircuit,
    closed: ClosedPeriod<'_>,
    withheld: &BTreeMap<SiteId, u64>,
    contracted: &BTreeSet<(SiteId, UnitId)>,
    staffed: &PlaceStaffing,
    places: &[StaffingPlace],
) -> Result<Vec<PayStepReceipt>, MaterialCircuitError> {
    let reading = Reading::new(economy, staffed);
    let rates = workplace_rates(economy);
    let short_of_money = short_of_money(
        &economy.financial.public_allocations,
        closed
            .income
            .iter()
            .map(|row| (row.account, row.net_income)),
        closed.public_budgets,
        &set_aside(&economy.financial.programs, closed.public_programs),
    );
    let mut steps = Vec::new();
    for place in places {
        let seekers = reading.seekers(place)?;
        for pool_id in &place.pools {
            let pool = reading.pool(*pool_id)?;
            let (site_id, unit_id) = (pool.binding().site_id(), pool.binding().unit_id());
            let Some(&rate) = rates.get(&(site_id, unit_id)) else {
                continue;
            };
            let employer = Employer {
                rate,
                shortfall: short_of_money
                    .get(&site_id)
                    .copied()
                    .unwrap_or(Shortfall::Nothing),
                employed: pool.employed(),
                short: short_of(reading.staffed, *pool_id),
                hours_per_person: pool.binding().policy().hours_per_person(),
                struck: withheld.get(&site_id).is_some_and(|hours| *hours > 0),
                contracted: contracted.contains(&(site_id, unit_id)),
            };
            if let Some((cause, new_rate)) = decide(&employer, &seekers)? {
                steps.push(PayStepReceipt {
                    period: closed.period,
                    site_id,
                    unit_id,
                    old_rate: rate,
                    new_rate,
                    cause,
                });
            }
        }
    }
    steps.sort_by_key(|row| (row.site_id, row.unit_id));
    Ok(steps)
}

/// The persons a pool still lacks after the moves.
fn short_of(staffed: &PlaceStaffing, pool: StaffingPoolId) -> u64 {
    staffed.short.get(&pool).copied().unwrap_or(0)
}

/// Apply the steps at the close's boundary: every wage row of each step's workplace takes its new rate, which
/// holds from the first hour of the next period (PF1).
///
/// # Errors
/// `MarketClearingInvariant` for a step whose old rate is not the workplace's rate as the state holds it, or a
/// workplace with no wage row.
pub(crate) fn apply_steps(
    economy: &mut MonetaryCircuit,
    steps: &[PayStepReceipt],
) -> Result<(), MaterialCircuitError> {
    let rates = workplace_rates(economy);
    let mut stepped = BTreeMap::new();
    for step in steps {
        let workplace = (step.site_id, step.unit_id);
        if rates.get(&workplace) != Some(&step.old_rate) || step.new_rate.micro_units() <= 0 {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        stepped.insert(workplace, step.new_rate);
    }
    for term in &mut economy.employment {
        if let (Some(&rate), LaborCompensation::Wage(_)) = (
            stepped.get(&(term.site_id, term.unit_id)),
            &term.compensation,
        ) {
            term.compensation = LaborCompensation::Wage(rate);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{decide, short_of_money, Employer, PayStepCause, Seekers, Shortfall};
    use crate::{
        AccountId, MaterialCircuitError, PublicAccountId, PublicAllocation, PublicBudgetReceipt,
        PublicTransferTreatment, SiteId,
    };
    use babylon_kernel::currency::Currency;
    use std::collections::BTreeMap;

    /// `$10` an hour at the national step is `$0.25`.
    const RATE: i128 = 10_000_000;
    const STEP: i128 = 250_000;
    const HOURS: u64 = 160;

    fn money(micro: i128) -> Currency {
        Currency::from_micro_units(micro)
    }

    fn employer(shortfall: Shortfall, employed: u64, short: u64) -> Employer {
        Employer {
            rate: money(RATE),
            shortfall,
            employed,
            short,
            hours_per_person: HOURS,
            struck: false,
            contracted: false,
        }
    }

    fn looking(persons: u64, benefit: i128) -> Seekers {
        Seekers {
            persons,
            benefit: money(benefit),
        }
    }

    #[test]
    fn a_losing_workplace_that_could_be_replaced_cuts_one_step() {
        let decided = decide(
            &employer(Shortfall::Loss, 3, 0),
            &[looking(2, 0), looking(1, 0)],
        );
        assert_eq!(
            decided,
            Ok(Some((PayStepCause::Cut, money(RATE - STEP)))),
            "a loss and three seekers for three places is one step down, no more"
        );
    }

    #[test]
    fn a_losing_workplace_that_could_not_be_replaced_keeps_its_rate() {
        assert_eq!(
            decide(&employer(Shortfall::Loss, 3, 0), &[looking(2, 0)]),
            Ok(None),
            "two seekers cannot take three places"
        );
        assert_eq!(
            decide(&employer(Shortfall::Loss, 3, 0), &[]),
            Ok(None),
            "nobody looks for work"
        );
    }

    #[test]
    fn a_workplace_that_is_not_short_of_money_does_not_cut() {
        assert_eq!(
            decide(&employer(Shortfall::Nothing, 3, 0), &[looking(9, 0)]),
            Ok(None)
        );
    }

    /// ADR325 N3 and ADR472: a public office that spends more than its grants has lost nothing of its own; it is short
    /// only where its public body paid less than a grant or its agency's payroll asked for.
    #[test]
    fn a_public_office_is_short_of_money_only_where_its_public_body_was() {
        let body = PublicAccountId::from_bytes([1; 32]);
        let site = |tag: u8| SiteId::from_bytes([tag; 32]);
        let [business, paid_in_full, underpaid, force] = [site(2), site(3), site(4), site(5)];
        let rows = [
            (
                paid_in_full,
                PublicTransferTreatment::ProviderOperatingGrant,
            ),
            (underpaid, PublicTransferTreatment::ProviderOperatingGrant),
            (force, PublicTransferTreatment::AgencyPayroll),
        ];
        let allocations = rows.map(|(office, treatment)| PublicAllocation {
            public_account: body,
            recipient: AccountId::Site(office),
            treatment,
            priority: 0,
            amount_per_period: money(10),
        });
        let receipt = |(office, treatment), paid: i128| PublicBudgetReceipt {
            period: 1,
            public_account: body,
            recipient: AccountId::Site(office),
            treatment,
            priority: 0,
            requested: money(10),
            paid: money(paid),
            unfunded: money(10 - paid),
        };
        let income = [business, paid_in_full, underpaid, force]
            .map(|site| (AccountId::Site(site), money(-1)));
        assert_eq!(
            short_of_money(
                &allocations,
                income,
                &[
                    receipt(rows[0], 10),
                    receipt(rows[1], 9),
                    receipt(rows[2], 0)
                ],
                &BTreeMap::from([(body, 9)])
            ),
            BTreeMap::from([
                (business, Shortfall::Loss),
                (underpaid, Shortfall::UnpaidGrant),
                (force, Shortfall::UnpaidGrant),
            ])
        );
        assert_eq!(
            short_of_money(&allocations, income, &[], &BTreeMap::new()),
            BTreeMap::from([(business, Shortfall::Loss)]),
            "a grant that asked for nothing leaves no receipt"
        );
        let bought = short_of_money(
            &allocations,
            [],
            &[receipt(rows[1], 9), receipt(rows[2], 9)],
            &BTreeMap::from([(body, 1)]),
        );
        assert_eq!(
            bought,
            BTreeMap::from([(underpaid, Shortfall::UnpaidGrant)]),
            "what contracts took from a force cuts nobody's pay (ADR484)"
        );
    }

    #[test]
    fn a_workplace_that_cannot_fill_its_hours_raises_one_step() {
        assert_eq!(
            decide(&employer(Shortfall::Nothing, 3, 2), &[]),
            Ok(Some((PayStepCause::Raise, money(RATE + STEP)))),
            "hands short is one step up"
        );
        assert_eq!(
            decide(&employer(Shortfall::Nothing, 0, 1), &[]),
            Ok(Some((PayStepCause::Raise, money(RATE + STEP))))
        );
    }

    /// ADR474 (Director, 2026-12-25: "No raise at a loss").
    #[test]
    fn a_business_short_of_hands_holds_its_pay_while_it_loses_money() {
        assert_eq!(
            decide(&employer(Shortfall::Loss, 3, 2), &[]),
            Ok(None),
            "no raise at a loss"
        );
        assert_eq!(
            decide(&employer(Shortfall::Loss, 3, 2), &[looking(9, 0)]),
            Ok(None),
            "it holds: a workplace that lacks hands does not cut either"
        );
        assert_eq!(
            decide(&employer(Shortfall::UnpaidGrant, 3, 2), &[]),
            Ok(Some((PayStepCause::Raise, money(RATE + STEP)))),
            "a public office has no loss of its own"
        );
    }

    /// ADR474: the loss of one period holds pay for that period alone, and takes nothing back.
    #[test]
    fn one_period_s_loss_holds_pay_for_one_period() {
        let mut rate = money(RATE);
        let mut paid = Vec::new();
        for shortfall in [Shortfall::Nothing, Shortfall::Loss, Shortfall::Nothing] {
            let employer = Employer {
                rate,
                ..employer(shortfall, 3, 2)
            };
            if let Some((_, next)) = decide(&employer, &[looking(9, 0)]).expect("small amounts") {
                rate = next;
            }
            paid.push(rate);
        }
        let raised = money(RATE + STEP);
        assert_eq!(paid[..2], [raised, raised], "the loss moves nothing");
        assert!(paid[2] > raised, "the raise after it goes on from there");
    }

    #[test]
    fn the_benefit_is_the_floor() {
        let pay = (RATE - STEP) * i128::from(HOURS);
        assert_eq!(
            decide(&employer(Shortfall::Loss, 3, 0), &[looking(3, pay)]),
            Ok(Some((PayStepCause::Cut, money(RATE - STEP)))),
            "a benefit equal to the cut pay does not hold the seekers back"
        );
        assert_eq!(
            decide(&employer(Shortfall::Loss, 3, 0), &[looking(3, pay + 1)]),
            Ok(None),
            "nobody takes work for less than their benefit, so nobody could replace them"
        );
        assert_eq!(
            decide(
                &employer(Shortfall::Loss, 3, 0),
                &[looking(2, 0), looking(5, pay + 1)]
            ),
            Ok(None),
            "only those for whom the pay beats the benefit count"
        );
    }

    #[test]
    fn a_struck_or_empty_workplace_moves_nothing() {
        let struck = Employer {
            struck: true,
            ..employer(Shortfall::Nothing, 3, 2)
        };
        assert_eq!(
            decide(&struck, &[looking(9, 0)]),
            Ok(None),
            "PF7 decides a stoppage"
        );
        assert_eq!(
            decide(&employer(Shortfall::Loss, 0, 0), &[looking(9, 0)]),
            Ok(None),
            "a cut is of the pay of people already at work"
        );
    }

    /// PF11: until its contract's last period the employer does not cut, however it loses; it may still raise.
    #[test]
    fn a_contracted_workplace_does_not_cut_but_may_raise() {
        let losing = Employer {
            contracted: true,
            ..employer(Shortfall::Loss, 3, 0)
        };
        assert_eq!(
            decide(&losing, &[looking(9, 0)]),
            Ok(None),
            "a contract covers it: no cut until the last period"
        );
        let short = Employer {
            contracted: true,
            ..employer(Shortfall::Nothing, 3, 2)
        };
        assert_eq!(
            decide(&short, &[]),
            Ok(Some((PayStepCause::Raise, money(RATE + STEP)))),
            "a contract holds pay up, not down"
        );
    }

    #[test]
    fn a_rate_too_small_to_step_holds() {
        let tiny = Employer {
            rate: money(39),
            ..employer(Shortfall::Loss, 1, 1)
        };
        assert_eq!(decide(&tiny, &[looking(9, 0)]), Ok(None));
    }

    #[test]
    fn overflow_is_refused() {
        let huge = Employer {
            rate: money(i128::MAX),
            ..employer(Shortfall::Loss, 1, 1)
        };
        assert_eq!(decide(&huge, &[]), Err(MaterialCircuitError::Arithmetic));
        let long = Employer {
            hours_per_person: u64::MAX,
            rate: money(i128::MAX / 250),
            ..employer(Shortfall::Loss, 1, 0)
        };
        assert_eq!(
            decide(&long, &[looking(9, 0)]),
            Err(MaterialCircuitError::Arithmetic),
            "a period's pay past the largest amount"
        );
        let many = [looking(u64::MAX, 0), looking(1, 0)];
        assert_eq!(
            decide(&employer(Shortfall::Loss, 1, 0), &many),
            Err(MaterialCircuitError::Arithmetic)
        );
    }
}
