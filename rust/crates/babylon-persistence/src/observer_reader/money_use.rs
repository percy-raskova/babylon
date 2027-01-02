//! What a business did with its money at one authenticated completed period, and the yearly profit rates it compared
//! (ADR463).

use super::{ObserverEconomyError, ObserverMaterialCursor};
use crate::identity::CampaignId;
use crate::observer_material::ClosedFrame;
use babylon_material_circuit::{AdjustmentReceipt, MoneyUse, MoneyUseReceipt, ProcessId, SiteId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, ObserverEconomyError>;
const INVALID: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// What a business did with the money one of its lines of work could take.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoneyUseReading {
    #[serde(with = "chosen")]
    pub chosen: MoneyUse,
    /// What one more of its machines would earn a year on the money it ties up, in basis points.
    pub machine_yearly_bps: i64,
    /// What machines that save labor would earn a year, where it could change to them.
    pub step_yearly_bps: Option<i64>,
    /// The least its owners ask of their money a year.
    pub least_yearly_bps: u32,
    /// The machines it meant to have before, and means to have from now on.
    pub size_before: u64,
    pub size_after: u64,
    /// The machines it wanted to buy in the period and those it ordered, at the price of one in micros.
    pub wanted: u64,
    pub ordered: u64,
    pub price_micros: i128,
}

/// A use of money as its receipt's byte.
mod chosen {
    use babylon_material_circuit::MoneyUse;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes a reference"
    )]
    pub(super) fn serialize<S: Serializer>(chosen: &MoneyUse, sink: S) -> Result<S::Ok, S::Error> {
        sink.serialize_u8(chosen.tag())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(source: D) -> Result<MoneyUse, D::Error> {
        MoneyUse::of_tag(u8::deserialize(source)?)
            .ok_or_else(|| D::Error::custom("no such use of money"))
    }
}

/// What each business did with its money in the period, by workplace, in the order of its lines of work.
pub(super) fn readings(close: ClosedFrame<'_>) -> Result<BTreeMap<SiteId, Vec<MoneyUseReading>>> {
    let bought: BTreeMap<ProcessId, _> = close
        .receipts
        .investment
        .iter()
        .map(|row| (row.process_id, row))
        .collect();
    let mut sites: BTreeMap<SiteId, Vec<MoneyUseReading>> = BTreeMap::new();
    for row in &close.receipts.adjustments {
        let AdjustmentReceipt::MoneyUse(used) = row else {
            continue;
        };
        let purchase = bought.get(&used.process_id).ok_or(INVALID)?;
        let wanted = purchase
            .replacement_requested_units
            .checked_add(purchase.expansion_requested_units)
            .ok_or(INVALID)?;
        sites.entry(used.site_id).or_default().push(reading(
            used,
            (wanted, purchase.admitted_units),
            purchase.unit_price.micro_units(),
        ));
    }
    Ok(sites)
}

const fn reading(
    used: &MoneyUseReceipt,
    (wanted, ordered): (u64, u64),
    price_micros: i128,
) -> MoneyUseReading {
    MoneyUseReading {
        chosen: used.chosen,
        machine_yearly_bps: used.machine_yearly_bps,
        step_yearly_bps: used.step_yearly_bps,
        least_yearly_bps: used.least_yearly_bps,
        size_before: used.size_before,
        size_after: used.size_after,
        wanted,
        ordered,
        price_micros,
    }
}

impl ObserverMaterialCursor {
    /// Read what one business did with its money at the displayed close: nothing where it isn't judged by profit.
    ///
    /// # Errors
    /// Refuses changed frames, an unknown business and a use without its purchase.
    pub fn site_money_use_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Vec<MoneyUseReading>> {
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
        Ok(readings(close.frame(&admission))?
            .remove(&site)
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_is_the_same_once_saved() {
        let used = MoneyUseReceipt {
            period: 4,
            process_id: ProcessId::from_bytes([1; 32]),
            site_id: SiteId::from_bytes([2; 32]),
            chosen: MoneyUse::SaveLabor,
            machine_yearly_bps: -120,
            step_yearly_bps: Some(1_800),
            least_yearly_bps: 1_000,
            size_before: 40,
            size_after: 55,
        };
        let read = reading(&used, (15, 6), 2_000_000);
        let saved = serde_json::to_vec(&read).expect("it writes");
        assert_eq!(
            serde_json::from_slice::<MoneyUseReading>(&saved).expect("it reads"),
            read
        );
    }
}
