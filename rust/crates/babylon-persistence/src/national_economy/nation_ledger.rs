//! A second count of Wayne's nations, for the tests alone (ADR480 N1 to N3).
//! It reads the game's own `[nations]` table and follows the people by a path of its own, so that what the live graph
//! holds can be checked against a ledger that shares none of its code.

use crate::economic_catalog::EconomicHouseholdSeed;
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{FinalDemandPrincipalId, HouseholdKind};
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
                settler: share("settler")?,
                black: share("black")?,
                chicano: share("chicano")?,
                indigenous: share("indigenous")?,
                arab: share("arab")?,
                migrants: share("migrants")?,
                migrants_also_black: rows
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

    /// Read each principal's own share from its captured budget identity. A child carved out of a group remains a
    /// distinct account with the same budget key. No other county or external account receives a reading. Refuses
    /// repeated principals, missing or unsupported Wayne groups, an inconsistent household kind, and counts that cannot
    /// describe the group.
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

/// The `[nations]` table the game opens with. How employers treat each nation (ADR482), the
/// settlers' militia (ADR481) the county's contracts with a council of owners (ADR484) and who owns a home (ADR436) say nothing of who belongs to
/// it, so those keys are left out.
fn game_table() -> WayneNationPolicy {
    const BESIDE: [&str; 10] = [
        "council",
        "militia",
        "called_bps",
        "called_with_record_bps",
        "let_go_bps",
        "looking_bps",
        "record_bps",
        "work_source",
        "owns_bps",
        "homes_source",
    ];
    let mut game: toml::Table = toml::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../content/scenarios/national-rebuilt/game.toml"
    )))
    .expect("the game's defines");
    let mut nations = game.remove("nations").expect("the game's nations");
    let table = nations.as_table_mut().expect("a table");
    table.retain(|key, _| !BESIDE.contains(&key));
    let rows = table.get_mut("nation").and_then(toml::Value::as_array_mut);
    for row in rows.expect("its rows") {
        let row = row.as_table_mut().expect("a row");
        row.retain(|key, _| !BESIDE.contains(&key));
    }
    nations.try_into().expect("a table the ledger admits")
}

mod living;
mod membership;
mod replay;
mod tests;
use living::WayneNationLedger;
use membership::{NationCountError, WayneNationCounts, WayneNationShares};
