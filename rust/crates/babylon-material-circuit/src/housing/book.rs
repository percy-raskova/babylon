//! The arithmetic of a place's homes over one period (ADR430): who pays rent, who falls behind, what each
//! landlord collects and pays on, and which tenancies move along the law's steps. Whole homes and whole
//! micro-units only; no draw, and no money made or lost: every amount becomes a payment between two accounts.
//!
//! A household group is a pool with one purse, and two things leave a tenant of it without the rent. Its
//! households with nobody at work (`Group::out_of_work`) lack the part of the group's money that is wages, so the
//! more of it comes as relief or a pension, the fewer of them fall behind. And a tenant hands over
//! only a stated part of its money for rent, so where the group's money does not stretch, fewer pay. Of the
//! homes already behind, a stated share has money again each period; the rest stay behind and move a step on.

use super::owners::{Loans, Owners};
use super::waiting::{AfterTerms, Waiting};
use super::{HousingPayment, HousingPaymentKind};
use crate::{
    AccountId, CompanyId, FinalDemandPrincipalId, MaterialCircuitError, OrganizationAccountId,
};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

const BPS: u128 = 10_000;
/// Micro-units in a dollar.
const MICROS: u128 = 1_000_000;

pub(super) type Result<T> = StdResult<T, MaterialCircuitError>;

/// The figures of a place's courts and fights, each a field of the place's node that a mod can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    /// The homes the court's officers can clear in one period.
    pub removals: u64,
    /// The most of its money a tenant hands over for rent, in basis points.
    pub rent_share_bps: u64,
    /// Of the homes behind on rent, the share that has money again a period later, in basis points.
    pub catch_up_bps: u64,
    /// The cut in rent a landlord concedes when it gives way, in basis points.
    pub strike_cut_bps: u64,
    /// The periods of withheld rent after which the court orders it paid to the landlord.
    pub court_periods: u64,
    /// The mortgage payments missed in a row after which the lender takes the rents.
    pub lender_periods: u64,
    /// The homes one tenants' meeting brings into the committee.
    pub meeting_homes: u64,
    /// The hours the court's officers can give one removal: people whose hours at the door pass them stop it.
    pub officer_hours: u64,
    /// The hours each home of the committee there gives when people stand at a door.
    pub neighbor_hours: u64,
    /// What losing a home does afterwards.
    pub after: AfterTerms,
}

/// One household group of the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub principal: FinalDemandPrincipalId,
    /// Its households.
    pub households: u64,
    /// Its households that live in a home they own.
    pub owned: u64,
    /// Its households without a home.
    pub unhoused: u64,
    /// How they wait for one, and the group's record of removals.
    pub waiting: Waiting,
    /// Its people looking for work, and all its people at work or looking.
    pub out_of_work: (u64, u64),
    /// The wages it was paid in the period, in micro-units.
    pub wages: i128,
    /// The money it had as its rent fell due, in micro-units.
    pub money: i128,
}

/// One household group's homes with one landlord. `late`, `filed` and `ordered` are apart from each other: a
/// home behind on rent stands at exactly one step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tenancy {
    /// The group, by its place in the book.
    pub group: usize,
    pub homes: u64,
    /// Behind on rent, with no case.
    pub late: u64,
    /// Behind, and the landlord has filed.
    pub filed: u64,
    /// Behind, with an order of eviction.
    pub ordered: u64,
    pub owed_late: i128,
    pub owed_filed: i128,
    pub owed_ordered: i128,
    /// Homes in the tenants' committee.
    pub committee: u64,
    /// Homes withholding rent together.
    pub striking: u64,
    /// What they hold in the strike's account.
    pub held: i128,
    /// Homes cleared by the court's officers this period.
    pub evicted: u64,
    /// Homes the officers left because people stood at their doors.
    pub stopped: u64,
    /// Homes taken by households without one this period.
    pub moved_in: u64,
    /// Of those late, the ones whose landlord demanded the rent as the period opened and who still owe it.
    pub demanded: u64,
    pub owed_demanded: i128,
}

impl Tenancy {
    fn behind(&self) -> u64 {
        self.late + self.filed + self.ordered
    }
    fn current(&self) -> u64 {
        self.homes - self.behind()
    }
    fn owed(&self) -> i128 {
        self.owed_late + self.owed_filed + self.owed_ordered
    }
}

/// How a rent strike ended this period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrikeEnd {
    #[default]
    None,
    /// The landlord gave way.
    Won,
    /// The court ordered the withheld rent paid.
    Lost,
    /// The tenants ended it.
    Ended,
}

/// What a landlord decided by its rules at the end of the last period, carried out in this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decided {
    /// It files on every tenant behind on rent.
    pub files: bool,
    /// It gives way to the rent strike.
    pub gives_way: bool,
    /// It buys homes a lender took.
    pub buys: bool,
}

/// A landlord: an organization that owns homes, with its books.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landlord {
    pub account: OrganizationAccountId,
    /// The account a rent strike against it pays into.
    pub strike_account: OrganizationAccountId,
    /// The company its mortgage is owed to.
    pub lender: Option<CompanyId>,
    /// The households that own it, each with its share.
    pub owners: Vec<(FinalDemandPrincipalId, u64)>,
    pub homes: u64,
    /// The rent of an empty home.
    pub asking: i128,
    /// The mean rent of a let home.
    pub sitting: i128,
    /// What it must get for a home: rent never falls below it.
    pub floor: i128,
    /// What falls due to its lender each period.
    pub mortgage: i128,
    /// What it keeps in hand before its owners take the rest.
    pub reserve: i128,
    /// Mortgage payments missed in a row.
    pub missed: u64,
    /// Whether its lender takes the rents.
    pub receiver: bool,
    /// Periods the running rent strike has withheld.
    pub strike_periods: u64,
    pub decided: Decided,
    pub tenants: Vec<Tenancy>,
    // What the period did.
    pub cash: i128,
    pub collected: i128,
    pub taken: i128,
    pub new_filings: u64,
    pub new_orders: u64,
    pub evicted: u64,
    pub turned_away: u64,
    pub stood_empty: u64,
    /// Homes it bought from a lender this period.
    pub bought: u64,
    /// Of its homes, those it lets to nobody with a record, in basis points.
    pub closed_bps: u64,
    /// Of its empty homes, those it would let to someone with a record.
    pub open_empty: u64,
    pub strike_end: StrikeEnd,
}

impl Landlord {
    /// Homes let.
    #[must_use]
    pub fn let_homes(&self) -> u64 {
        self.tenants.iter().map(|row| row.homes).sum()
    }
    /// Homes empty.
    #[must_use]
    pub fn empty(&self) -> u64 {
        self.homes.saturating_sub(self.let_homes())
    }
    /// Its homes that someone with a record can rent.
    #[must_use]
    pub fn open_homes(&self) -> u64 {
        self.homes - self.closed_homes()
    }
    fn closed_homes(&self) -> u64 {
        let closed = u128::from(self.homes) * u128::from(self.closed_bps.min(10_000)) / BPS;
        u64::try_from(closed).unwrap_or(self.homes)
    }
    /// The mean rent of the let homes, those let in the period at the asking rent. It moves once every tenant has
    /// paid, since nobody's rent changes because someone else moved in.
    fn mean_with_newcomers(&mut self) -> Result<()> {
        let new: u64 = self.tenants.iter().map(|row| row.moved_in).sum();
        if new > 0 {
            let homes = self.let_homes();
            self.sitting = times(self.sitting, homes - new)?
                .checked_add(times(self.asking, new)?)
                .ok_or(MaterialCircuitError::Arithmetic)?
                / i128::from(homes);
        }
        Ok(())
    }
    /// Keep the empty homes open to someone with a record inside what its homes allow, after homes were let,
    /// bought or left, or it changed whom it takes.
    pub(super) fn settle_open(&mut self) {
        let empty = self.empty();
        let least = empty.saturating_sub(self.closed_homes());
        self.open_empty = self
            .open_empty
            .clamp(least, empty.min(self.open_homes()).max(least));
    }
    /// Homes behind on rent, at any step.
    #[must_use]
    pub fn behind(&self) -> u64 {
        self.tenants.iter().map(Tenancy::behind).sum()
    }
    /// Rent owed to it.
    #[must_use]
    pub fn owed(&self) -> i128 {
        self.tenants.iter().map(Tenancy::owed).sum()
    }
    /// Homes on rent strike.
    #[must_use]
    pub fn striking(&self) -> u64 {
        self.tenants.iter().map(|row| row.striking).sum()
    }
    /// What the strike holds.
    #[must_use]
    pub fn held(&self) -> i128 {
        self.tenants.iter().map(|row| row.held).sum()
    }
}

/// Whose removals the organization's people stand against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorAt {
    /// The tenants of the landlord at this place in the book.
    Landlord(usize),
    /// The owners put out for the lender of their loans.
    Lender,
}

/// The people at the doors of one landlord's tenants or one lender's borrowers this period, and the hours the
/// organization's people give there. Those of the homes' own committee come on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Door {
    pub at: DoorAt,
    pub hours: u64,
}

/// A place's homes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub terms: Terms,
    pub groups: Vec<Group>,
    pub landlords: Vec<Landlord>,
    pub owners: Owners,
    pub door: Option<Door>,
    /// The hours an organization's members give this period to take in households without a home.
    pub taking_in: u64,
}

/// `amount × part ÷ whole`, rounded down, for figures at or above nothing.
pub(super) fn part_of(amount: i128, part: u64, whole: u64) -> Result<i128> {
    if whole == 0 {
        return Ok(0);
    }
    amount
        .checked_mul(i128::from(part))
        .map(|product| product / i128::from(whole))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The part of `whole` that `part` is, in basis points: nothing of nothing, and at most all of it.
pub(super) fn share_bps(part: i128, whole: i128) -> Result<u64> {
    if whole <= 0 {
        return Ok(0);
    }
    let share = part
        .clamp(0, whole)
        .checked_mul(10_000)
        .ok_or(MaterialCircuitError::Arithmetic)?
        / whole;
    u64::try_from(share).map_err(|_| MaterialCircuitError::Arithmetic)
}

pub(super) fn times(rent: i128, homes: u64) -> Result<i128> {
    rent.checked_mul(i128::from(homes))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// `total` split over `weights` by largest remainder, equal remainders to the earlier row. No row gets more
/// than its weight, so a total above the weights' sum gives each row its whole weight.
#[must_use]
pub fn apportion(total: u64, weights: &[u64]) -> Vec<u64> {
    let sum: u128 = weights.iter().map(|w| u128::from(*w)).sum();
    if sum == 0 || u128::from(total) >= sum {
        return weights.to_vec();
    }
    let mut left = total;
    let mut rows: Vec<(u128, usize)> = Vec::with_capacity(weights.len());
    let mut shares = Vec::with_capacity(weights.len());
    for (at, weight) in weights.iter().enumerate() {
        let product = u128::from(total) * u128::from(*weight);
        // At most `weight`, since `total` is below the sum.
        let share = u64::try_from(product / sum).unwrap_or(*weight);
        shares.push(share);
        left -= share;
        rows.push((product % sum, at));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, at) in rows {
        if left == 0 {
            break;
        }
        if shares[at] < weights[at] {
            shares[at] += 1;
            left -= 1;
        }
    }
    shares
}

/// One group of homes that owe the same: its landlord, its tenancy, its step and what each must find.
struct Cell {
    landlord: usize,
    tenancy: usize,
    step: Step,
    homes: u64,
    /// The homes that cannot pay this period.
    short: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Ordered,
    Filed,
    Late,
    Current,
}

/// The payments of the period, by payer and payee, so that one row stands for each pair.
#[derive(Default)]
pub(super) struct Payments(BTreeMap<(HousingPaymentKind, AccountId, AccountId), i128>);

impl Payments {
    pub(super) fn add(
        &mut self,
        kind: HousingPaymentKind,
        debtor: AccountId,
        creditor: AccountId,
        amount: i128,
    ) -> Result<()> {
        if amount < 0 {
            return Err(MaterialCircuitError::Arithmetic);
        }
        if amount > 0 {
            let row = self.0.entry((kind, debtor, creditor)).or_insert(0);
            *row = row
                .checked_add(amount)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(())
    }

    fn into_rows(self) -> Vec<HousingPayment> {
        self.0
            .into_iter()
            .map(|((kind, payer, payee), amount)| HousingPayment {
                kind,
                payer,
                payee,
                amount: Currency::from_micro_units(amount),
            })
            .collect()
    }
}

impl Book {
    /// Refuse a book whose homes do not add up.
    ///
    /// # Errors
    /// `HousingInvariant`.
    pub fn check(&self) -> Result<()> {
        let sound = self.landlords.iter().all(|landlord| {
            landlord.let_homes() <= landlord.homes
                && landlord.tenants.iter().all(|row| {
                    row.group < self.groups.len()
                        && row.behind() <= row.homes
                        && row.committee <= row.homes
                        && row.striking <= row.current()
                })
        });
        let waiting = self
            .groups
            .iter()
            .all(|row| row.waiting.sound() && row.waiting.all() == row.unhoused);
        let owned = (0..self.groups.len()).all(|at| self.borrowing(at) <= self.groups[at].owned);
        let known = self
            .owners
            .loans
            .iter()
            .all(|row| row.group < self.groups.len());
        if sound && owned && known && waiting {
            Ok(())
        } else {
            Err(MaterialCircuitError::HousingInvariant)
        }
    }

    /// The homes a group lives in that have a loan, or whose loan was called and whose owners have not left.
    #[must_use]
    pub fn borrowing(&self, group: usize) -> u64 {
        self.owners
            .loans
            .iter()
            .filter(|row| row.group == group)
            .map(Loans::lived_in)
            .sum()
    }

    /// The homes a group rents.
    #[must_use]
    pub fn rented(&self, group: usize) -> u64 {
        self.landlords
            .iter()
            .flat_map(|landlord| &landlord.tenants)
            .filter(|row| row.group == group)
            .map(|row| row.homes)
            .sum()
    }

    /// The period opens: the landlords' filings of last period reach the court, strikes that are over are
    /// settled, rent falls due and is paid by those who have it, households without a home take empty ones they
    /// can pay for, and each landlord pays its lender and its owners. `cash` is each account's money as the
    /// period opens. The rows are canonical for the close.
    ///
    /// # Errors
    /// `HousingInvariant` for a book whose homes do not add up; `Arithmetic` for a sum past its range.
    pub fn open(
        &mut self,
        cash: impl Fn(AccountId) -> Option<i128>,
    ) -> Result<Vec<HousingPayment>> {
        self.check()?;
        let mut payments = Payments::default();
        let terms = self.terms;
        for landlord in &mut self.landlords {
            landlord.cash = cash(AccountId::Organization(landlord.account))
                .ok_or(MaterialCircuitError::HousingInvariant)?;
            landlord.collected = 0;
            landlord.taken = 0;
            landlord.new_filings = 0;
            landlord.new_orders = 0;
            landlord.evicted = 0;
            landlord.turned_away = 0;
            landlord.bought = 0;
            landlord.stood_empty = landlord.empty();
            landlord.strike_end = StrikeEnd::None;
            for row in &mut landlord.tenants {
                row.evicted = 0;
                row.stopped = 0;
                row.moved_in = 0;
                row.demanded = 0;
                row.owed_demanded = 0;
            }
            landlord.settle(terms)?;
        }
        self.settle_payments(&mut payments)?;
        self.tenants_move();
        for group in 0..self.groups.len() {
            let household = AccountId::Household(self.groups[group].principal);
            let purse = cash(household).ok_or(MaterialCircuitError::HousingInvariant)?;
            self.groups[group].money = purse;
            self.collect(group, purse, &mut payments)?;
            self.collect_loans(group, purse, &mut payments)?;
        }
        for landlord in &mut self.landlords {
            landlord.mean_with_newcomers()?;
            landlord.pay_lender(terms, &mut payments)?;
        }
        self.buy_homes(&mut payments)?;
        for landlord in &mut self.landlords {
            landlord.pay_owners(&mut payments)?;
        }
        self.check()?;
        Ok(payments.into_rows())
    }

    /// The money of the strikes that ended goes to the landlord and, for one that won, the cut back to the
    /// tenants.
    fn settle_payments(&mut self, payments: &mut Payments) -> Result<()> {
        let bps = self.terms.strike_cut_bps;
        for landlord in &mut self.landlords {
            if landlord.strike_end == StrikeEnd::None {
                continue;
            }
            let strike = AccountId::Organization(landlord.strike_account);
            for row in &mut landlord.tenants {
                let back = if landlord.strike_end == StrikeEnd::Won {
                    part_of(row.held, bps, 10_000)?
                } else {
                    0
                };
                let paid = row.held - back;
                payments.add(
                    HousingPaymentKind::RentReturned,
                    strike,
                    AccountId::Household(self.groups[row.group].principal),
                    back,
                )?;
                payments.add(
                    HousingPaymentKind::RentReleased,
                    strike,
                    AccountId::Organization(landlord.account),
                    paid,
                )?;
                landlord.collected += paid;
                row.held = 0;
                row.striking = 0;
            }
        }
        Ok(())
    }

    /// One group's rent.
    fn collect(&mut self, group: usize, purse: i128, payments: &mut Payments) -> Result<()> {
        let mut cells = self.cells(group);
        self.mark_short(group, purse, &mut cells);
        // A tenant is as well off as the rest of its group, and keeps the most of its money it must live on.
        let households = self.groups[group].households;
        let tenants = part_of(purse, self.rented(group), households)?;
        let left = part_of(tenants, self.terms.rent_share_bps, 10_000)?;
        let mut due = 0_i128;
        for cell in &cells {
            due = due
                .checked_add(self.cost(cell, cell.homes - cell.short)?)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        if due > left {
            // Not enough in the group's purse: fewer of each kind can pay, by the same share.
            for cell in &mut cells {
                let able = cell.homes - cell.short;
                let pays = i128::from(able)
                    .checked_mul(left)
                    .ok_or(MaterialCircuitError::Arithmetic)?
                    / due;
                cell.short = cell.homes
                    - u64::try_from(pays).map_err(|_| MaterialCircuitError::Arithmetic)?;
            }
        }
        let tenant = AccountId::Household(self.groups[group].principal);
        for cell in &cells {
            self.pay_cell(cell, tenant, payments)?;
        }
        let ready = self.save_for_a_home(group, purse)?;
        let left = part_of(purse, self.groups[group].unhoused, households)?;
        let housed = self.house_seekers(group, tenant, ready, left, payments)?;
        self.found_homes(group, ready, housed)
    }

    /// One group's payments on its home loans.
    fn collect_loans(&mut self, group: usize, purse: i128, payments: &mut Payments) -> Result<()> {
        let Some(lender) = self.owners.lender else {
            return Ok(());
        };
        let household = AccountId::Household(self.groups[group].principal);
        let terms = self.owners.terms;
        let mut loans = std::mem::take(&mut self.owners.loans);
        for row in loans.iter_mut().filter(|row| row.group == group) {
            // An owner is as well off as the rest of its group, and keeps the most of its money it must live on.
            let theirs = part_of(purse, row.paying(), self.groups[group].households)?;
            let left = part_of(theirs, self.terms.rent_share_bps, 10_000)?;
            row.collect(
                terms,
                left,
                |behind, square| self.short(group, purse, behind, square),
                household,
                lender,
                payments,
            )?;
        }
        self.owners.loans = loans;
        Ok(())
    }

    /// Landlords that decided to buy take homes a lender holds, as many as their money past what they keep in hand
    /// covers. The lender is paid what was owed on a home, and its last owner what the price leaves above that.
    fn buy_homes(&mut self, payments: &mut Payments) -> Result<()> {
        let price = self.owners.price;
        let Some(lender) = self.owners.lender.filter(|_| price > 0) else {
            return Ok(());
        };
        let wants: Vec<u64> = self
            .landlords
            .iter()
            .map(|row| {
                if row.decided.buys && !row.receiver {
                    u64::try_from((row.cash - row.reserve).max(0) / price).unwrap_or(u64::MAX)
                } else {
                    0
                }
            })
            .collect();
        let bought = apportion(self.owners.unsold(), &wants);
        for (landlord, homes) in self.landlords.iter_mut().zip(bought) {
            if homes == 0 {
                continue;
            }
            let account = AccountId::Organization(landlord.account);
            let split = self.owners.split_sale(homes);
            for (row, homes) in self.owners.loans.iter_mut().zip(split) {
                let value = times(price, homes)?;
                let owed = row.sell(homes)?.min(value);
                let owner = AccountId::Household(self.groups[row.group].principal);
                for (payee, amount) in [(AccountId::Company(lender), owed), (owner, value - owed)] {
                    payments.add(HousingPaymentKind::HomePurchase, account, payee, amount)?;
                }
                landlord.cash -= value;
            }
            landlord.homes += homes;
            landlord.bought = homes;
            landlord.open_empty += homes - homes * landlord.closed_bps.min(10_000) / 10_000;
        }
        Ok(())
    }

    fn cells(&self, group: usize) -> Vec<Cell> {
        let mut cells = Vec::new();
        for (landlord, holder) in self.landlords.iter().enumerate() {
            for (tenancy, row) in holder.tenants.iter().enumerate() {
                if row.group != group {
                    continue;
                }
                for (step, homes) in [
                    (Step::Ordered, row.ordered),
                    (Step::Filed, row.filed),
                    (Step::Late, row.late),
                    (Step::Current, row.current()),
                ] {
                    if homes > 0 {
                        cells.push(Cell {
                            landlord,
                            tenancy,
                            step,
                            homes,
                            short: 0,
                        });
                    }
                }
            }
        }
        cells
    }

    /// Which of a tenant group's homes cannot pay.
    fn mark_short(&self, group: usize, purse: i128, cells: &mut [Cell]) {
        let homes = |current: bool| -> Vec<u64> {
            cells
                .iter()
                .map(|cell| {
                    if (cell.step == Step::Current) == current {
                        cell.homes
                    } else {
                        0
                    }
                })
                .collect()
        };
        let (behind, current) = self.short(group, purse, &homes(false), &homes(true));
        for ((cell, behind), current) in cells.iter_mut().zip(behind).zip(current) {
            cell.short += behind + current;
        }
    }

    /// Of `households` of a group with `purse` between them all, those its people out of work leave without money: its
    /// share out of work, of the part of its money that is wages.
    pub(super) fn without_money(&self, group: usize, purse: i128, households: u128) -> u64 {
        let (idle, workforce) = self.groups[group].out_of_work;
        let money = purse.max(0).unsigned_abs();
        let wages = self.groups[group].wages.max(0).unsigned_abs().min(money);
        if workforce == 0 || money == 0 {
            return 0;
        }
        // Whole dollars keep the product in range.
        let (wages, money) = (wages / MICROS, (money / MICROS).max(1));
        let share =
            households * u128::from(idle.min(workforce)) * wages / (u128::from(workforce) * money);
        u64::try_from(share).unwrap_or(u64::MAX)
    }

    /// Of a group's homes behind and of those square, how many cannot pay: those already behind that have not caught
    /// up, then as many more as the group's share without work asks for.
    fn short(
        &self,
        group: usize,
        purse: i128,
        behind: &[u64],
        current: &[u64],
    ) -> (Vec<u64>, Vec<u64>) {
        let behind_homes: u64 = behind.iter().sum();
        let current_homes: u64 = current.iter().sum();
        let homes = u128::from(behind_homes) + u128::from(current_homes);
        let idle_homes = self.without_money(group, purse, homes);
        let caught =
            u128::from(behind_homes) * u128::from(self.terms.catch_up_bps.min(10_000)) / BPS;
        let still = behind_homes - u64::try_from(caught).unwrap_or(behind_homes);
        (
            apportion(still, behind),
            apportion(idle_homes.saturating_sub(still), current),
        )
    }

    /// What `homes` of a cell must find: this period's rent and what they owe.
    fn cost(&self, cell: &Cell, homes: u64) -> Result<i128> {
        let landlord = &self.landlords[cell.landlord];
        let row = &landlord.tenants[cell.tenancy];
        let owed = match cell.step {
            Step::Ordered => row.owed_ordered,
            Step::Filed => row.owed_filed,
            Step::Late => row.owed_late,
            Step::Current => 0,
        };
        part_of(owed, homes, cell.homes)?
            .checked_add(times(landlord.sitting, homes)?)
            .ok_or(MaterialCircuitError::Arithmetic)
    }

    /// Those of a cell who can pay do, and are square with the landlord; the rest owe one more rent.
    fn pay_cell(&mut self, cell: &Cell, tenant: AccountId, payments: &mut Payments) -> Result<()> {
        let pays = cell.homes - cell.short;
        let cost = self.cost(cell, pays)?;
        let landlord = &mut self.landlords[cell.landlord];
        let rent = times(landlord.sitting, cell.short)?;
        let row = &mut landlord.tenants[cell.tenancy];
        let arrears = |owed: i128| part_of(owed, pays, cell.homes);
        let mut withheld = 0;
        match cell.step {
            Step::Ordered => {
                row.owed_ordered += rent - arrears(row.owed_ordered)?;
                row.ordered = cell.short;
            }
            Step::Filed => {
                row.owed_filed += rent - arrears(row.owed_filed)?;
                row.filed = cell.short;
            }
            Step::Late => {
                row.owed_late += rent - arrears(row.owed_late)?;
                row.late = cell.short;
                if landlord.decided.files {
                    row.demanded = row.late;
                    row.owed_demanded = row.owed_late;
                }
            }
            Step::Current => {
                // A striker who cannot find the rent has none to withhold: it is behind like any other.
                let dropped =
                    u128::from(row.striking) * u128::from(cell.short) / u128::from(cell.homes);
                row.striking -=
                    u64::try_from(dropped).map_err(|_| MaterialCircuitError::Arithmetic)?;
                row.striking = row.striking.min(pays);
                withheld = times(landlord.sitting, row.striking)?;
                row.held += withheld;
                row.late += cell.short;
                row.owed_late += rent;
            }
        }
        payments.add(
            HousingPaymentKind::RentWithheld,
            tenant,
            AccountId::Organization(landlord.strike_account),
            withheld,
        )?;
        payments.add(
            HousingPaymentKind::Rent,
            tenant,
            AccountId::Organization(landlord.account),
            cost - withheld,
        )?;
        landlord.collected += cost - withheld;
        Ok(())
    }

    /// Households without a home that have saved for one take the cheapest empty ones their money covers for two
    /// periods, among landlords who would let to them, and pay the first. A landlord with nothing empty, whose
    /// rent they could have paid, turned them away. Answers how many found one.
    fn house_seekers(
        &mut self,
        group: usize,
        tenant: AccountId,
        ready: u64,
        mut left: i128,
        payments: &mut Payments,
    ) -> Result<u64> {
        let mut seekers = ready;
        let mut order: Vec<(i128, usize, usize)> = self
            .landlords
            .iter()
            .enumerate()
            .filter_map(|(at, landlord)| {
                let tenancy = landlord.tenants.iter().position(|row| row.group == group)?;
                Some((landlord.asking, at, tenancy))
            })
            .collect();
        order.sort_unstable();
        for (asking, at, tenancy) in &order {
            if seekers == 0 || *asking <= 0 {
                break;
            }
            let two = asking
                .checked_mul(2)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            let covers = u64::try_from(left.max(0) / two).unwrap_or(u64::MAX);
            let landlord = &mut self.landlords[*at];
            let taken = seekers.min(covers).min(landlord.open_empty);
            if taken == 0 {
                continue;
            }
            let rent = times(*asking, taken)?;
            let row = &mut landlord.tenants[*tenancy];
            row.homes += taken;
            row.moved_in += taken;
            landlord.open_empty -= taken;
            landlord.collected += rent;
            payments.add(
                HousingPaymentKind::Rent,
                tenant,
                AccountId::Organization(landlord.account),
                rent,
            )?;
            seekers -= taken;
            left -= times(two, taken)?;
        }
        for (asking, at, _) in order {
            let landlord = &mut self.landlords[at];
            if seekers > 0 && asking > 0 && landlord.empty() == 0 && left / 2 >= asking {
                landlord.turned_away += 1;
            }
        }
        Ok(ready - seekers)
    }

    /// The period closes: the court's officers clear homes under an order, as many as they have hands for; cases
    /// filed become orders; and the groups' tenancies follow their households. `households` is each group's
    /// count as the period closed.
    ///
    /// # Errors
    /// `HousingInvariant` for a book whose homes do not add up; `Arithmetic` for a sum past its range.
    pub fn close(
        &mut self,
        households: impl Fn(FinalDemandPrincipalId) -> Option<u64>,
    ) -> Result<()> {
        let ordered: Vec<u64> = self
            .landlords
            .iter()
            .flat_map(|landlord| landlord.tenants.iter().map(|row| row.ordered))
            .chain(self.owners.loans.iter().map(|row| row.ordered))
            .collect();
        let mut cleared = apportion(self.terms.removals, &ordered);
        let owners = cleared.split_off(ordered.len() - self.owners.loans.len());
        self.clear_owners(&owners)?;
        let mut put_out = vec![0_u64; self.groups.len()];
        for row in &self.owners.loans {
            put_out[row.group] += row.put_out;
        }
        let (terms, door) = (self.terms, self.door);
        let mut cleared = cleared.into_iter();
        for (at, landlord) in self.landlords.iter_mut().enumerate() {
            let out: Vec<u64> = cleared.by_ref().take(landlord.tenants.len()).collect();
            let committee = landlord.tenants.iter().map(|row| row.committee).sum();
            let stopped = stopped(terms, door, DoorAt::Landlord(at), committee, &out)?;
            let (let_before, open_let) = (
                landlord.let_homes(),
                landlord.open_homes().saturating_sub(landlord.open_empty),
            );
            for ((row, out), stopped) in landlord.tenants.iter_mut().zip(out).zip(stopped) {
                let out = out - stopped;
                // An order not carried out lapses: the landlord must file again.
                let lapsed = part_of(row.owed_ordered, stopped, row.ordered)?;
                row.owed_ordered -= lapsed;
                row.ordered -= stopped;
                row.late += stopped;
                row.owed_late += lapsed;
                row.stopped = stopped;
                row.owed_ordered -= part_of(row.owed_ordered, out, row.ordered)?;
                row.ordered -= out;
                row.homes -= out;
                row.committee = row.committee.min(row.homes);
                row.evicted = out;
                landlord.evicted += out;
                let group = self
                    .groups
                    .get_mut(row.group)
                    .ok_or(MaterialCircuitError::HousingInvariant)?;
                group.unhoused += out;
                put_out[row.group] += out;
                landlord.new_orders += row.filed;
                row.ordered += row.filed;
                row.owed_ordered += row.owed_filed;
                // Who still owes after the demand has a case, which the court hears in the next period.
                landlord.new_filings += row.demanded;
                row.filed = row.demanded;
                row.owed_filed = row.owed_demanded;
                row.late -= row.demanded;
                row.owed_late -= row.owed_demanded;
            }
            let freed = part_of(i128::from(landlord.evicted), open_let, let_before)?;
            landlord.open_empty +=
                u64::try_from(freed).map_err(|_| MaterialCircuitError::Arithmetic)?;
            landlord.settle_open();
            landlord.stood_empty = landlord
                .stood_empty
                .min(landlord.empty() - landlord.evicted);
        }
        self.wait_a_period(&put_out);
        for group in 0..self.groups.len() {
            let now = households(self.groups[group].principal)
                .ok_or(MaterialCircuitError::HousingInvariant)?;
            self.follow(group, now)?;
        }
        self.check()
    }

    /// The officers clear homes a lender took, less those whose doors people stood at.
    fn clear_owners(&mut self, cleared: &[u64]) -> Result<()> {
        let committee = self.owners.loans.iter().map(|row| row.committee).sum();
        let stopped = stopped(self.terms, self.door, DoorAt::Lender, committee, cleared)?;
        for ((row, out), stopped) in self.owners.loans.iter_mut().zip(cleared).zip(stopped) {
            let out = out - stopped;
            row.clear(out, stopped);
            let group = self
                .groups
                .get_mut(row.group)
                .ok_or(MaterialCircuitError::HousingInvariant)?;
            group.owned = group
                .owned
                .checked_sub(out)
                .ok_or(MaterialCircuitError::HousingInvariant)?;
            group.unhoused += out;
        }
        Ok(())
    }

    /// A group that grew has new households looking for a home; one that shrank leaves its homes, those without
    /// one first, then owners and tenants alike.
    fn follow(&mut self, group: usize, now: u64) -> Result<()> {
        let rented = self.rented(group);
        let row = &mut self.groups[group];
        row.households = now;
        let before = row.owned + rented + row.unhoused;
        if now >= before {
            // New households have no record, and look for a home with money for it.
            row.unhoused += now - before;
            row.waiting.arrive(now - before);
            return Ok(());
        }
        let mut gone = before - now;
        let seeking = gone.min(row.unhoused);
        row.unhoused -= seeking;
        self.waiting_left(group, seeking);
        gone -= seeking;
        let row = &mut self.groups[group];
        let split = apportion(gone, &[row.owned, rented]);
        row.owned -= split[0];
        let owned = row.owned;
        // Owners without a loan go first; past them a home with a loan goes, and its debt with it.
        let mut past = self.borrowing(group).saturating_sub(owned);
        for row in &mut self.owners.loans {
            if row.group == group {
                past -= row.leave(past)?;
            }
        }
        let weights: Vec<u64> = self
            .landlords
            .iter()
            .flat_map(|landlord| &landlord.tenants)
            .map(|row| if row.group == group { row.homes } else { 0 })
            .collect();
        let mut leaves = apportion(split[1], &weights).into_iter();
        for row in self
            .landlords
            .iter_mut()
            .flat_map(|landlord| &mut landlord.tenants)
        {
            row.leave(
                leaves
                    .next()
                    .ok_or(MaterialCircuitError::HousingInvariant)?,
            )?;
        }
        Ok(())
    }
}

/// Of the homes the officers came for, those they left: `door`'s, where it stands `at` this place. The officers
/// leave a home where the people outnumber them, hour against hour; `committee` homes there send theirs.
fn stopped(
    terms: Terms,
    door: Option<Door>,
    at: DoorAt,
    committee: u64,
    out: &[u64],
) -> Result<Vec<u64>> {
    let Some(door) = door.filter(|door| door.at == at) else {
        return Ok(vec![0; out.len()]);
    };
    let hours = committee
        .checked_mul(terms.neighbor_hours)
        .and_then(|hours| hours.checked_add(door.hours))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(apportion(
        hours / terms.officer_hours.saturating_add(1),
        out,
    ))
}

impl Tenancy {
    /// `out` households leave: those square with the landlord first, then those behind, whose debt goes with
    /// them.
    fn leave(&mut self, out: u64) -> Result<()> {
        let mut out = out.min(self.homes);
        self.homes -= out;
        let square = out.min(self.homes + out - self.behind());
        out -= square;
        for (homes, owed) in [
            (&mut self.late, &mut self.owed_late),
            (&mut self.filed, &mut self.owed_filed),
            (&mut self.ordered, &mut self.owed_ordered),
        ] {
            let gone = out.min(*homes);
            *owed -= part_of(*owed, gone, *homes)?;
            *homes -= gone;
            out -= gone;
        }
        self.committee = self.committee.min(self.homes);
        self.striking = self.striking.min(self.current());
        Ok(())
    }
}

impl Landlord {
    /// A strike the landlord cannot outlast is won; one the court has ruled on is lost.
    fn settle(&mut self, terms: Terms) -> Result<()> {
        if self.held() == 0 && self.striking() == 0 {
            self.strike_periods = 0;
            return Ok(());
        }
        if self.decided.gives_way {
            let cut = part_of(self.sitting, terms.strike_cut_bps, 10_000)?;
            self.sitting = (self.sitting - cut).max(self.floor);
            self.asking = self.asking.min(self.sitting);
            // It takes people with a record from now on, like anyone else.
            self.closed_bps = 0;
            self.settle_open();
            self.strike_end = StrikeEnd::Won;
        } else if self.striking() == 0 {
            self.strike_end = StrikeEnd::Ended;
        } else if self.strike_periods >= terms.court_periods {
            self.strike_end = StrikeEnd::Lost;
        } else {
            self.strike_periods += 1;
            return Ok(());
        }
        self.strike_periods = 0;
        Ok(())
    }

    /// What it collected goes to its lender first.
    fn pay_lender(&mut self, terms: Terms, payments: &mut Payments) -> Result<()> {
        let account = AccountId::Organization(self.account);
        self.cash = self
            .cash
            .checked_add(self.collected)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if let Some(lender) = self.lender {
            let paid = if self.receiver {
                self.cash
            } else {
                self.cash.min(self.mortgage)
            };
            if paid < self.mortgage {
                self.missed += 1;
            } else if !self.receiver {
                self.missed = 0;
            }
            self.receiver |= self.missed >= terms.lender_periods;
            payments.add(
                HousingPaymentKind::MortgagePayment,
                account,
                AccountId::Company(lender),
                paid,
            )?;
            self.cash -= paid;
        }
        Ok(())
    }

    /// What is left past what it keeps in hand goes to its owners.
    fn pay_owners(&mut self, payments: &mut Payments) -> Result<()> {
        let account = AccountId::Organization(self.account);
        let shares: u64 = self.owners.iter().map(|(_, share)| share).sum();
        let take = self.cash - self.reserve;
        if self.receiver || take <= 0 || shares == 0 {
            return Ok(());
        }
        for (owner, share) in &self.owners {
            let paid = part_of(take, *share, shares)?;
            payments.add(
                HousingPaymentKind::RentTake,
                account,
                AccountId::Household(*owner),
                paid,
            )?;
            self.taken += paid;
        }
        self.cash -= self.taken;
        Ok(())
    }

    /// The tenants' committee grows by the homes an organizer reached, over the household groups by the homes
    /// each has outside it.
    pub fn organize(&mut self, reached: u64) {
        let open: Vec<u64> = self
            .tenants
            .iter()
            .map(|row| row.homes - row.committee)
            .collect();
        for (row, homes) in self.tenants.iter_mut().zip(apportion(reached, &open)) {
            row.committee += homes;
        }
    }

    /// The committee withholds its rent together, from this period on. A home behind on rent has none to
    /// withhold.
    pub fn call_strike(&mut self) {
        for row in &mut self.tenants {
            row.striking = row.committee.min(row.current());
        }
    }

    /// The tenants end the strike: what they hold is paid over as the next period opens.
    pub fn end_strike(&mut self) {
        for row in &mut self.tenants {
            row.striking = 0;
        }
    }
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
