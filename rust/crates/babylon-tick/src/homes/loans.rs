//! The homes people own, on the graph (ADR431): a place's `HOME_MARKET` node holds the price of a home and the
//! figures of its loans, and a `HOME_LOAN` hyperedge joins a lender's company to the household groups that owe it.

use super::step::{self, Homes, HomesError, Result};
use crate::material_staffing::StaffingEffectContext;
use babylon_bsl::structural_verbs::{PendingWrite, WriteTarget};
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::{
    CompanyId, HomeLoanTerms, HomeLoans, HomeOwners, HomesBook, HomesLandlord,
    MaterialCircuitError, LATE_STEPS, REDEEM_STEPS,
};
use babylon_practice_contract::OrganizerLender;
use std::array;

pub const HOME_MARKET: &str = "HOME_MARKET";
pub const HOME_LOAN: &str = "HOME_LOAN";

/// Whole-number fields of a place's market, in declaration order.
pub const MARKET_COUNTS: [&str; 9] = [
    "home-market/county-fips",
    "home-market/rate-billionths",
    "home-market/late-periods",
    "home-market/redeem-periods",
    "home-market/long-redeem-periods",
    "home-market/mostly-owed-bps",
    "home-market/rent-periods-bps",
    "home-market/unsold",
    "home-market/stood-unsold",
];
pub const PRICE: &str = "home-market/price";
/// What a home to let asks past the least a landlord must get for one, on average.
pub const EARNS: &str = "home-market/earns";
/// What that has made a home worth since the opening.
pub const WORTH: &str = "home-market/worth";

/// What a household group has in the homes it owns: how many are paid off, paying, behind and under water.
pub const STAKE_COUNTS: [&str; 4] = [
    "household/homes-paid-off",
    "household/homes-paying",
    "household/homes-behind",
    "household/homes-under-water",
];
/// The price of its homes less what is owed on each, and the same a period before.
pub const EQUITY: &str = "household/home-equity";
pub const EQUITY_BEFORE: &str = "household/home-equity-before";

pub const LATE: [&str; LATE_STEPS] = [
    "home-loan/late-1",
    "home-loan/late-2",
    "home-loan/late-3",
    "home-loan/late-4",
    "home-loan/late-5",
    "home-loan/late-6",
];
pub const REDEEMING: [&str; REDEEM_STEPS] = [
    "home-loan/redeeming-1",
    "home-loan/redeeming-2",
    "home-loan/redeeming-3",
    "home-loan/redeeming-4",
    "home-loan/redeeming-5",
    "home-loan/redeeming-6",
    "home-loan/redeeming-7",
    "home-loan/redeeming-8",
    "home-loan/redeeming-9",
    "home-loan/redeeming-10",
    "home-loan/redeeming-11",
    "home-loan/redeeming-12",
    "home-loan/redeeming-13",
];
pub const LOAN_COUNTS: [&str; 11] = [
    "home-loan/square",
    "home-loan/noticed",
    "home-loan/ordered",
    "home-loan/unsold",
    "home-loan/soonest",
    "home-loan/latest",
    "home-loan/paid-off",
    "home-loan/foreclosed",
    "home-loan/put-out",
    "home-loan/stopped",
    "home-loan/committee",
];
pub const LOAN_MONEY: [&str; 6] = [
    "home-loan/owed",
    "home-loan/borrowed",
    "home-loan/called",
    "home-loan/payment",
    "home-loan/interest",
    "home-loan/principal",
];

/// Where a place's market and its loans stand on the graph.
pub(super) struct Market {
    node: NodeId,
    /// The lenders of the place, as one actor.
    pub(super) actor: u64,
    county: u64,
    rent_periods_bps: u64,
    loan: HyperedgeId,
    /// What each group of the book had in its homes as the period opened.
    equity: Vec<i128>,
}

/// The place's owned homes; none where the graph holds no `HOME_LOAN`. `lender` names the company of a node, and
/// `groups` are the household nodes in the book's order.
///
/// # Errors
/// Refuses more than one market or loan hyperedge, one of another shape, or a stored figure that is not whole.
pub(super) fn read(
    graph: &impl GraphSubstrate,
    lender: impl Fn(NodeId) -> Result<CompanyId>,
    groups: &[NodeId],
    context: StaffingEffectContext<'_>,
) -> Result<Option<(HomeOwners, Market)>> {
    let loans = graph.hyperedges(HOME_LOAN);
    let loan = match loans[..] {
        [] => return Ok(None),
        [loan] => loan,
        [_, second, ..] => return Err(HomesError::Shape(second)),
    };
    let [node] = graph.nodes(HOME_MARKET)[..] else {
        return Err(HomesError::Missing("one market of homes"));
    };
    let [county, rate, late_periods, redeem_periods, long_redeem_periods, mostly_owed_bps, rent_periods_bps, ..] =
        MARKET_COUNTS.map(|field| step::node_count(graph, node, field));
    let (company, households) = step::anchored(graph, loan, "ORGANIZATION", "HOUSEHOLD")?;
    let mut rows = Vec::with_capacity(households.len());
    for household in households {
        let at = groups
            .iter()
            .position(|known| *known == household)
            .ok_or(HomesError::Missing("a borrower's group"))?;
        rows.push(read_loans(graph, loan, household, at)?);
    }
    let owners = HomeOwners {
        terms: HomeLoanTerms {
            rate: rate?,
            late_periods: late_periods?,
            redeem_periods: redeem_periods?,
            long_redeem_periods: long_redeem_periods?,
            mostly_owed_bps: mostly_owed_bps?,
        },
        price: step::node_money(graph, node, PRICE)?,
        lender: Some(lender(company)?),
        loans: rows,
    };
    let market = Market {
        node,
        actor: step::landlord_actor(
            context
                .resolver
                .node_key(node)
                .map_err(|error| HomesError::Node(error.into()))?,
        )
        .ok_or(HomesError::Missing("the lenders' identity"))?,
        county: county?,
        rent_periods_bps: rent_periods_bps?,
        loan,
        equity: groups
            .iter()
            .map(|node| step::node_money(graph, *node, EQUITY))
            .collect::<Result<_>>()?,
    };
    Ok(Some((owners, market)))
}

fn read_loans(
    graph: &impl GraphSubstrate,
    loan: HyperedgeId,
    household: NodeId,
    group: usize,
) -> Result<HomeLoans> {
    let count = |field: &str| -> Result<u64> {
        step::whole(graph.membership_attribute(loan, household, field)?, field)
    };
    let money = |field: &str| -> Result<i128> {
        Ok(graph
            .membership_attribute_currency(loan, household, field)?
            .micro_units())
    };
    let mut row = HomeLoans {
        group,
        square: count("home-loan/square")?,
        noticed: count("home-loan/noticed")?,
        ordered: count("home-loan/ordered")?,
        unsold: count("home-loan/unsold")?,
        committee: count("home-loan/committee")?,
        soonest: count("home-loan/soonest")?,
        latest: count("home-loan/latest")?,
        owed: money("home-loan/owed")?,
        borrowed: money("home-loan/borrowed")?,
        called: money("home-loan/called")?,
        payment: money("home-loan/payment")?,
        ..HomeLoans::default()
    };
    for (homes, field) in row
        .late
        .iter_mut()
        .chain(&mut row.redeeming)
        .zip(LATE.into_iter().chain(REDEEMING))
    {
        *homes = count(field)?;
    }
    Ok(row)
}

/// What a home to let asks past its landlord's floor, the mean over the landlords by their homes.
fn earns(landlords: &[HomesLandlord]) -> i128 {
    let homes: i128 = landlords.iter().map(|row| i128::from(row.homes)).sum();
    let rents: i128 = landlords
        .iter()
        .map(|row| (row.asking - row.floor).max(0) * i128::from(row.homes))
        .sum();
    rents / homes.max(1)
}

/// The counts of one group's loans, each with its field.
fn counts(row: &HomeLoans) -> impl Iterator<Item = (&'static str, u64)> {
    let plain = [
        row.square,
        row.noticed,
        row.ordered,
        row.unsold,
        row.soonest,
        row.latest,
        row.paid_off,
        row.foreclosed,
        row.put_out,
        row.stopped,
        row.committee,
    ];
    let late: [_; LATE_STEPS] = array::from_fn(|at| (LATE[at], row.late[at]));
    let redeeming: [_; REDEEM_STEPS] = array::from_fn(|at| (REDEEMING[at], row.redeeming[at]));
    LOAN_COUNTS
        .into_iter()
        .zip(plain)
        .chain(late)
        .chain(redeeming)
}

impl Homes {
    /// What the public sees of the place's home loans as the period closed; none where nobody owes one.
    ///
    /// # Errors
    /// `Arithmetic` for a sum past its range.
    pub(super) fn lender(&self) -> Result<Option<OrganizerLender>> {
        let Some(market) = &self.market else {
            return Ok(None);
        };
        let owners = &self.book.owners;
        let sum = |homes: fn(&HomeLoans) -> u64| owners.loans.iter().map(homes).sum::<u64>();
        let mut under_water = 0;
        for (at, group) in self.book.groups.iter().enumerate() {
            under_water += owners.stake(at, group.owned)?.under_water;
        }
        Ok(Some(OrganizerLender {
            lender: market.actor,
            loans: sum(HomeLoans::paying),
            behind: sum(HomeLoans::behind),
            noticed: sum(|row| row.noticed),
            foreclosed: sum(|row| row.foreclosed),
            leaving: sum(HomeLoans::leaving),
            put_out: sum(|row| row.put_out),
            stopped: sum(|row| row.stopped),
            organized: sum(|row| row.committee),
            under_water,
            unsold: sum(|row| row.unsold),
            price_micros: owners.price,
            owed_micros: owners.loans.iter().map(|row| row.owed).sum(),
        }))
    }

    /// What a landlord's rules read of the market: the homes for sale, and the price of one.
    pub(super) fn for_sale(&self) -> (u64, i128) {
        self.market.as_ref().map_or((0, 0), |_| {
            (self.book.owners.unsold(), self.book.owners.price)
        })
    }

    /// What a home that earns `rent` past the floor is worth: as many periods of it as the price was at the opening.
    ///
    /// # Errors
    /// `Arithmetic` for a sum past its range.
    pub(super) fn worth(&self, rent: i128) -> Result<i128> {
        let periods = self
            .market
            .as_ref()
            .map_or(0, |market| market.rent_periods_bps);
        rent.max(0)
            .checked_mul(i128::from(periods))
            .map(|worth| worth / 10_000)
            .ok_or(HomesError::Book(MaterialCircuitError::Arithmetic))
    }

    /// The market's and the loans' figures as the period closed.
    ///
    /// # Errors
    /// A count past the graph's range.
    pub(super) fn loan_writes(&self, writes: &mut Vec<PendingWrite>) -> Result<()> {
        let Some(market) = &self.market else {
            return Ok(());
        };
        let HomesBook {
            owners, landlords, ..
        } = &self.book;
        let terms = owners.terms;
        let at = WriteTarget::Node(market.node);
        let figures = [
            market.county,
            terms.rate,
            terms.late_periods,
            terms.redeem_periods,
            terms.long_redeem_periods,
            terms.mostly_owed_bps,
            market.rent_periods_bps,
            owners.unsold(),
            owners.stood_unsold(),
        ];
        for (field, value) in MARKET_COUNTS.into_iter().zip(figures) {
            writes.push(step::count(at.clone(), field, value)?);
        }
        writes.push(step::money(at.clone(), PRICE, owners.price));
        let earns = earns(landlords);
        writes.push(step::money(at.clone(), EARNS, earns));
        writes.push(step::money(at, WORTH, self.worth(earns)?));
        for ((at, group), before) in self.book.groups.iter().enumerate().zip(&market.equity) {
            let stake = owners.stake(at, group.owned)?;
            let at = WriteTarget::Node(self.groups[at]);
            let homes = [
                stake.paid_off,
                stake.square,
                stake.behind,
                stake.under_water,
            ];
            for (field, value) in STAKE_COUNTS.into_iter().zip(homes) {
                writes.push(step::count(at.clone(), field, value)?);
            }
            writes.push(step::money(at.clone(), EQUITY, stake.equity));
            writes.push(step::money(at, EQUITY_BEFORE, *before));
        }
        for row in &owners.loans {
            let at = WriteTarget::Membership {
                hyperedge: market.loan,
                member: self.groups[row.group],
            };
            for (field, value) in counts(row) {
                writes.push(step::count(at.clone(), field, value)?);
            }
            let sums = [
                row.owed,
                row.borrowed,
                row.called,
                row.payment,
                row.interest,
                row.principal,
            ];
            for (field, value) in LOAN_MONEY.into_iter().zip(sums) {
                writes.push(step::money(at.clone(), field, value));
            }
        }
        Ok(())
    }
}
