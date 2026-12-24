//! What businesses owe each other on bills at one authenticated completed period (PER-393, ADR398).

use super::saved_readings::wire;
use super::{ObserverEconomyError, ObserverMaterialCursor};
use crate::economic_catalog::EconomicOpening;
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::observer_material::ObserverFrameClose;
use babylon_material_circuit::{
    AdjustmentReceipt, Bill, BillEvent, BillReceipt, CircuitAccounting, SiteId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, ObserverEconomyError>;
const INVALID: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// What stands between one business and another after a close, in micros.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillStanding {
    /// The other business.
    #[serde(with = "wire::site")]
    pub site_id: SiteId,
    pub name: String,
    /// Falls due as the next period opens.
    pub due_micros: i128,
    /// Was not paid as this period opened; written off if it is not paid as the next one opens.
    pub overdue_micros: i128,
    /// The maker gave this up as this period opened.
    pub written_off_micros: i128,
}

/// The bills of one business: what it owes its makers and what its buyers owe it, the largest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteBillsReading {
    pub owes: Vec<BillStanding>,
    pub owed: Vec<BillStanding>,
}

/// What every business together owes the others after a close, and what became of their bills in the period.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllBillsReading {
    /// Owed after the close, due and overdue.
    pub owed_micros: i128,
    /// Of that, what was not paid as the period opened.
    pub overdue_micros: i128,
    /// The businesses that owe, and those that are owed.
    pub debtors: usize,
    pub creditors: usize,
    /// Sold on bills in the period, less what came back for goods that were not sent.
    pub sold_micros: i128,
    /// Paid as the period opened, in cash and against bills the other way.
    pub paid_micros: i128,
    /// Given up as the period opened.
    pub written_off_micros: i128,
    /// The businesses that owe the most, with all they owe.
    pub largest: Vec<BillStanding>,
    /// The businesses whose debt was written off, with the sum.
    pub failed: Vec<BillStanding>,
}

/// How many of the largest debtors a reading of every business names.
const NAMED: usize = 5;

#[derive(Default, Clone, Copy)]
struct Sums {
    due: i128,
    overdue: i128,
    written_off: i128,
}

impl Sums {
    fn owed(self) -> Result<i128> {
        self.due.checked_add(self.overdue).ok_or(INVALID)
    }
}

fn add(sum: &mut i128, amount: i128) -> Result<()> {
    *sum = sum.checked_add(amount).ok_or(INVALID)?;
    Ok(())
}

/// The rows of `sums`, the largest first and equal ones by identity, each with its business's name.
fn ranked(
    names: &BTreeMap<SiteId, &str>,
    sums: BTreeMap<SiteId, Sums>,
) -> Result<Vec<BillStanding>> {
    let mut rows = Vec::with_capacity(sums.len());
    for (site_id, sum) in sums {
        rows.push((
            sum.owed()?.checked_add(sum.written_off).ok_or(INVALID)?,
            BillStanding {
                site_id,
                name: (*names.get(&site_id).ok_or(INVALID)?).to_owned(),
                due_micros: sum.due,
                overdue_micros: sum.overdue,
                written_off_micros: sum.written_off,
            },
        ));
    }
    rows.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.site_id.cmp(&y.site_id)));
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}

fn site_reading(
    names: &BTreeMap<SiteId, &str>,
    bills: &[Bill],
    events: &[BillReceipt],
    site: SiteId,
) -> Result<SiteBillsReading> {
    let mut to_makers: BTreeMap<SiteId, Sums> = BTreeMap::new();
    let mut from_buyers: BTreeMap<SiteId, Sums> = BTreeMap::new();
    let mut record = |creditor: SiteId, debtor: SiteId, sum: Sums| -> Result<()> {
        let row = if debtor == site {
            to_makers.entry(creditor).or_default()
        } else if creditor == site {
            from_buyers.entry(debtor).or_default()
        } else {
            return Ok(());
        };
        add(&mut row.due, sum.due)?;
        add(&mut row.overdue, sum.overdue)?;
        add(&mut row.written_off, sum.written_off)
    };
    for bill in bills {
        let sum = Sums {
            due: bill.due.micro_units(),
            overdue: bill.overdue.micro_units(),
            written_off: 0,
        };
        record(bill.creditor, bill.debtor, sum)?;
    }
    for event in events.iter().filter(|e| e.event == BillEvent::WrittenOff) {
        let sum = Sums {
            written_off: event.amount.micro_units(),
            ..Sums::default()
        };
        record(event.creditor, event.debtor, sum)?;
    }
    Ok(SiteBillsReading {
        owes: ranked(names, to_makers)?,
        owed: ranked(names, from_buyers)?,
    })
}

fn all_reading(
    names: &BTreeMap<SiteId, &str>,
    bills: &[Bill],
    events: &[BillReceipt],
) -> Result<AllBillsReading> {
    let mut reading = AllBillsReading::default();
    let mut debts: BTreeMap<SiteId, Sums> = BTreeMap::new();
    let mut creditors = BTreeSet::new();
    for bill in bills {
        let row = debts.entry(bill.debtor).or_default();
        add(&mut row.due, bill.due.micro_units())?;
        add(&mut row.overdue, bill.overdue.micro_units())?;
        add(&mut reading.owed_micros, bill.due.micro_units())?;
        add(&mut reading.owed_micros, bill.overdue.micro_units())?;
        add(&mut reading.overdue_micros, bill.overdue.micro_units())?;
        creditors.insert(bill.creditor);
    }
    let mut failed: BTreeMap<SiteId, Sums> = BTreeMap::new();
    for event in events {
        let amount = event.amount.micro_units();
        match event.event {
            BillEvent::Drawn => add(&mut reading.sold_micros, amount)?,
            BillEvent::Returned => add(&mut reading.sold_micros, -amount)?,
            BillEvent::Paid | BillEvent::Cancelled => add(&mut reading.paid_micros, amount)?,
            BillEvent::WrittenOff => {
                add(&mut reading.written_off_micros, amount)?;
                let row = failed.entry(event.debtor).or_default();
                add(&mut row.written_off, amount)?;
            }
            // The bill itself still stands and says so.
            BillEvent::Overdue => {}
        }
    }
    reading.debtors = debts.len();
    reading.creditors = creditors.len();
    reading.largest = ranked(names, debts)?;
    reading.largest.truncate(NAMED);
    reading.failed = ranked(names, failed)?;
    reading.failed.truncate(NAMED);
    Ok(reading)
}

fn names(opening: &EconomicOpening) -> BTreeMap<SiteId, &str> {
    opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.label.as_str()))
        .collect()
}

fn events(receipts: &MaterialTickReceipts) -> Vec<BillReceipt> {
    receipts
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::Bill(bill) => Some(*bill),
            _ => None,
        })
        .collect()
}

/// The bills of the country and of each business that has any, at one close.
pub(super) fn readings(
    admission: &EconomicContentAdmission,
    close: &ObserverFrameClose,
) -> Result<(AllBillsReading, BTreeMap<SiteId, SiteBillsReading>)> {
    let CircuitAccounting::Monetary(economy) = &close.register.state().accounting else {
        return Ok(Default::default());
    };
    let names = names(admission.view().opening);
    let (bills, events) = (&economy.financial.bills, events(&close.receipts));
    let parties: BTreeSet<SiteId> = bills
        .iter()
        .flat_map(|bill| [bill.creditor, bill.debtor])
        .chain(events.iter().flat_map(|row| [row.creditor, row.debtor]))
        .collect();
    let mut sites = BTreeMap::new();
    for site in parties {
        sites.insert(site, site_reading(&names, bills, &events, site)?);
    }
    Ok((all_reading(&names, bills, &events)?, sites))
}

impl ObserverMaterialCursor {
    /// Read what one business owes its makers and what its buyers owe it at the displayed close.
    ///
    /// # Errors
    /// Refuses changed frames, an unknown business and sums that do not fit.
    pub fn site_bills_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<SiteBillsReading> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        let names = names(admission.view().opening);
        if !names.contains_key(&site) {
            return Err(ObserverEconomyError::SiteAbsent);
        }
        let CircuitAccounting::Monetary(economy) = &close.register.state().accounting else {
            return Ok(SiteBillsReading::default());
        };
        let events = events(&close.receipts);
        site_reading(&names, &economy.financial.bills, &events, site)
    }

    /// Read what every business together owes the others at the displayed close.
    ///
    /// # Errors
    /// Refuses changed frames and sums that do not fit.
    pub fn all_bills_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<AllBillsReading> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        let CircuitAccounting::Monetary(economy) = &close.register.state().accounting else {
            return Ok(AllBillsReading::default());
        };
        all_reading(
            &names(admission.view().opening),
            &economy.financial.bills,
            &events(&close.receipts),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_kernel::currency::Currency;

    fn site(tag: u8) -> SiteId {
        SiteId::from_bytes([tag; 32])
    }

    fn bill(creditor: u8, debtor: u8, due: i128, overdue: i128) -> Bill {
        Bill {
            creditor: site(creditor),
            debtor: site(debtor),
            due: Currency::from_micro_units(due),
            overdue: Currency::from_micro_units(overdue),
        }
    }

    fn event(creditor: u8, debtor: u8, event: BillEvent, amount: i128) -> BillReceipt {
        BillReceipt {
            period: 3,
            creditor: site(creditor),
            debtor: site(debtor),
            event,
            amount: Currency::from_micro_units(amount),
        }
    }

    fn named() -> BTreeMap<SiteId, &'static str> {
        BTreeMap::from([(site(1), "Mill"), (site(2), "Shop"), (site(3), "Plant")])
    }

    #[test]
    fn a_business_reads_both_sides_of_its_bills_the_largest_first() {
        let bills = [bill(1, 2, 40, 0), bill(2, 3, 5, 0), bill(3, 2, 50, 30)];
        let events = [event(1, 2, BillEvent::WrittenOff, 7)];
        let reading = site_reading(&named(), &bills, &events, site(2)).expect("a reading");
        let owes: Vec<_> = reading
            .owes
            .iter()
            .map(|row| {
                let standing = (row.due_micros, row.overdue_micros, row.written_off_micros);
                (row.name.as_str(), standing)
            })
            .collect();
        assert_eq!(owes, [("Plant", (50, 30, 0)), ("Mill", (40, 0, 7))]);
        assert_eq!(reading.owed.len(), 1);
        assert_eq!(reading.owed[0].name, "Plant");
    }

    #[test]
    fn the_country_adds_what_stands_and_what_became_of_the_bills() {
        let bills = [bill(1, 2, 40, 0), bill(2, 3, 5, 0), bill(3, 2, 50, 30)];
        let events = [
            event(1, 2, BillEvent::Drawn, 60),
            event(1, 2, BillEvent::Returned, 20),
            event(2, 1, BillEvent::Cancelled, 3),
            event(2, 1, BillEvent::Paid, 9),
            event(3, 2, BillEvent::Overdue, 30),
            event(1, 3, BillEvent::WrittenOff, 7),
        ];
        let reading = all_reading(&named(), &bills, &events).expect("a reading");
        assert_eq!((reading.owed_micros, reading.overdue_micros), (125, 30));
        assert_eq!((reading.debtors, reading.creditors), (2, 3));
        assert_eq!((reading.sold_micros, reading.paid_micros), (40, 12));
        assert_eq!(reading.written_off_micros, 7);
        assert_eq!(reading.largest[0].name, "Shop");
        assert_eq!(reading.failed[0].name, "Plant");
    }

    #[test]
    fn a_bill_of_a_business_the_opening_does_not_name_is_refused() {
        let bills = [bill(9, 2, 1, 0)];
        assert!(site_reading(&named(), &bills, &[], site(2)).is_err());
    }
}
