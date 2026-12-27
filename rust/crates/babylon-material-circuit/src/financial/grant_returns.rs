//! Reserve the unused portion of place-financed grants before support is sized.
//! The fund pays no second grant from these receipts in the same period.
//! Each state distributes its pool by resident counts, without creating a new account.
use super::debt;
use super::follow;
use super::grant_opening::{GrantOpening, GrantPopulation as Population};
use super::{PublicAllocation, PublicBudgetReceipt, PublicTransferTreatment, Result};
use crate::MaterialCircuitError::{Arithmetic, FinancialInvariant as Invalid};
use crate::{AccountId, HouseholdCohort, PublicAccountId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::QcewOwnership as Owner;
use babylon_kernel::geography::CountyGeoid;
use std::collections::BTreeMap;

type State = [u8; 2];
pub(super) type Totals<K> = BTreeMap<K, i128>;

fn add<K: Ord>(to: &mut Totals<K>, key: K, amount: i128) -> Result<()> {
    let slot = to.entry(key).or_default();
    *slot = slot.checked_add(amount).ok_or(Arithmetic)?;
    Ok(())
}

/// A nominal reduction of the offer and the portion backed by real cash.
/// Without a debt book the support formula starts with the offer. With
/// a debt book it starts with the cash actually left after obligations.
pub(super) struct Reservation {
    pub(super) nominal: Currency,
    pub(super) funded: Currency,
}

pub(super) fn none() -> Reservation {
    Reservation {
        nominal: Currency::from_micro_units(0),
        funded: Currency::from_micro_units(0),
    }
}

pub(super) struct Returns<'a> {
    opening: &'a GrantOpening,
    residents: Vec<Population>,
    federal: Totals<PublicAccountId>,
    states: BTreeMap<State, Totals<PublicAccountId>>,
}

impl<'a> Returns<'a> {
    pub(super) fn new(opening: &'a GrantOpening, cohorts: &[HouseholdCohort]) -> Result<Self> {
        Ok(Self {
            opening,
            residents: opening.populations(cohorts)?,
            federal: BTreeMap::new(),
            states: BTreeMap::new(),
        })
    }

    /// Reserve no more than the cash left after the ordinary capped offers,
    /// existing debt and any protected reserve. No loan or incoming grant
    /// increases this amount. Split shortages by the cap gaps in site order.
    pub(super) fn reserve(
        &mut self,
        rows: &[PublicAllocation],
        caps: &[Option<Currency>],
        budget: Currency,
        free: Currency,
        protected: Currency,
    ) -> Result<Reservation> {
        if rows.len() != caps.len() || protected < super::zero() || free < super::zero() {
            return Err(Invalid);
        }
        if !rows.iter().zip(caps).any(|(row, cap)| {
            cap.is_some()
                && self
                    .opening
                    .origin(row.public_account, row.recipient, row.treatment)
                    .is_some()
        }) {
            return Ok(none());
        }
        let mut claims = BTreeMap::new();
        let mut available = super::available(free, protected)?;
        for ((row, cap), offered) in rows.iter().zip(caps).zip(follow::offers(budget, rows)?) {
            let capped = offered.min(cap.unwrap_or(offered));
            if capped < super::zero() {
                return Err(Invalid);
            }
            available = super::available(available, capped)?;
            let Some(source) =
                self.opening
                    .origin(row.public_account, row.recipient, row.treatment)
            else {
                continue;
            };
            let gap = super::sub(offered, capped)?.micro_units();
            if gap > 0 && claims.insert(source.site, (source, gap)).is_some() {
                return Err(Invalid);
            }
        }
        let weights: Vec<_> = claims.values().map(|(_, gap)| *gap).collect();
        let total = weights
            .iter()
            .try_fold(0_i128, |sum, x| sum.checked_add(*x).ok_or(Arithmetic))?;
        let reserved = total.min(available.micro_units());
        for ((origin, _), share) in claims.into_values().zip(debt::split(reserved, &weights)?) {
            if share == 0 {
                continue;
            }
            match origin.owner {
                Owner::FederalGovernment => add(&mut self.federal, origin.payer, share)?,
                Owner::StateGovernment => {
                    let sources = self.states.entry(origin.place.state_fips()).or_default();
                    add(sources, origin.payer, share)?;
                }
                _ => return Err(Invalid),
            }
        }
        Ok(Reservation {
            nominal: Currency::from_micro_units(total),
            funded: Currency::from_micro_units(reserved),
        })
    }

    /// Pay only after all accounts have sized and funded their ordinary rows.
    pub(super) fn receipts(self, period: u64) -> Result<Vec<PublicBudgetReceipt>> {
        let mut result = Vec::new();
        for (account, amount) in self.federal {
            result.push(transfer(
                period,
                account,
                self.opening.fund,
                amount,
                PublicTransferTreatment::FederalGrantReturn,
            )?);
        }
        let mut places = BTreeMap::<State, BTreeMap<CountyGeoid, Totals<PublicAccountId>>>::new();
        for p in self.residents {
            if p.persons > 0 && self.states.contains_key(&p.place.state_fips()) {
                places
                    .entry(p.place.state_fips())
                    .or_default()
                    .entry(p.place)
                    .or_default()
                    .insert(p.account, i128::from(p.persons));
            }
        }
        for (state, sources) in self.states {
            let recipients = places.get(&state).ok_or(Invalid)?;
            distribute(period, sources, recipients, &mut result)?;
        }
        Ok(result)
    }
}

fn transfer(
    period: u64,
    public_account: PublicAccountId,
    target: PublicAccountId,
    amount: i128,
    treatment: PublicTransferTreatment,
) -> Result<PublicBudgetReceipt> {
    let paid = Currency::from_micro_units(amount);
    let receipt = PublicBudgetReceipt {
        period,
        public_account,
        recipient: AccountId::Public(target),
        treatment,
        priority: u32::MAX,
        requested: paid,
        paid,
        unfunded: super::zero(),
    };
    receipt.validate()?;
    Ok(receipt)
}

fn total(values: &Totals<PublicAccountId>) -> Result<i128> {
    values
        .values()
        .try_fold(0_i128, |a, b| a.checked_add(*b).ok_or(Arithmetic))
}

/// Split once by county and then by disjoint budget parts within the county.
/// Keep any share the account owes to itself in place. Pair remaining payers
/// and destinations in identity order, with at most one posting per pair.
pub(super) fn distribute(
    period: u64,
    sources: Totals<PublicAccountId>,
    places: &BTreeMap<CountyGeoid, Totals<PublicAccountId>>,
    result: &mut Vec<PublicBudgetReceipt>,
) -> Result<()> {
    let weights = places.values().map(total).collect::<Result<Vec<_>>>()?;
    let shares = debt::proportional(total(&sources)?, &weights)?;
    let mut net = Totals::new();
    for (payer, debit) in sources {
        add(&mut net, payer, -debit)?;
    }
    for (accounts, share) in places.values().zip(shares) {
        let populations = accounts.values().copied().collect::<Vec<_>>();
        for (account, credit) in accounts
            .keys()
            .zip(debt::proportional(share, &populations)?)
        {
            add(&mut net, *account, credit)?;
        }
    }
    let mut creditors = net
        .iter()
        .filter(|(_, credit)| **credit > 0)
        .map(|(id, value)| (*id, *value))
        .peekable();
    for (&payer, &delta) in &net {
        let mut owed = delta.checked_neg().ok_or(Arithmetic)?;
        while owed > 0 {
            let (recipient, left) = creditors.peek_mut().ok_or(Invalid)?;
            let amount = owed.min(*left);
            result.push(transfer(
                period,
                payer,
                *recipient,
                amount,
                PublicTransferTreatment::StateGrantReturn,
            )?);
            owed -= amount;
            *left -= amount;
            if *left == 0 {
                creditors.next();
            }
        }
    }
    if creditors.next().is_some() {
        return Err(Invalid);
    }
    Ok(())
}
