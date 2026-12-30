//! What businesses did with their money and which machines they ordered at a close, by trade (ADR463). Printed after
//! each close and never asserted: `MACHINES k trade` counts the uses the rule chose, and for the businesses that
//! grow, for those that let machines go and for those the rule does not judge, the machines wanted (replaced and
//! added), those their free money pays for and those ordered. `SITES k` says, by trade, what stands on new sites
//! (D261230-a-new-site-takes-time), and `SHORT k` how the businesses whose plan runs more machines than they hold
//! ordered what they lack. `BUSY k` says how much of its machines each trade runs, now, on
//! average and in its busiest turn of the last thirteen, and what the businesses with machines to spare order.
use super::country_bench::BenchPeriod;
use super::first_periods::Facts;
use babylon_material_circuit::{
    AdjustmentReceipt, EquipmentPosition, MoneyUse, ProcessId, ProductiveEquipment, RestartTest,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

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

/// What the businesses of one trade that lack machines for their plan did about it.
#[derive(Default)]
struct Short {
    businesses: u64,
    /// The machines they hold in all, those their plans run beyond them, and those they ask for and order.
    held: u64,
    lacked: u64,
    asked: u64,
    ordered: u64,
    /// Those that ask in this one close for every machine they lack, those that ask for as many as their money
    /// buys, and the rest.
    asked_all: u64,
    asked_all_they_can_pay: u64,
    asked_less: u64,
    lacked_by_the_rest: u64,
}

/// The businesses whose plan runs more machines than they hold, have on order and are putting in.
pub fn short(facts: &Facts, stepped: &BenchPeriod, content: &ProductiveEquipment) -> Vec<String> {
    let mut trades: BTreeMap<&str, Short> = BTreeMap::new();
    for row in &stepped.receipts.investment {
        let (Some(name), Ok(index)) = (
            facts.trade(row.site_id),
            content
                .bindings
                .binary_search_by_key(&row.process_id, |row| row.process_id),
        ) else {
            continue;
        };
        let definition = content
            .definitions
            .iter()
            .find(|row| row.id == content.bindings[index].definition_id)
            .expect("the process's machine");
        let runs = row
            .captured_plan_batches
            .div_ceil(definition.batches_per_unit_per_period);
        let held = row.installed_units
            + row.pending_units
            + row.on_hand_units
            + row.outstanding_inbound_units;
        if runs <= held {
            continue;
        }
        let trade = trades.entry(name).or_default();
        let asked = row.replacement_requested_units + row.expansion_requested_units;
        trade.businesses += 1;
        trade.held += held;
        trade.lacked += runs - held;
        trade.asked += asked;
        trade.ordered += row.admitted_units;
        let paid_for = row.earnings_budget.micro_units() / row.unit_price.micro_units().max(1);
        if asked >= runs - held {
            trade.asked_all += 1;
        } else if i128::from(row.expansion_requested_units) >= paid_for {
            trade.asked_all_they_can_pay += 1;
        } else {
            trade.asked_less += 1;
            trade.lacked_by_the_rest += runs - held;
        }
    }
    trades
        .iter()
        .map(|(name, trade)| {
            format!(
                "SHORT {} {name}: {} businesses hold {} and lack {}, ask for {} and order {}; in this one close {} ask for all they lack, {} for all their money buys, {} for less (they lack {})",
                stepped.period,
                trade.businesses,
                trade.held,
                trade.lacked,
                trade.asked,
                trade.ordered,
                trade.asked_all,
                trade.asked_all_they_can_pay,
                trade.asked_less,
                trade.lacked_by_the_rest,
            )
        })
        .collect()
}

/// The machines on new sites, by trade: how many businesses build, what waits, and what they hold beside it.
pub fn sites(
    facts: &Facts,
    position: &EquipmentPosition,
    content: &ProductiveEquipment,
    period: u64,
) -> Vec<String> {
    let site = |process: ProcessId| {
        content
            .bindings
            .binary_search_by_key(&process, |row| row.process_id)
            .ok()
            .and_then(|index| facts.trade(content.bindings[index].site_id))
    };
    let mut trades: BTreeMap<&str, (BTreeSet<ProcessId>, u64, u64)> = BTreeMap::new();
    for row in position.pending.iter().filter(|row| row.on_a_new_site()) {
        let Some(name) = site(row.process_id) else {
            continue;
        };
        let (builders, waiting, _) = trades.entry(name).or_default();
        builders.insert(row.process_id);
        *waiting += row.units;
    }
    for row in &position.cohorts {
        if let Some((_, _, held)) = site(row.process_id).and_then(|name| trades.get_mut(name)) {
            *held += row.units;
        }
    }
    trades
        .iter()
        .map(|(name, (builders, waiting, held))| {
            format!(
                "SITES {period} {name}: {} businesses build for {waiting} machines beside {held} installed",
                builders.len()
            )
        })
        .collect()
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

/// How much of its machines each business runs, over the last year of turns.
#[derive(Default)]
pub struct Busy {
    /// By process: the machines it had at the first close read, and those its output of each turn took, newest last.
    seen: BTreeMap<ProcessId, (u64, VecDeque<u64>)>,
}

/// What one trade's businesses hold, run and order.
#[derive(Default)]
struct Use {
    businesses: u64,
    installed: u64,
    ran: u64,
    average: u64,
    busiest: u64,
    replaced: u64,
    added: u64,
    /// Those that hold more than a year of their average output takes at eight machines in ten, and what they order.
    ample: u64,
    ample_installed: u64,
    ample_average: u64,
    ample_replaced: u64,
    ample_added: u64,
    /// Those with a fifth more machines than at the first close: then, now, and run on average and at the busiest.
    grown: u64,
    grown_first: u64,
    grown_installed: u64,
    grown_average: u64,
    grown_busiest: u64,
}

impl Busy {
    /// The lines of one close: `BUSY k trade`.
    pub fn close(
        &mut self,
        facts: &Facts,
        stepped: &BenchPeriod,
        content: &ProductiveEquipment,
    ) -> Vec<String> {
        let made: BTreeMap<ProcessId, u64> = stepped
            .receipts
            .production
            .iter()
            .map(|row| (row.process_id, row.produced_batches))
            .collect();
        let mut trades: BTreeMap<&str, Use> = BTreeMap::new();
        for row in &stepped.receipts.investment {
            let Some(name) = facts.trade(row.site_id) else {
                continue;
            };
            let index = content
                .bindings
                .binary_search_by_key(&row.process_id, |row| row.process_id)
                .expect("the process's machine");
            let a_turn = content
                .definitions
                .iter()
                .find(|definition| definition.id == content.bindings[index].definition_id)
                .expect("the process's machine")
                .batches_per_unit_per_period;
            let ran = made
                .get(&row.process_id)
                .map_or(0, |batches| batches.div_ceil(a_turn));
            let (first, turns) = self
                .seen
                .entry(row.process_id)
                .or_insert_with(|| (row.installed_units, VecDeque::new()));
            turns.push_back(ran);
            if turns.len() > 13 {
                turns.pop_front();
            }
            let count = u64::try_from(turns.len()).expect("thirteen at most");
            let average = turns.iter().sum::<u64>().div_ceil(count);
            let busiest = turns.iter().copied().max().unwrap_or(0);
            let held = row.installed_units
                + row.pending_units
                + row.on_hand_units
                + row.outstanding_inbound_units;
            let replaced = row.admitted_units.min(row.replacement_requested_units);
            let added = row.admitted_units - replaced;
            let trade = trades.entry(name).or_default();
            trade.businesses += 1;
            trade.installed += row.installed_units;
            trade.ran += ran;
            trade.average += average;
            trade.busiest += busiest;
            trade.replaced += replaced;
            trade.added += added;
            if held * 8 >= average * 10 {
                trade.ample += 1;
                trade.ample_installed += row.installed_units;
                trade.ample_average += average;
                trade.ample_replaced += replaced;
                trade.ample_added += added;
            }
            if row.installed_units * 5 >= *first * 6 && row.installed_units > *first {
                trade.grown += 1;
                trade.grown_first += *first;
                trade.grown_installed += row.installed_units;
                trade.grown_average += average;
                trade.grown_busiest += busiest;
            }
        }
        trades
            .iter()
            .map(|(name, trade)| {
                format!(
                    "BUSY {} {name}: businesses {} installed {} ran {} average {} busiest {} replaced {} added {}; ample {} installed {} average {} replaced {} added {}; grown {} first {} installed {} average {} busiest {}",
                    stepped.period,
                    trade.businesses,
                    trade.installed,
                    trade.ran,
                    trade.average,
                    trade.busiest,
                    trade.replaced,
                    trade.added,
                    trade.ample,
                    trade.ample_installed,
                    trade.ample_average,
                    trade.ample_replaced,
                    trade.ample_added,
                    trade.grown,
                    trade.grown_first,
                    trade.grown_installed,
                    trade.grown_average,
                    trade.grown_busiest,
                )
            })
            .collect()
    }
}

/// Which test keeps a stopped workplace from restarting: `RESTARTS k trade owner`.
pub fn restarts(facts: &Facts, stepped: &BenchPeriod) -> Vec<String> {
    let mut trades: BTreeMap<(&str, &str), [u64; 7]> = BTreeMap::new();
    for row in &stepped.adjustments {
        let AdjustmentReceipt::Restart(row) = row else {
            continue;
        };
        let owner = if facts.is_public(row.site_id) {
            "public"
        } else {
            "private"
        };
        let at = match (row.test, row.inputs_short) {
            (RestartTest::Restarted, _) => 1,
            (RestartTest::NoBuyer, _) => 2,
            (RestartTest::Failed, true) => 3,
            (RestartTest::Failed, false) if row.turned > 0 => 4,
            (RestartTest::Failed, false) => 5,
            (RestartTest::NotTested | RestartTest::WithoutCash, _) => 6,
        };
        let name = facts.trade(row.site_id).unwrap_or("abroad");
        let counts = trades.entry((name, owner)).or_default();
        counts[0] += u64::from(at < 6);
        counts[at] += 1;
    }
    trades
        .iter()
        .map(|((name, owner), [tested, restarted, unpaid, inputs, little, none, _])| {
            format!(
                "RESTARTS {} {name} {owner}: {tested} tested, {restarted} restarted, {unpaid} without an owner's money, {inputs} without inputs for a batch, {little} turned buyers away for less than a batch costs, {none} turned nobody away",
                stepped.period
            )
        })
        .collect()
}
