//! Match both sides of commercial credit (PER-393). An overdue event
//! reclassifies principal. It does not draw a second bill or move cash.

use super::Arm;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, Bill, BillEvent, CashTransferPurpose, MoneyLocation,
    MoneyTransferPurpose, SiteId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Debug, Copy, Clone, Serialize)]
pub struct Flow {
    pub drawn: i128,
    pub returned: i128,
    pub cancelled: i128,
    pub paid: i128,
    pub overdue: i128,
    pub written_off: i128,
}

impl Flow {
    fn record(&mut self, event: BillEvent, value: i128) {
        assert!(value > 0);
        match event {
            BillEvent::Drawn => self.drawn += value,
            BillEvent::Returned => self.returned += value,
            BillEvent::Cancelled => self.cancelled += value,
            BillEvent::Paid => self.paid += value,
            BillEvent::Overdue => self.overdue += value,
            BillEvent::WrittenOff => self.written_off += value,
        }
    }
}

#[derive(Default, Debug)]
struct Pair {
    opened_due: i128,
    opened_overdue: i128,
    closed_due: i128,
    closed_overdue: i128,
    advanced: i128,
    repaid: i128,
    flow: Flow,
}

impl Pair {
    fn reconciles(&self) -> bool {
        let f = self.flow;
        let settled = f.cancelled + f.paid;
        let previously_unpaid = (self.opened_overdue - settled).max(0);
        f.drawn == self.advanced
            && f.paid + f.returned == self.repaid
            && f.drawn - f.returned == self.closed_due
            && f.overdue == self.closed_overdue
            && f.written_off == previously_unpaid
            && self.opened_due + self.opened_overdue == settled + f.written_off + f.overdue
    }
}

type Pairs = BTreeMap<(SiteId, SiteId), Pair>;

#[derive(Clone, Copy)]
enum Stage {
    Opening,
    Closing,
}

fn book(pairs: &mut Pairs, rows: &[Bill], stage: Stage) -> i128 {
    let mut total = 0;
    for bill in rows {
        assert_ne!(bill.creditor, bill.debtor);
        let pair = pairs.entry((bill.creditor, bill.debtor)).or_default();
        let due = bill.due.micro_units();
        let overdue = bill.overdue.micro_units();
        assert!(due >= 0 && overdue >= 0 && due + overdue > 0);
        let (a, b) = if matches!(stage, Stage::Opening) {
            (&mut pair.opened_due, &mut pair.opened_overdue)
        } else {
            (&mut pair.closed_due, &mut pair.closed_overdue)
        };
        assert_eq!((*a, *b), (0, 0), "duplicate bill");
        *a = due;
        *b = overdue;
        total += due + overdue;
    }
    total
}

fn match_cash(pairs: &mut Pairs, receipts: &MaterialTickReceipts) {
    for row in &receipts.money_transfers {
        let advance = match row.purpose {
            MoneyTransferPurpose::Cash(CashTransferPurpose::TradeCredit) => true,
            MoneyTransferPurpose::Cash(CashTransferPurpose::TradeCreditPayment) => false,
            _ => continue,
        };
        let (MoneyLocation::Cash(AccountId::Site(from)), MoneyLocation::Cash(AccountId::Site(to))) =
            (row.debit.location, row.credit.location)
        else {
            panic!("commercial credit requires two business accounts")
        };
        assert_ne!(from, to);
        let amount = row.credit.delta.micro_units();
        assert!(amount > 0);
        assert_eq!(-amount, row.debit.delta.micro_units());
        if advance {
            pairs.entry((from, to)).or_default().advanced += amount;
        } else {
            pairs.entry((to, from)).or_default().repaid += amount;
        }
    }
}

#[derive(Serialize)]
pub struct Settlement {
    pub opening: i128,
    pub closing: i128,
    pub pairs: usize,
    pub flow: Flow,
}

pub fn settle(
    opening: &[Bill],
    closing: &[Bill],
    receipts: &MaterialTickReceipts,
    arm: Arm,
) -> Settlement {
    let mut pairs = Pairs::new();
    let opening = book(&mut pairs, opening, Stage::Opening);
    let closing = book(&mut pairs, closing, Stage::Closing);
    let mut flow = Flow::default();
    for row in &receipts.adjustments {
        if let AdjustmentReceipt::Bill(bill) = row {
            assert_eq!(bill.period, receipts.resolve_tick);
            assert_ne!(bill.creditor, bill.debtor);
            flow.record(bill.event, bill.amount.micro_units());
            pairs
                .entry((bill.creditor, bill.debtor))
                .or_default()
                .flow
                .record(bill.event, bill.amount.micro_units());
        }
    }
    match_cash(&mut pairs, receipts);
    assert!(arm.credit || pairs.is_empty(), "bills in the cash-only arm");
    for (&(maker, buyer), pair) in &pairs {
        assert!(pair.reconciles(), "{maker:?} -> {buyer:?} {pair:?}");
        if pair.flow.cancelled > 0 {
            assert_eq!(pair.flow.cancelled, pairs[&(buyer, maker)].flow.cancelled);
        }
    }
    Settlement {
        opening,
        closing,
        pairs: pairs.len(),
        flow,
    }
}

#[test]
fn cash_writes_and_aging_are_independently_required() {
    let mut pair = Pair {
        opened_due: 15,
        opened_overdue: 10,
        closed_due: 0,
        closed_overdue: 15,
        advanced: 0,
        repaid: 3,
        flow: Flow {
            paid: 3,
            cancelled: 2,
            written_off: 5,
            overdue: 15,
            ..Flow::default()
        },
    };
    assert!(pair.reconciles());
    pair.repaid = 2;
    assert!(!pair.reconciles());
    pair.repaid = 3;
    pair.flow.written_off = 4;
    pair.flow.overdue += 1;
    pair.closed_overdue += 1;
    assert!(
        !pair.reconciles(),
        "write-offs may not be relabelled as overdue"
    );
    let mut new = Pair {
        closed_due: 10,
        advanced: 13,
        repaid: 3,
        flow: Flow {
            drawn: 13,
            returned: 3,
            ..Flow::default()
        },
        ..Pair::default()
    };
    assert!(new.reconciles());
    new.closed_due += 3;
    assert!(!new.reconciles());
}
