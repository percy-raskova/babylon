//! Standalone admission of Wayne's opening table (ADR480 N1 and N2).
//! The caller supplies an existing national opening. No policy is selected
//! here, and reading the counts neither adds households nor changes balances.

use super::NationalOpening;
use crate::economic_catalog::EconomicHouseholdSeed;
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{FinalDemandPrincipalId, HouseholdKind};
use babylon_practice_contract::{NationCountError, WayneNationCounts, WayneNationShares};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter, Result as FormatResult};

/// Every admitted household group has a named column in the Wayne table.
const GROUPS: [HouseholdBudgetKey; 6] = [
    HouseholdBudgetKey::NoEarnerNonowner,
    HouseholdBudgetKey::EarningLowerPaidHalf,
    HouseholdBudgetKey::EarningBetterPaidForty,
    HouseholdBudgetKey::EarningOwner,
    HouseholdBudgetKey::NoEarnerOwner,
    HouseholdBudgetKey::CollectiveResidence,
];

/// The standalone value of a selected `[nations]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawNations")]
pub struct WayneNationPolicy {
    location: EconomicLocation,
    step_bps: u64,
    groups: BTreeMap<HouseholdBudgetKey, WayneNationShares>,
}

/// The configured table or its binding to a captured opening is inconsistent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NationPolicyError {
    Table,
    Location,
    Membership,
    Budget,
    Principal,
    Population,
    Count(NationCountError),
    Period,
    Receipt,
}

impl Display for NationPolicyError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "Wayne nation policy refused: {self:?}")
    }
}

impl std::error::Error for NationPolicyError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNations {
    evidence_class: String,
    county: String,
    step_bps: u64,
    groups_source: String,
    nation: [RawNation; 6],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNation {
    key: String,
    oppressed: bool,
    settler: bool,
    persons_bps: GroupShares,
    #[serde(default)]
    also_counted_bps: u64,
    source: String,
}

// A named record rejects repeated and missing labels as well as unknown ones.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct GroupShares {
    no_earner_nonowner: u64,
    earning_lower_paid_half: u64,
    earning_better_paid_forty: u64,
    earning_owner: u64,
    no_earner_owner: u64,
    collective_residence: u64,
}

impl GroupShares {
    fn at(&self, key: HouseholdBudgetKey) -> Result<u64, NationPolicyError> {
        match key {
            HouseholdBudgetKey::NoEarnerNonowner => Ok(self.no_earner_nonowner),
            HouseholdBudgetKey::EarningLowerPaidHalf => Ok(self.earning_lower_paid_half),
            HouseholdBudgetKey::EarningBetterPaidForty => Ok(self.earning_better_paid_forty),
            HouseholdBudgetKey::EarningOwner => Ok(self.earning_owner),
            HouseholdBudgetKey::NoEarnerOwner => Ok(self.no_earner_owner),
            HouseholdBudgetKey::CollectiveResidence => Ok(self.collective_residence),
            HouseholdBudgetKey::EarningNonowner | HouseholdBudgetKey::PooledExternal => {
                Err(NationPolicyError::Budget)
            }
        }
    }
}

impl TryFrom<RawNations> for WayneNationPolicy {
    type Error = NationPolicyError;
    fn try_from(raw: RawNations) -> Result<Self, Self::Error> {
        if raw.county != "26163" {
            return Err(NationPolicyError::Location);
        }
        let location = "county:26163"
            .parse()
            .map_err(|_| NationPolicyError::Location)?;
        if raw.evidence_class != "Designed"
            || raw.groups_source.trim().is_empty()
            || !(1..=10_000).contains(&raw.step_bps)
        {
            return Err(NationPolicyError::Table);
        }
        let mut rows = BTreeMap::new();
        for row in &raw.nation {
            if row.source.trim().is_empty()
                || row.settler != (row.key == "settler")
                || row.oppressed == row.settler
                || (row.key != "migrants" && row.also_counted_bps != 0)
                || rows.insert(row.key.as_str(), row).is_some()
            {
                return Err(NationPolicyError::Membership);
            }
        }
        let mut groups = BTreeMap::new();
        for group in GROUPS {
            let share = |key| {
                rows.get(key)
                    .ok_or(NationPolicyError::Membership)?
                    .persons_bps
                    .at(group)
            };
            let shares = WayneNationShares {
                settler_bps: share("settler")?,
                black_bps: share("black")?,
                chicano_bps: share("chicano")?,
                indigenous_bps: share("indigenous")?,
                arab_bps: share("arab")?,
                migrants_bps: share("migrants")?,
                migrants_also_black_bps: rows
                    .get("migrants")
                    .ok_or(NationPolicyError::Membership)?
                    .also_counted_bps,
            };
            // Validate the fractions independently of any particular population.
            WayneNationCounts::opening(0, Some(shares)).map_err(NationPolicyError::Count)?;
            groups.insert(group, shares);
        }
        Ok(Self {
            location,
            step_bps: raw.step_bps,
            groups,
        })
    }
}

impl WayneNationPolicy {
    /// The authored step is retained with the table. This adapter never applies it.
    #[must_use]
    pub const fn step_bps(&self) -> u64 {
        self.step_bps
    }

    /// Read each principal's own share from its captured budget identity.
    /// A child carved out of a group remains a distinct account with the same
    /// budget key. No other county or external account receives a reading.
    ///
    /// # Errors
    /// Refuses repeated principals, missing or unsupported Wayne groups, an
    /// inconsistent household kind, or counts that cannot describe the group.
    pub fn counts(
        &self,
        opening: &NationalOpening,
    ) -> Result<BTreeMap<FinalDemandPrincipalId, WayneNationCounts>, NationPolicyError> {
        self.bind(&opening.opening.households, &opening.household_keys)
    }

    fn bind(
        &self,
        households: &[EconomicHouseholdSeed],
        keys: &BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    ) -> Result<BTreeMap<FinalDemandPrincipalId, WayneNationCounts>, NationPolicyError> {
        let mut counts = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut groups = BTreeSet::new();
        for household in households {
            let principal = household.principal_id;
            if !seen.insert(principal) {
                return Err(NationPolicyError::Principal);
            }
            if household.location != self.location {
                continue;
            }
            let group = *keys.get(&principal).ok_or(NationPolicyError::Principal)?;
            let shares = *self.groups.get(&group).ok_or(NationPolicyError::Budget)?;
            if group.collective() != (household.kind == HouseholdKind::CollectiveResidence)
                || !household
                    .kind
                    .admits_counts(household.persons, household.households)
            {
                return Err(NationPolicyError::Population);
            }
            let value = WayneNationCounts::opening(household.persons, Some(shares))
                .map_err(NationPolicyError::Count)?
                .ok_or(NationPolicyError::Budget)?;
            counts.insert(principal, value);
            groups.insert(group);
        }
        if groups.len() != GROUPS.len() {
            return Err(NationPolicyError::Budget);
        }
        Ok(counts)
    }
}

#[path = "nations_living.rs"]
mod living;
pub use living::{WayneNationGroup, WayneNationLedger};

#[cfg(test)]
#[path = "nations_replay.rs"]
mod replay;

#[cfg(test)]
#[path = "nations_tests.rs"]
mod tests;

#[path = "nations_records.rs"]
mod records;
pub use records::{WayneRecordEstimate, WayneRecordPolicy};
