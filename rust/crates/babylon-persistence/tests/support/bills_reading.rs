//! What businesses owe each other, close by close (PER-393), read from the engine's own state and receipts and
//! never asserted: what was drawn on bills, returned, cancelled, paid, fell overdue and was written off in the
//! period, what stands owed after the close, and the same sums set against the period's sales between
//! businesses, so that debt that outruns trade shows. One line for the whole economy, one for each kind
//! of business that owes, and one that names the largest debtors.
use super::country_bench::BenchPeriod;
use super::money_by_holder::HolderFacts;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, Bill, BillEvent, CircuitAccounting, MaterialCircuitState, SiteId,
};
use std::collections::{BTreeMap, BTreeSet};

/// How many of the largest debtors a close names.
const MOST: usize = 6;

/// The sums of one part of the economy, by the debtor's kind, in micros.
#[derive(Default)]
struct Part {
    by_event: BTreeMap<BillEvent, (usize, i128)>,
    due: i128,
    overdue: i128,
    debtors: BTreeSet<SiteId>,
    late: BTreeSet<SiteId>,
    /// The cash of the businesses that owe an overdue bill.
    late_cash: i128,
    largest: i128,
}

const fn name(event: BillEvent) -> &'static str {
    match event {
        BillEvent::Drawn => "drawn",
        BillEvent::Returned => "returned",
        BillEvent::Cancelled => "cancelled",
        BillEvent::Paid => "paid",
        BillEvent::Overdue => "fell overdue",
        BillEvent::WrittenOff => "written off",
    }
}

fn bn(micros: i128) -> String {
    #[allow(clippy::cast_precision_loss, reason = "a print of a sum")]
    let value = micros as f64 / 1e15;
    format!("{value:.3}")
}

/// The lines of one close; none where the state holds no bill and the period wrote none.
pub fn close(
    facts: &HolderFacts,
    stepped: &BenchPeriod,
    state: &MaterialCircuitState,
) -> Vec<String> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Vec::new();
    };
    let part_of = |site: SiteId| facts.workplace(site).0.to_owned();
    let mut parts: BTreeMap<String, Part> = BTreeMap::new();
    for row in &stepped.adjustments {
        let AdjustmentReceipt::Bill(bill) = row else {
            continue;
        };
        for key in ["all".to_owned(), part_of(bill.debtor)] {
            let sum = parts
                .entry(key)
                .or_default()
                .by_event
                .entry(bill.event)
                .or_default();
            sum.0 += 1;
            sum.1 += bill.amount.micro_units();
        }
    }
    let mut debts: BTreeMap<SiteId, i128> = BTreeMap::new();
    for Bill {
        debtor,
        due,
        overdue,
        ..
    } in &economy.financial.bills
    {
        *debts.entry(*debtor).or_default() += due.micro_units() + overdue.micro_units();
        let cash = economy
            .book
            .cash(AccountId::Site(*debtor))
            .expect("a debtor has cash")
            .micro_units();
        for key in ["all".to_owned(), part_of(*debtor)] {
            let part = parts.entry(key).or_default();
            part.due += due.micro_units();
            part.overdue += overdue.micro_units();
            part.debtors.insert(*debtor);
            part.largest = part.largest.max(due.micro_units() + overdue.micro_units());
            if overdue.micro_units() > 0 && part.late.insert(*debtor) {
                part.late_cash += cash;
            }
        }
    }
    let mut most: Vec<(i128, SiteId)> = debts.iter().map(|(&site, &owed)| (owed, site)).collect();
    most.sort_unstable_by(|a, b| b.cmp(a));
    let named = most
        .iter()
        .take(MOST)
        .map(|&(owed, site)| {
            let (holder, trade) = facts.workplace(site);
            let id = site.as_bytes();
            let cash = economy
                .book
                .cash(AccountId::Site(site))
                .expect("a debtor has cash")
                .micro_units();
            format!(
                "{}.{} ({holder}, {trade}) {} of its cash {}",
                id[0],
                id[1],
                bn(owed),
                bn(cash)
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    let mut lines: Vec<String> = parts
        .iter()
        .map(|(key, part)| {
            let events = part
                .by_event
                .iter()
                .map(|(&event, (count, micros))| format!("{} {} ({count})", name(event), bn(*micros)))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "TICK-BILLS {} {key}: {events}; owed after the close: due {} overdue {} by {} businesses, {} of them late with {} cash; the largest bill {} (thousand millions of dollars)",
                stepped.period,
                bn(part.due),
                bn(part.overdue),
                part.debtors.len(),
                part.late.len(),
                bn(part.late_cash),
                bn(part.largest),
            )
        })
        .collect();
    if !named.is_empty() {
        lines.push(format!("TICK-DEBTORS {}: {named}", stepped.period));
    }
    lines
}
