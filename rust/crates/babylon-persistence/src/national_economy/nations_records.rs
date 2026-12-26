//! Opening felony record estimates (ADR495 P1 and P2). The caller selects
//! both tables outside the campaign. No resident, class, policy, transaction,
//! jail rule or graph field is changed here.

use super::{GroupShares, NationPolicyError as Error, WayneNationPolicy, GROUPS};
use crate::material_runtime::MaterialRuntimeFoundation;
use babylon_graph::stable_element::StableElementKey;
use babylon_material_circuit::{FinalDemandPrincipalId, ResidentAges};
use babylon_practice_contract::WayneNationCounts;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const WHOLE: u64 = 10_000;

/// National rates from a selected `[street.record]` table. The historical
/// percentages by budget group are checked on admission. ADR480 supplies
/// actual opening counts, so the older percentages have no vote in the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawRecord")]
pub struct WayneRecordPolicy {
    black_bps: u64,
    other_bps: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecord {
    black_bps: u64,
    other_bps: u64,
    source: String,
    black_share_bps: GroupShares,
    black_share_source: String,
}

impl TryFrom<RawRecord> for WayneRecordPolicy {
    type Error = Error;

    fn try_from(row: RawRecord) -> Result<Self, Error> {
        if row.black_bps > WHOLE
            || row.other_bps > WHOLE
            || row.source.trim().is_empty()
            || row.black_share_source.trim().is_empty()
        {
            return Err(Error::Table);
        }
        for key in GROUPS {
            if row.black_share_bps.at(key)? > WHOLE {
                return Err(Error::Table);
            }
        }
        Ok(Self {
            black_bps: row.black_bps,
            other_bps: row.other_bps,
        })
    }
}

/// A group's adults at opening and the derived estimate for that group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WayneRecordEstimate {
    pub adults: u64,
    pub rate_bps: u64,
    pub records: u64,
}

impl WayneRecordPolicy {
    /// Weight the two national rates by all residents, round the rate to the
    /// nearest basis point once and floor the estimate for those aged 18+.
    /// Black residents include those who also belong to the migrant group.
    ///
    /// # Errors
    /// Refuses invalid overlap, missing residents or mismatched age bands.
    pub fn estimate(
        &self,
        counts: WayneNationCounts,
        ages: ResidentAges,
    ) -> Result<WayneRecordEstimate, Error> {
        let persons = counts.persons().map_err(Error::Count)?;
        if persons == 0 || ages.persons().map_err(|_| Error::Population)? != persons {
            return Err(Error::Population);
        }
        let adults = ages
            .age_18_64
            .checked_add(ages.age_65_plus)
            .ok_or(Error::Population)?;
        // Each weight is at most 10,000. Even a u64 population fits in these products.
        let weighted = u128::from(counts.black) * u128::from(self.black_bps)
            + u128::from(persons - counts.black) * u128::from(self.other_bps);
        let rate = (weighted + u128::from(persons / 2)) / u128::from(persons);
        Ok(WayneRecordEstimate {
            adults,
            rate_bps: u64::try_from(rate).map_err(|_| Error::Table)?,
            records: u64::try_from(u128::from(adults) * rate / u128::from(WHOLE))
                .map_err(|_| Error::Population)?,
        })
    }

    /// Read ages, memberships and the six Wayne groups from one admitted
    /// foundation. As in ADR490, carved-out accounts stay in the county ledger
    /// and are excluded from the street trade.
    ///
    /// # Errors
    /// Refuses a missing national catalog, inconsistent group or missing ages.
    pub fn opening(
        &self,
        foundation: &MaterialRuntimeFoundation,
        nations: &WayneNationPolicy,
    ) -> Result<BTreeMap<FinalDemandPrincipalId, WayneRecordEstimate>, Error> {
        let catalog = foundation
            .graph_foundation()
            .content_bundle()
            .economic_catalog()
            .ok_or(Error::Location)?;
        let ledger = nations.capture(catalog)?;
        let book = foundation
            .initial_register()
            .state()
            .household_lifecycle()
            .ok_or(Error::Population)?;
        let mut estimates = BTreeMap::new();
        let mut groups = BTreeSet::new();
        for row in &catalog.opening().households {
            let id = row.principal_id;
            let Some(group) = ledger.groups().get(&id) else {
                continue;
            };
            let StableElementKey::Node { local_name, .. } = &row.subject else {
                return Err(Error::Principal);
            };
            if !local_name.starts_with("household-") {
                continue;
            }
            let key = catalog.national_household_budget(id).ok_or(Error::Budget)?;
            if !groups.insert(key) {
                return Err(Error::Budget);
            }
            let ages = book.position(id).ok_or(Error::Principal)?.ages;
            estimates.insert(id, self.estimate(group.counts, ages)?);
        }
        if groups.len() != GROUPS.len() {
            return Err(Error::Budget);
        }
        Ok(estimates)
    }
}

#[cfg(test)]
#[path = "nations_records_tests.rs"]
mod tests;
