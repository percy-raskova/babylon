//! The street economy on the game's graph (ADR490).
//!
//! A place's `STREET` node holds the figures of its street economy, which a mod can change, and what the last period
//! moved. Its `STREET_TRADE` hyperedge joins it to the household groups that live there, to the one among them that
//! runs the trade, and to the households outside that supply it.
//!
//! The rules in BSL (`content/scenarios/national/street.bsl`) decide, at the end of a period and from what each
//! household group was paid, paid out and needs, what its people who go short lack and what the group spends on
//! drugs. This step only counts: it reads both off the graph as the next period opens, the close moves the money
//! after rent and before anyone buys, and after the close it writes back what moved and what the rules read next.
//! Nobody is marked: the rules read what a group lacks, never who its people are. A graph with no `STREET_TRADE`
//! hyperedge reads and writes nothing.

use crate::class_reading;
use crate::homes::{self, HomesError};
use crate::material_staffing::{self, StaffingComposition, StaffingEffectContext};
use crate::nation_jail::Jailing;
use crate::street_away::{self, Away, Counted, Doors, GROUP_AWAY, GROUP_RECORD};
use babylon_bsl::causal_contract::AuditReceipt;
use babylon_bsl::structural_verbs::{PendingWrite, WriteTarget};
use babylon_bsl::types::BslType;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId, MaterialCatalog,
    MaterialCircuitState, MaterialCircuitTransition, MoneyLocation, MoneyTransferPurpose, SiteId,
    StreetBook as Book, StreetGroup as Group, StreetTerms as Terms,
};
use babylon_practice_contract::OrganizerStreet;
use std::collections::BTreeMap;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::result::Result as StdResult;

/// The native composition's governed rule identity.
pub const STREET_ID: &str = "street/period";

pub const STREET: &str = "STREET";
pub const TRADE: &str = "STREET_TRADE";

/// A household's part in the trade: it lives where the trade is, lives there and runs it, or supplies it from outside.
pub const PART: &str = "street-trade/part";
pub const LIVES: u64 = 1;
pub const RUNS: u64 = 2;
pub const SUPPLIES: u64 = 3;

/// The hours a group's people put into the street over the period.
pub const GROUP_HOURS: &str = "street-trade/hours";
/// What a group spent on drugs, what its people earned by selling and took, and what was taken from it.
pub const GROUP_MONEY: [&str; 4] = [
    "street-trade/spent",
    "street-trade/earned",
    "street-trade/took",
    "street-trade/robbed",
];

/// The figures of a place's street economy, as its node carries them, in basis points.
pub const FIGURES: [&str; 6] = [
    "street/sellers-bps",
    "street/runners-bps",
    "street/selling-bps",
    "street/taken-bps",
    "street/shops-bps",
    "street/stolen-pay-bps",
];
pub const COUNTY: &str = "street/county-fips";
/// The hours on the street that go with the arrests of the opening (ADR491).
pub const HOURS_KNOWN: &str = "street/hours-known";
/// What an hour on the street brings.
pub const HOUR_PAY: &str = "street/hour-pay";
/// The hours all its people put in over the period.
pub const HOURS: &str = "street/hours";
/// What the period moved: what was sold, the part of whoever runs the trade and of its supplier, what was taken and
/// the part of it from shops; and the pay that employers kept under the legal minimum, by the estimate the place's
/// figure stands for, which nothing takes from anyone's pay again.
pub const MONEY: [&str; 6] = [
    "street/sold",
    "street/to-runners",
    "street/to-supplier",
    "street/taken",
    "street/from-shops",
    "street/stolen-pay",
];

/// What the rules decide for a household group, in dollars.
pub const GOES_SHORT: &str = "household/goes-short";
pub const SPENDING: &str = "household/street-spending";
/// What this step leaves for the rules: the rent a group paid, what it was paid in all after tax, and the part of it
/// that was no wage, in whole dollars, and its people looking for work and its whole workforce. What the street
/// brought is in none of them.
pub const EVIDENCE: [&str; 5] = [
    "household/rent-paid",
    "household/paid",
    "household/unearned",
    "household/looking",
    "household/workforce",
];
/// A group's people whom the labour market shuts out: they neither work nor look for work (ADR372), so they are in
/// none of the five above. The classes count them once the period has closed.
pub const SHUT_OUT: &str = "household/shut-out";

const MICROS_A_DOLLAR: i128 = 1_000_000;

/// Why the street economy of a period was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreetError(pub HomesError);

impl std::fmt::Display for StreetError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "the street economy of the period refused: {:?}", self.0)
    }
}

impl std::error::Error for StreetError {}

impl<E: Into<HomesError>> From<E> for StreetError {
    fn from(error: E) -> Self {
        Self(error.into())
    }
}

type Result<T> = StdResult<T, StreetError>;

/// A place's street economy as the period opened, with where each figure stands on the graph.
pub struct Street {
    pub book: Book,
    node: NodeId,
    trade: HyperedgeId,
    /// The household node of each group of the book.
    groups: Vec<NodeId>,
    /// Each group's people in jail or prison once the period closes (ADR493); empty where no jail stands.
    away: Vec<u64>,
    /// Each group's people with a felony record (ADR495); empty where no jail stands.
    records: Vec<u64>,
    /// Each account's people who come home with their first record as the period closes.
    pub(crate) new_records: BTreeMap<FinalDemandPrincipalId, u64>,
    /// What jail and prison did to each account, for its nations (ADR486).
    pub(crate) doors: Vec<Jailing>,
    hour_pay: i128,
    stolen_pay_bps: u64,
}

fn validate_fields(context: StaffingEffectContext<'_>) -> Result<()> {
    let ints = FIGURES
        .into_iter()
        .chain([COUNTY, HOURS, HOURS_KNOWN, SHUT_OUT])
        .chain(EVIDENCE);
    for field in ints {
        homes::declared(context, field, &BslType::Int, false)?;
    }
    for field in MONEY.into_iter().chain([HOUR_PAY]) {
        homes::declared(context, field, &BslType::Currency, false)?;
    }
    for field in [GOES_SHORT, SPENDING] {
        homes::declared(context, field, &BslType::Real, false)?;
    }
    for field in [PART, GROUP_HOURS] {
        homes::declared(context, field, &BslType::Int, true)?;
    }
    street_away::validate(context)?;
    for field in GROUP_MONEY {
        homes::declared(context, field, &BslType::Currency, true)?;
    }
    Ok(())
}

/// A rule's dollars as micro-units, rounded down to whole dollars.
fn dollars(graph: &impl GraphSubstrate, node: NodeId, field: &str) -> Result<i128> {
    let value = graph
        .node_attribute(node, field)
        .map_err(HomesError::from)?;
    let whole = homes::whole(value.floor(), field)?;
    Ok(i128::from(whole) * MICROS_A_DOLLAR)
}

/// The shops where the place's groups buy the goods they need, each with the weight of its custom.
fn shops(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    groups: &[Group],
) -> Result<Vec<(SiteId, u64)>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(HomesError::Money.into());
    };
    let mut rows: BTreeMap<SiteId, u64> = BTreeMap::new();
    let purchases = economy
        .recurring
        .iter()
        .flat_map(|recurring| &recurring.household_purchases);
    for row in purchases {
        if !groups
            .iter()
            .any(|group| group.principal == row.principal_id)
        {
            continue;
        }
        let weight = catalog
            .market_clearing
            .as_ref()
            .and_then(|market| {
                market
                    .shares_of(row.principal_id, row.good_id, row.unit_id)
                    .iter()
                    .find(|share| share.seller_site_id == row.retailer_site_id)
            })
            .map_or(1, |share| share.weight);
        let held = rows.entry(row.retailer_site_id).or_default();
        *held = held.saturating_add(weight);
    }
    Ok(rows.into_iter().collect())
}

/// Whom jail and prison take from the groups of `trade` this period and whom they send home; nobody where the county has
/// no jail.
fn away(
    (graph, context, composition, state): (
        &impl GraphSubstrate,
        StaffingEffectContext<'_>,
        &StaffingComposition,
        &MaterialCircuitState,
    ),
    (county, trade): (u64, HyperedgeId),
    (groups, nodes): (&[Group], &[NodeId]),
    accounts: &BTreeMap<NodeId, FinalDemandPrincipalId>,
) -> Result<Away> {
    let Some(doors) = Doors::read(graph, context, county)? else {
        return Ok(Away::default());
    };
    let of = groups.iter().map(|row| row.principal);
    let work = homes::out_of_work(graph, context, composition, of)?;
    let homes = street_away::homes(graph, state, trade, groups, nodes, &work)?;
    let mut away = street_away::share(doors, &homes);
    Counted::read(graph, accounts, state, county).leave(doors, &mut away.moved, &mut away.doors);
    Ok(away)
}

impl Street {
    /// The street economy a period opens with; none where the graph holds no `STREET_TRADE`.
    ///
    /// # Errors
    /// Refuses an undeclared field, a hyperedge of another shape, a trade nobody runs or supplies, or a stored figure
    /// out of range.
    pub(crate) fn open(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Option<Self>> {
        let trades = graph.hyperedges(TRADE);
        let [trade] = trades[..] else {
            return if trades.is_empty() {
                Ok(None)
            } else {
                Err(HomesError::Missing("one street trade").into())
            };
        };
        validate_fields(context)?;
        let (node, members) = homes::anchored(graph, trade, STREET, "HOUSEHOLD")?;
        let mut principals = BTreeMap::new();
        for row in composition.households() {
            let node = material_staffing::resolve_node(graph, context, row.subject(), "HOUSEHOLD")
                .map_err(HomesError::from)?;
            principals.insert(node, row.principal());
        }
        let (mut book_groups, mut groups) = (Vec::new(), Vec::new());
        let (mut runners, mut supplier) = (None, None);
        for member in members {
            let principal = *principals
                .get(&member)
                .ok_or(HomesError::Missing("a household's account"))?;
            let part = graph
                .membership_attribute(trade, member, PART)
                .map_err(HomesError::from)?;
            match homes::whole(part, PART)? {
                SUPPLIES => {
                    supplier = Some(principal);
                    continue;
                }
                RUNS => runners = Some(principal),
                LIVES => {}
                _ => return Err(HomesError::Stored(PART.to_owned()).into()),
            }
            book_groups.push(Group {
                principal,
                homes: homes::node_count(graph, member, "household/households")?,
                short: dollars(graph, member, GOES_SHORT)?,
                spends: dollars(graph, member, SPENDING)?,
                jailed: 0,
                spent: 0,
                earned: 0,
                took: 0,
                robbed: 0,
            });
            groups.push(member);
        }
        let figure = |field| homes::node_count(graph, node, field);
        let [sellers_bps, runners_bps, selling_bps, taken_bps, shops_bps, stolen_pay_bps] =
            FIGURES.map(figure);
        let shops = shops(catalog, state, &book_groups)?;
        let hour_pay = homes::node_money(graph, node, HOUR_PAY)?;
        let county = homes::node_count(graph, node, COUNTY)?;
        let away = away(
            (graph, context, composition, state),
            (county, trade),
            (&book_groups, &groups),
            &principals,
        )?;
        let new_records = book_groups
            .iter()
            .zip(&away.new_records)
            .filter(|(_, new)| **new > 0)
            .map(|(row, new)| (row.principal, *new))
            .collect();
        for (row, hours) in book_groups.iter_mut().zip(&away.hours) {
            row.jailed = i128::from(*hours) * hour_pay;
        }
        Ok(Some(Self {
            book: Book {
                terms: Terms {
                    sellers_bps: sellers_bps?,
                    runners_bps: runners_bps?,
                    selling_bps: selling_bps?,
                    taken_bps: taken_bps?,
                    shops_bps: shops_bps?,
                },
                groups: book_groups,
                runners: runners.ok_or(HomesError::Missing("who runs the street trade"))?,
                supplier: supplier.ok_or(HomesError::Missing("the street trade's supplier"))?,
                shops,
                jailed: away.moved,
                to_runners: 0,
                to_supplier: 0,
                from_shops: 0,
            },
            node,
            trade,
            groups,
            away: away.counts,
            records: away.records,
            new_records,
            doors: away.doors,
            hour_pay,
            stolen_pay_bps: stolen_pay_bps?,
        }))
    }

    /// The period's end: what moved, and what the rules read next, written through the observed write log.
    ///
    /// # Errors
    /// A figure past its range or a refused write.
    pub(crate) fn close(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        transition: &MaterialCircuitTransition,
    ) -> Result<(Vec<AuditReceipt>, OrganizerStreet)> {
        let principals = self.book.groups.iter().map(|row| row.principal);
        let work = homes::out_of_work(graph, context, composition, principals)?;
        let paid = Paid::read(&self.book.groups, transition);
        let seen = self.seen(paid.wages.iter().sum())?;
        let mut writes = self.moved(&seen)?;
        for (at, node) in self.groups.iter().enumerate() {
            let (looking, workforce) = work[at];
            let counts = [
                whole_dollars(paid.rent[at])?,
                whole_dollars((paid.wages[at] + paid.unearned[at] - paid.tax[at]).max(0))?,
                whole_dollars(paid.unearned[at])?,
                looking,
                workforce,
            ];
            for (field, value) in EVIDENCE.into_iter().zip(counts) {
                writes.push(homes::count(WriteTarget::Node(*node), field, value)?);
            }
        }
        let audit = homes::write_all(graph, context, STREET_ID, &writes)?;
        Ok((audit, seen))
    }

    /// Whom the labour market shuts out of each group, for the rules of the next period. Call it once the closed
    /// period's classes stand on the graph.
    ///
    /// # Errors
    /// A class that cannot be read or a refused write.
    pub(crate) fn count_shut_out(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
    ) -> Result<Vec<AuditReceipt>> {
        let mut writes = Vec::new();
        for node in &self.groups {
            let persons = class_reading::lumpen_of(graph, context, *node)
                .map_err(|error| HomesError::Effect(error.to_string()))?;
            writes.push(homes::count(WriteTarget::Node(*node), SHUT_OUT, persons)?);
        }
        Ok(homes::write_all(graph, context, STREET_ID, &writes)?)
    }

    /// The period's sums, as the organization's record holds them.
    fn seen(&self, wages: i128) -> Result<OrganizerStreet> {
        let book = &self.book;
        let sum = |field: fn(&Group) -> i128| -> i128 { book.groups.iter().map(field).sum() };
        let mut hours = 0;
        for row in &book.groups {
            hours += self.hours(row.earned + row.took)?;
        }
        Ok(OrganizerStreet {
            short_micros: sum(|row| row.short),
            earned_micros: sum(|row| row.earned),
            taken_micros: sum(|row| row.took),
            from_shops_micros: book.from_shops,
            runners_micros: book.to_runners,
            supplier_micros: book.to_supplier,
            hours,
            stolen_pay_micros: wages / 10_000 * i128::from(self.stolen_pay_bps),
            records: self.records.iter().sum(),
        })
    }

    /// What the period moved, on the place's node and on each group's membership.
    fn moved(&self, seen: &OrganizerStreet) -> Result<Vec<PendingWrite>> {
        let book = &self.book;
        let mut writes = Vec::new();
        for (at, (row, node)) in book.groups.iter().zip(&self.groups).enumerate() {
            let away = self.away.get(at).copied().unwrap_or(0);
            let record = self.records.get(at).copied().unwrap_or(0);
            let at = WriteTarget::Membership {
                hyperedge: self.trade,
                member: *node,
            };
            let worked = self.hours(row.earned + row.took)?;
            writes.push(homes::count(at.clone(), GROUP_HOURS, worked)?);
            writes.push(homes::count(at.clone(), GROUP_AWAY, away)?);
            writes.push(homes::count(at.clone(), GROUP_RECORD, record)?);
            let sums = [row.spent, row.earned, row.took, row.robbed];
            for (field, value) in GROUP_MONEY.into_iter().zip(sums) {
                writes.push(homes::money(at.clone(), field, value));
            }
        }
        let at = WriteTarget::Node(self.node);
        writes.push(homes::count(at.clone(), HOURS, seen.hours)?);
        let sums = [
            seen.earned_micros + seen.runners_micros + seen.supplier_micros,
            seen.runners_micros,
            seen.supplier_micros,
            seen.taken_micros,
            seen.from_shops_micros,
            seen.stolen_pay_micros,
        ];
        for (field, value) in MONEY.into_iter().zip(sums) {
            writes.push(homes::money(at.clone(), field, value));
        }
        Ok(writes)
    }

    /// The hours it takes to bring in an amount.
    fn hours(&self, amount: i128) -> Result<u64> {
        amount
            .checked_div(self.hour_pay)
            .and_then(|hours| u64::try_from(hours).ok())
            .ok_or_else(|| HomesError::Stored(HOUR_PAY.to_owned()).into())
    }
}

fn whole_dollars(micros: i128) -> Result<u64> {
    u64::try_from(micros / MICROS_A_DOLLAR)
        .map_err(|_| HomesError::Stored("a sum of money".to_owned()).into())
}

/// What each group was paid, and what it paid its landlords and in tax. A tenant strike's rent counts as paid.
struct Paid {
    wages: Vec<i128>,
    unearned: Vec<i128>,
    rent: Vec<i128>,
    tax: Vec<i128>,
}

impl Paid {
    fn read(groups: &[Group], transition: &MaterialCircuitTransition) -> Self {
        let at: BTreeMap<FinalDemandPrincipalId, usize> = groups
            .iter()
            .enumerate()
            .map(|(at, row)| (row.principal, at))
            .collect();
        let group = |location| match location {
            MoneyLocation::Cash(AccountId::Household(principal)) => at.get(&principal).copied(),
            _ => None,
        };
        let none = || vec![0; groups.len()];
        let mut paid = Self {
            wages: none(),
            unearned: none(),
            rent: none(),
            tax: none(),
        };
        for row in &transition.money_transfers {
            let (sums, location) = match row.purpose {
                MoneyTransferPurpose::WagePayment(_) => (&mut paid.wages, row.credit.location),
                MoneyTransferPurpose::Cash(
                    CashTransferPurpose::PublicTransfer
                    | CashTransferPurpose::OwnershipDistribution
                    | CashTransferPurpose::PublicDebtInterest
                    | CashTransferPurpose::RentTake
                    | CashTransferPurpose::MutualAid,
                ) => (&mut paid.unearned, row.credit.location),
                MoneyTransferPurpose::Cash(
                    CashTransferPurpose::Rent | CashTransferPurpose::RentWithheld,
                ) => (&mut paid.rent, row.debit.location),
                MoneyTransferPurpose::Cash(CashTransferPurpose::Tax) => {
                    (&mut paid.tax, row.debit.location)
                }
                _ => continue,
            };
            if let Some(at) = group(location) {
                sums[at] += row.credit.delta.micro_units();
            }
        }
        paid
    }
}
