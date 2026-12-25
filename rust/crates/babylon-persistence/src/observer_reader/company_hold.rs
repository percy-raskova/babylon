//! What the company that owns a business held back for its stopped plants at one authenticated completed period
//! (ADR464).

use super::{ObserverEconomyError, ObserverMaterialCursor};
use crate::identity::CampaignId;
use crate::observer_material::ClosedFrame;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, CompanyId, HeldForRestartReceipt, RestartTest,
    SiteId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, ObserverEconomyError>;

/// What a company held back before it paid its shareholders, and what became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyHoldReading {
    /// Its stopped plants that would pay and asked it for money at the close before.
    pub plants: u64,
    /// What they asked, what it held back and what its plants took of it, in micros.
    pub asked_micros: i128,
    pub held_micros: i128,
    pub put_in_micros: i128,
    /// Its plants that started again at this close with its money.
    pub restarted: u64,
}

/// What each company held back in the period.
fn of_companies(close: ClosedFrame<'_>) -> BTreeMap<CompanyId, CompanyHoldReading> {
    let adjustments = &close.receipts.adjustments;
    let mut held: BTreeMap<_, _> = adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::HeldForRestart(row) => Some((row.company, reading(row))),
            _ => None,
        })
        .collect();
    for row in adjustments {
        let AdjustmentReceipt::Restart(row) = row else {
            continue;
        };
        let (RestartTest::Restarted, Some(AccountId::Company(company))) = (row.test, row.owner)
        else {
            continue;
        };
        if let Some(reading) = held.get_mut(&company) {
            reading.restarted = reading.restarted.saturating_add(1);
        }
    }
    held
}

fn reading(row: &HeldForRestartReceipt) -> CompanyHoldReading {
    CompanyHoldReading {
        plants: row.plants,
        asked_micros: row.asked.micro_units(),
        held_micros: row.held.micro_units(),
        put_in_micros: row.put_in.micro_units(),
        restarted: 0,
    }
}

/// What the company that owns each workplace held back, by workplace; none for one whose company held nothing.
pub(super) fn readings(close: ClosedFrame<'_>) -> Result<BTreeMap<SiteId, CompanyHoldReading>> {
    let held = of_companies(close);
    let mut sites = BTreeMap::new();
    if held.is_empty() {
        return Ok(sites);
    }
    let CircuitAccounting::Monetary(economy) = &close.register.state().accounting else {
        return Err(ObserverEconomyError::InvalidProjection);
    };
    for claim in &economy.financial.ownership {
        if let AccountId::Company(company) = claim.beneficiary {
            if let Some(reading) = held.get(&company) {
                sites.entry(claim.issuer_site_id).or_insert(*reading);
            }
        }
    }
    Ok(sites)
}

impl ObserverMaterialCursor {
    /// Read what the company that owns one business held back at the displayed close: nothing where no stopped plant of
    /// it asked for money, or no company owns it.
    ///
    /// # Errors
    /// Refuses changed frames and an unknown business.
    pub fn site_company_hold_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<CompanyHoldReading>> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        if !admission
            .view()
            .opening
            .sites
            .iter()
            .any(|row| row.site_id == site)
        {
            return Err(ObserverEconomyError::SiteAbsent);
        }
        Ok(readings(close.frame(&admission))?.remove(&site))
    }
}
