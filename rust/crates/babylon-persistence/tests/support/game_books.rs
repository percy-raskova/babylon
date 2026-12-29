//! The books of a played period, added up a second time.
//!
//! Each check reads the receipts of a period and what stood before and after it, and works the answer out again with
//! its own arithmetic. None of them calls the rule it checks. A check that fails is written down and the play goes
//! on, so one run names everything that is wrong.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, DebtClaim, MonetaryCircuit, MoneyLocation,
    MoneyTransferPurpose, OrganizationAccountId, OutboundOrderId, PublicAccountId, ShiftId,
};
use babylon_persistence::economic_catalog::CapturedEconomicCatalog;
use babylon_persistence::production_observation::ProductionSite;
use babylon_persistence::qualification_audit::{economic, production_renewal, trade};
use babylon_tick::homes;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::{BTreeMap, BTreeSet};

type Session = MaterialReplaySession<HypergraphStore>;

/// What went wrong, in the order it was found.
#[derive(Default)]
struct Faults(Vec<String>);

impl Faults {
    fn same(&mut self, what: &str, found: i128, expected: i128) {
        if found != expected {
            self.0
                .push(format!("{what}: found {found}, worked out {expected}"));
        }
    }
    fn holds(&mut self, what: impl FnOnce() -> String, holds: bool) {
        if !holds {
            self.0.push(what());
        }
    }
}

fn economy(live: &Session) -> &MonetaryCircuit {
    match &live.material().state().accounting {
        CircuitAccounting::Monetary(economy) => economy,
        CircuitAccounting::PhysicalControl => panic!("the country is monetary"),
    }
}

/// Every place money stands in the book, with what stands there.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
struct Money {
    cash: BTreeMap<AccountId, i128>,
    purchases: BTreeMap<OutboundOrderId, i128>,
    payrolls: BTreeMap<ShiftId, i128>,
}

impl Money {
    fn read(live: &Session) -> Self {
        let book = economy(live).book.snapshot();
        let micros = |amount: Currency| amount.micro_units();
        Self {
            cash: book
                .accounts
                .iter()
                .map(|row| (row.id, micros(row.cash)))
                .collect(),
            purchases: book
                .purchases
                .iter()
                .map(|row| (row.order, micros(row.reserved_amount().expect("in range"))))
                .filter(|(_, held)| *held != 0)
                .collect(),
            payrolls: book
                .shifts
                .iter()
                .map(|row| (row.id, micros(row.reserved_amount().expect("in range"))))
                .filter(|(_, held)| *held != 0)
                .collect(),
        }
    }
    fn total(&self) -> i128 {
        self.cash.values().sum::<i128>()
            + self.purchases.values().sum::<i128>()
            + self.payrolls.values().sum::<i128>()
    }
    fn post(&mut self, location: MoneyLocation, amount: i128) {
        match location {
            MoneyLocation::Cash(id) => *self.cash.entry(id).or_default() += amount,
            MoneyLocation::PurchaseReserve(id) => {
                *self.purchases.entry(id).or_default() += amount;
            }
            MoneyLocation::PayrollReserve(id) => *self.payrolls.entry(id).or_default() += amount,
        }
    }
    /// The accounts whose money is not what the period's receipts leave there.
    fn differences<K: Ord + Copy + std::fmt::Debug>(
        found: &BTreeMap<K, i128>,
        expected: &BTreeMap<K, i128>,
    ) -> Vec<String> {
        found
            .keys()
            .chain(expected.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|key| {
                let at = |map: &BTreeMap<K, i128>| map.get(key).copied().unwrap_or(0);
                (at(found) != at(expected))
                    .then(|| format!("{key:?} holds {}, not {}", at(found), at(expected)))
            })
            .collect()
    }
}

/// Every amount of money that moved has a receipt, and every receipt moved money: the book of the close is the book
/// of the opening with the receipts posted.
fn money_moves_only_by_receipt(
    before: &Money,
    after: &Money,
    receipts: &MaterialTickReceipts,
    faults: &mut Faults,
) {
    let mut worked = before.clone();
    for row in &receipts.money_transfers {
        for posting in [&row.debit, &row.credit] {
            worked.post(posting.location, posting.delta.micro_units());
        }
    }
    let mut wrong = Money::differences(&after.cash, &worked.cash);
    wrong.extend(Money::differences(&after.purchases, &worked.purchases));
    wrong.extend(Money::differences(&after.payrolls, &worked.payrolls));
    faults.holds(
        || {
            format!(
                "{} places hold money without a receipt, as {:?}",
                wrong.len(),
                &wrong[..wrong.len().min(3)]
            )
        },
        wrong.is_empty(),
    );
    faults.same("all the money there is", after.total(), before.total());
    let below: Vec<_> = after
        .cash
        .iter()
        .filter(|(_, cash)| **cash < 0)
        .take(3)
        .collect();
    faults.holds(
        || format!("money below nothing: {below:?}"),
        below.is_empty(),
    );
}

/// One landlord's homes and debts as the graph holds them.
#[derive(Clone, Copy, Default, Debug)]
struct Landlord {
    homes: i128,
    vacant: i128,
    rented: i128,
    asking: i128,
    sitting: i128,
    mortgage: i128,
    owed: i128,
    evicted: i128,
    moved_in: i128,
    cash: i128,
}

/// The county's homes as a period closed.
struct Homes {
    landlords: BTreeMap<OrganizationAccountId, Landlord>,
    unhoused: i128,
    removals: i128,
}

fn whole(value: f64) -> i128 {
    format!("{value:.0}").parse().expect("a whole count")
}

impl Homes {
    fn read(live: &Session) -> Self {
        let graph = live.graph_session().graph();
        let scope = live.graph_session().stable_resolver().scenario_scope();
        let count = |node: NodeId, field: &str| {
            whole(graph.node_attribute(node, field).expect("a home's count"))
        };
        let money = |node: NodeId, field: &str| {
            graph
                .node_attribute_currency(node, field)
                .expect("a home's money")
                .micro_units()
        };
        let mut landlords = BTreeMap::new();
        for tenancy in graph.hyperedges(homes::TENANCY) {
            let mut row = Landlord::default();
            let mut account = None;
            for member in graph.members_of(tenancy).expect("members") {
                if graph.node_type_of(member).expect("a type") == homes::LANDLORD {
                    let Ok(StableElementKey::Node { local_name, .. }) =
                        live.graph_session().stable_resolver().node_key(member)
                    else {
                        panic!("a landlord has a name");
                    };
                    account = Some(homes::landlord_account(scope, local_name));
                    row.homes = count(member, "landlord/homes");
                    row.vacant = count(member, "landlord/empty");
                    row.asking = money(member, "landlord/asking-rent");
                    row.sitting = money(member, "landlord/sitting-rent");
                    row.mortgage = money(member, "landlord/mortgage-due");
                    row.cash = money(member, "landlord/cash");
                    continue;
                }
                let read = |field: &str| {
                    whole(
                        graph
                            .membership_attribute(tenancy, member, field)
                            .expect("a tenancy's count"),
                    )
                };
                row.rented += read("tenancy/homes");
                row.evicted += read("tenancy/evicted");
                row.moved_in += read("tenancy/moved-in");
                for field in [
                    "tenancy/owed-late",
                    "tenancy/owed-filed",
                    "tenancy/owed-ordered",
                ] {
                    row.owed += graph
                        .membership_attribute_currency(tenancy, member, field)
                        .expect("a tenancy's debt")
                        .micro_units();
                }
            }
            landlords.insert(account.expect("a tenancy has a landlord"), row);
        }
        let unhoused = graph
            .nodes("HOUSEHOLD")
            .into_iter()
            .filter_map(|node| graph.node_attribute(node, homes::UNHOUSED).ok())
            .map(whole)
            .sum();
        let [housing_court] = graph.nodes(homes::HOUSING_COURT)[..] else {
            panic!("one housing court");
        };
        Self {
            landlords,
            unhoused,
            removals: count(housing_court, "housing-court/removals"),
        }
    }
}

/// Rent due is rent paid or rent owed; homes let, empty and cleared add up; no more households are put out than the
/// court's officers can clear; and a landlord's money goes to its lender first.
fn homes_add_up(
    before: &Homes,
    after: &Homes,
    receipts: &MaterialTickReceipts,
    faults: &mut Faults,
) {
    let mut paid: BTreeMap<OrganizationAccountId, [i128; 3]> = BTreeMap::new();
    for row in &receipts.money_transfers {
        let MoneyTransferPurpose::Cash(purpose) = row.purpose else {
            continue;
        };
        let (kind, posting) = match purpose {
            CashTransferPurpose::Rent => (0, &row.credit),
            CashTransferPurpose::MortgagePayment => (1, &row.debit),
            CashTransferPurpose::RentTake => (2, &row.debit),
            _ => continue,
        };
        let MoneyLocation::Cash(AccountId::Organization(landlord)) = posting.location else {
            faults.0.push(format!("{purpose:?} at {posting:?}"));
            continue;
        };
        paid.entry(landlord).or_default()[kind] += row.credit.delta.micro_units();
    }
    faults.holds(
        || "nobody paid rent".to_owned(),
        paid.values().any(|[rent, ..]| *rent > 0),
    );
    faults.holds(
        || "no lender was paid".to_owned(),
        paid.values().any(|[_, mortgage, _]| *mortgage > 0),
    );
    let mut put_out = 0;
    for (id, now) in &after.landlords {
        let was = before.landlords[id];
        let [rent, mortgage, take] = paid.get(id).copied().unwrap_or_default();
        let who = format!("landlord {:02x?}", &id.as_bytes()[..4]);
        faults.same(&format!("{who}: homes"), now.homes, now.rented + now.vacant);
        let left = was.rented + now.moved_in - now.evicted - now.rented;
        faults.holds(|| format!("{who}: {left} homes left it"), left >= 0);
        let due = was.rented * was.sitting + now.moved_in * was.asking;
        let forgiven = was.owed + due - rent - now.owed;
        let nobody_left = left == 0 && now.evicted == 0;
        faults.holds(
            || format!("{who}: rent due {due} and owed {} is not rent paid {rent} and owed {}: {forgiven} is missing", was.owed, now.owed),
            if nobody_left { forgiven == 0 } else { forgiven >= 0 },
        );
        faults.holds(
            || {
                format!(
                    "{who}: owners took {take} with {mortgage} of {} paid to the lender",
                    was.mortgage
                )
            },
            take == 0 || mortgage == was.mortgage,
        );
        faults.same(
            &format!("{who}: cash"),
            now.cash,
            was.cash + rent - mortgage - take,
        );
        put_out += now.evicted;
    }
    faults.holds(
        || format!("{put_out} put out, the court clears {}", before.removals),
        put_out <= before.removals,
    );
    println!(
        "HOMES rent {} put out {put_out} without a home {} was {}",
        paid.values()
            .map(|[rent, ..]| rent / 1_000_000)
            .sum::<i128>(),
        after.unhoused,
        before.unhoused
    );
}

/// What each public account owes: principal, interest unpaid, and interest due next.
type Debts = BTreeMap<PublicAccountId, (i128, i128, i128)>;

/// What a public account owes on its bonds: principal, and interest owed and due.
fn debts(live: &Session) -> Debts {
    economy(live)
        .financial
        .debt_books
        .iter()
        .map(|book| {
            let sum = |read: fn(&DebtClaim) -> i128| -> i128 { book.claims.iter().map(read).sum() };
            (
                book.account,
                (
                    sum(|claim| claim.principal.micro_units()),
                    sum(|claim| claim.arrears.micro_units()),
                    sum(|claim| claim.due.micro_units()),
                ),
            )
        })
        .collect()
}

/// Each county and government abroad owes what it owed, more by the bonds it sold and less by what it repaid;
/// interest that fell due is paid or stays owed.
fn debts_add_up(
    before: &Debts,
    after: &Debts,
    receipts: &MaterialTickReceipts,
    faults: &mut Faults,
) {
    faults.holds(
        || "no public account keeps a book of debt".to_owned(),
        !after.is_empty(),
    );
    for (account, (principal, arrears, _)) in after {
        let (was, was_arrears, was_due) = before.get(account).copied().unwrap_or_default();
        let moved = |wanted: CashTransferPurpose, credit: bool| -> i128 {
            receipts
                .money_transfers
                .iter()
                .filter(|row| row.purpose == MoneyTransferPurpose::Cash(wanted))
                .filter(|row| {
                    let posting = if credit { &row.credit } else { &row.debit };
                    posting.location == MoneyLocation::Cash(AccountId::Public(*account))
                })
                .map(|row| row.credit.delta.micro_units())
                .sum()
        };
        let sold = moved(CashTransferPurpose::PublicDebtSale, true);
        let repaid = moved(CashTransferPurpose::PublicDebtRepayment, false);
        let interest = moved(CashTransferPurpose::PublicDebtInterest, false);
        let who = format!("public account {}", babylon_tick::hex(&account.as_bytes()));
        faults.same(&format!("{who}: bonds"), *principal, was + sold - repaid);
        faults.same(
            &format!("{who}: unpaid interest"),
            *arrears,
            was_arrears + was_due - interest,
        );
    }
}

/// The game's books, period after period.
pub(crate) struct GameBooks {
    sites: Vec<ProductionSite>,
    faults: Vec<String>,
    money: Money,
    homes: Homes,
    debts: Debts,
    purchases: economic::Audit,
    trade: trade::Audit,
    chain: Option<production_renewal::Audit>,
}

/// Where each workplace of the country stands, which is all the trade books read of it.
pub(crate) fn sites_of(country: &CapturedEconomicCatalog) -> Vec<ProductionSite> {
    country
        .opening()
        .sites
        .iter()
        .map(|site| ProductionSite {
            id: babylon_tick::hex(&site.site_id.as_bytes()),
            location: site.location,
            name: String::new(),
            industry_code: None,
            observed_employment: None,
            roles: vec![],
            sector_code: None,
            function: String::new(),
            processes: vec![],
            inventory: vec![],
        })
        .collect()
}

impl GameBooks {
    /// The books as the game opens.
    pub(crate) fn open(sites: Vec<ProductionSite>, live: &Session) -> Self {
        Self {
            sites,
            faults: vec![],
            money: Money::read(live),
            homes: Homes::read(live),
            debts: debts(live),
            purchases: economic::Audit::default(),
            trade: trade::Audit::default(),
            chain: None,
        }
    }

    /// Adds up the period that `live` has just closed with these receipts.
    pub(crate) fn read(&mut self, live: &Session, receipts: &MaterialTickReceipts) {
        let mut found = Faults::default();
        let (money, homes, debts) = (Money::read(live), Homes::read(live), debts(live));
        money_moves_only_by_receipt(&self.money, &money, receipts, &mut found);
        homes_add_up(&self.homes, &homes, receipts, &mut found);
        debts_add_up(&self.debts, &debts, receipts, &mut found);
        // A second accountant for what households and workplaces buy, for wages, prices, owners and machines.
        if let Err(refusal) = self.purchases.read(receipts) {
            found
                .0
                .push(format!("purchases, wages, prices or machines: {refusal:?}"));
        }
        if let Err(refusal) = self.trade.read(receipts, &self.sites) {
            found.0.push(format!("trade abroad: {refusal:?}"));
        }
        let period = receipts.resolve_tick;
        let chain = match &mut self.chain {
            Some(chain) => chain.read(receipts).map(|_| ()),
            None => production_renewal::Audit::seed(
                live.catalog(),
                live.material().state(),
                period,
                live.material().digest(),
            )
            .map(|chain| self.chain = Some(chain)),
        };
        if let Err(refusal) = chain {
            found
                .0
                .push(format!("goods made, sold and used up: {refusal:?}"));
        }
        for fault in &found.0 {
            println!("BOOKS period {period}: {fault}");
        }
        self.faults.extend(
            found
                .0
                .into_iter()
                .map(|row| format!("period {period}: {row}")),
        );
        (self.money, self.homes, self.debts) = (money, homes, debts);
    }

    /// Nothing was wrong, and the play had something to add up: machines were bought and worked, and goods crossed
    /// the border both ways.
    pub(crate) fn close(self) {
        assert!(self.faults.is_empty(), "{}", self.faults.join("\n"));
        let purchases = self.purchases.summary();
        assert_eq!(
            (purchases.renewal_status, purchases.equipment_status),
            ("observed", "observed")
        );
        assert_eq!(self.trade.report()["status"], "passed");
    }
}
