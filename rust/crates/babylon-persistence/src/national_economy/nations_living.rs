//! Read the existing catalog and period receipts without changing the campaign.

use super::{NationPolicyError as Error, WayneNationPolicy};
use crate::economic_catalog::{CapturedEconomicCatalog, EconomicHouseholdSeed};
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_material_circuit::{FinalDemandPrincipalId, HouseholdLifecycleReceipt, ResidentAges};
use babylon_practice_contract::WayneNationCounts;
use std::collections::BTreeMap;

/// One principal keeps its own counts, including residents in collective housing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WayneNationGroup {
    pub counts: WayneNationCounts,
    pub households: u64,
    /// Catalog seeds have totals only. Each closed period supplies all four bands.
    pub ages: Option<ResidentAges>,
}

/// A derived reading. Nothing here is attached to the live register or the save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayneNationLedger {
    completed: u64,
    groups: BTreeMap<FinalDemandPrincipalId, WayneNationGroup>,
}

impl WayneNationPolicy {
    /// Bind the selected table to the captured national catalog's own budget keys.
    ///
    /// # Errors
    /// Refuses a missing identity, an incomplete opening, or inconsistent counts.
    pub fn capture(&self, catalog: &CapturedEconomicCatalog) -> Result<WayneNationLedger, Error> {
        self.seed(&catalog.opening().households, |id| {
            catalog.national_household_budget(id)
        })
    }

    pub(super) fn seed(
        &self,
        households: &[EconomicHouseholdSeed],
        budget: impl Fn(FinalDemandPrincipalId) -> Option<HouseholdBudgetKey>,
    ) -> Result<WayneNationLedger, Error> {
        let mut keys = BTreeMap::new();
        for row in households
            .iter()
            .filter(|row| row.location == self.location)
        {
            keys.insert(
                row.principal_id,
                budget(row.principal_id).ok_or(Error::Principal)?,
            );
        }
        let counts = self.bind(households, &keys)?;
        let mut groups = BTreeMap::new();
        for row in households {
            if let Some(&reading) = counts.get(&row.principal_id) {
                groups.insert(
                    row.principal_id,
                    WayneNationGroup {
                        counts: reading,
                        households: row.households,
                        ages: None,
                    },
                );
            }
        }
        Ok(WayneNationLedger {
            completed: 0,
            groups,
        })
    }
}

impl WayneNationLedger {
    /// Last completed period, zero at capture.
    #[must_use]
    pub const fn completed(&self) -> u64 {
        self.completed
    }

    /// Only Wayne's principals, with no consolidation by budget or nation.
    #[must_use]
    pub const fn groups(&self) -> &BTreeMap<FinalDemandPrincipalId, WayneNationGroup> {
        &self.groups
    }

    /// Read the next validated close. The caller authenticates the material
    /// receipts. Other counties' principals are outside this reading.
    ///
    /// # Errors
    /// Requires one balanced receipt for each Wayne group, matching the last
    /// close. Refuses gaps, repeats, population drift and impossible overlap.
    pub fn advance(
        &self,
        period: u64,
        receipts: &[HouseholdLifecycleReceipt],
    ) -> Result<Self, Error> {
        if self.completed.checked_add(1) != Some(period) {
            return Err(Error::Period);
        }
        let mut groups = BTreeMap::new();
        for receipt in receipts {
            let Some(prior) = self.groups.get(&receipt.principal_id) else {
                continue;
            };
            if receipt.period != period {
                return Err(Error::Period);
            }
            receipt.validate().map_err(|_| Error::Receipt)?;
            let opening = receipt.opening.persons().map_err(|_| Error::Population)?;
            if prior.counts.persons().map_err(Error::Count)? != opening
                || prior.households != receipt.opening_households
                || prior.ages.is_some_and(|ages| ages != receipt.opening)
            {
                return Err(Error::Population);
            }
            let closing = receipt.closing.persons().map_err(|_| Error::Population)?;
            let group = WayneNationGroup {
                counts: prior
                    .counts
                    .with_population(closing)
                    .map_err(Error::Count)?,
                households: receipt.closing_households,
                ages: Some(receipt.closing),
            };
            if groups.insert(receipt.principal_id, group).is_some() {
                return Err(Error::Principal);
            }
        }
        if groups.len() != self.groups.len() {
            return Err(Error::Principal);
        }
        Ok(Self {
            completed: period,
            groups,
        })
    }
}
