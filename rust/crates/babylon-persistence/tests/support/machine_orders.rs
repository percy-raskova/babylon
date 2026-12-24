//! What businesses did with their money and which machines they ordered at a close, by trade (ADR463). Printed after
//! each close and never asserted: `MACHINES k trade` counts the uses the rule chose, and for the businesses that
//! grow, for those that let machines go and for those the rule does not judge, the machines wanted (replaced and
//! added), those their free money pays for and those ordered.
use super::country_bench::BenchPeriod;
use super::first_periods::Facts;
use babylon_material_circuit::{AdjustmentReceipt, MoneyUse, ProcessId};
use std::collections::BTreeMap;

/// The machines of some businesses: how many ask, what they want, what their free money pays for, what they order.
#[derive(Clone, Copy, Default)]
struct Asked {
    businesses: u64,
    wanted: u64,
    paid_for: u64,
    ordered: u64,
}

impl Asked {
    fn text(self) -> String {
        format!(
            "{} ask for {}, can pay {}, order {}",
            self.businesses, self.wanted, self.paid_for, self.ordered
        )
    }
}

#[derive(Default)]
struct Trade {
    /// By `MoneyUse::tag`.
    uses: [u64; 5],
    /// Growing or saving labor, shrinking or keeping, and not judged.
    asked: [Asked; 3],
    /// The businesses that order over a tenth, a quarter and a half of the machines they hold.
    large: [u64; 3],
    /// The largest order of a business beside the machines it holds: what it orders and the machines
    /// it holds.
    largest: (u64, u64),
    /// What one more machine earns a year, in basis points, by judged business.
    yearly: Vec<i64>,
    /// Of the machines ordered, those of the businesses over a half of the machines they hold.
    in_large: u64,
}

/// The lines of one close.
pub fn close(facts: &Facts, stepped: &BenchPeriod) -> Vec<String> {
    let used: BTreeMap<ProcessId, (MoneyUse, i64)> = stepped
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::MoneyUse(used) => {
                Some((used.process_id, (used.chosen, used.machine_yearly_bps)))
            }
            _ => None,
        })
        .collect();
    let mut trades: BTreeMap<&str, Trade> = BTreeMap::new();
    for row in &stepped.receipts.investment {
        let Some(name) = facts.trade(row.site_id) else {
            continue;
        };
        let trade = trades.entry(name).or_default();
        let read = used.get(&row.process_id).copied();
        let chosen = read.map(|(chosen, _)| chosen);
        if let Some((chosen, yearly)) = read {
            trade.yearly.push(yearly);
            trade.uses[usize::from(chosen.tag())] += 1;
        }
        let wanted = row.replacement_requested_units + row.expansion_requested_units;
        if wanted == 0 {
            continue;
        }
        if row.installed_units > 0 {
            for (count, share) in trade.large.iter_mut().zip([10, 4, 2]) {
                *count += u64::from(row.admitted_units * share > row.installed_units);
            }
            if row.admitted_units * 2 > row.installed_units {
                trade.in_large += row.admitted_units;
            }
            let (ordered, installed) = trade.largest;
            if u128::from(row.admitted_units) * u128::from(installed.max(1))
                > u128::from(ordered) * u128::from(row.installed_units)
            {
                trade.largest = (row.admitted_units, row.installed_units);
            }
        }
        let at = match chosen {
            Some(MoneyUse::Grow | MoneyUse::SaveLabor) => 0,
            Some(_) => 1,
            None => 2,
        };
        let price = row.unit_price.micro_units();
        let pays = u64::try_from((row.free_cash.micro_units() / price).min(i128::from(wanted)))
            .expect("no more than is wanted");
        let sums = &mut trade.asked[at];
        sums.businesses += 1;
        sums.wanted += wanted;
        sums.paid_for += pays;
        sums.ordered += row.admitted_units;
    }
    trades
        .iter_mut()
        .map(|(name, trade)| {
            trade.yearly.sort_unstable();
            let part = |quarter: usize| {
                let last = trade.yearly.len().saturating_sub(1);
                trade.yearly.get(last * quarter / 4).copied().unwrap_or(0)
            };
            let [keep, grow, save, let_go, idle] = trade.uses;
            let [growing, others, unjudged] = trade.asked;
            format!(
                "MACHINES {} {name}: grow {grow}, save labor {save}, keep {keep}, let go {let_go}, let idle go {idle}; growing: {}; other judged: {}; not judged: {}; ordering over a tenth of their machines {}, a quarter {}, a half {} with {} ordered; the largest order {} on {} machines; one more machine earns a year, in basis points: lower quarter {}, middle {}, upper quarter {}",
                stepped.period,
                growing.text(),
                others.text(),
                unjudged.text(),
                trade.large[0],
                trade.large[1],
                trade.large[2],
                trade.in_large,
                trade.largest.0,
                trade.largest.1,
                part(1),
                part(2),
                part(3),
            )
        })
        .collect()
}
