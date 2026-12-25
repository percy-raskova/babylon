//! A county's street economy at the opening (ADR490): its figures from the captured `[street]` table, the household
//! groups that live there, the one that runs the trade and the households abroad that supply it. Nothing is on the
//! street yet: the rules read the first period before anyone turns to it.

use super::policy::GameStreetPolicy;
use super::NationalOpeningError;
use crate::economic_catalog::EconomicOpening;
use crate::national_household_allocation::HouseholdBudgetKey;
use babylon_bsl::scenario_seed::{HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_tick::street::{
    COUNTY, EVIDENCE, FIGURES, GOES_SHORT, GROUP_AWAY, GROUP_HOURS, GROUP_MONEY, GROUP_RECORD,
    GROUP_RECORD_BPS, HOURS, HOURS_KNOWN, HOUR_PAY, LIVES, MONEY, PART, RUNS, SPENDING, STREET,
    SUPPLIES, TRADE,
};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, NationalOpeningError>;

/// A county's street economy as the game opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreetOpening {
    pub county_fips: u64,
    /// The figures, in the order of `FIGURES`.
    pub figures: [u64; FIGURES.len()],
    /// The hours that go with the arrests the county's jail opens with.
    pub hours_known: u64,
    pub hour_pay: Currency,
    /// The county's household groups, each with its part in the trade and the part of its adults, in basis points, who
    /// have a felony record (ADR495).
    pub groups: Vec<(FinalDemandPrincipalId, u64, u64)>,
    pub supplier: FinalDemandPrincipalId,
}

/// The county's street economy.
///
/// # Errors
/// `Policy` for a table whose runners are no group of the county, or whose supplier is no one household account.
pub(super) fn wire(
    opening: &EconomicOpening,
    keys: &BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    policy: &GameStreetPolicy,
) -> Result<StreetOpening> {
    let location = EconomicLocation::domestic_county(policy.county)
        .map_err(|_| NationalOpeningError::Policy)?;
    let mut groups = Vec::new();
    // The game's own few households, carved out of a group for the organization's members, are no group of the county.
    for household in opening.households.iter().filter(|row| {
        row.location == location
            && matches!(&row.subject, StableElementKey::Node { local_name, .. } if local_name.starts_with("household-"))
    }) {
        let label = keys
            .get(&household.principal_id)
            .ok_or(NationalOpeningError::Policy)?
            .label();
        let record = *policy
            .record_bps
            .get(label)
            .ok_or(NationalOpeningError::Policy)?;
        let part = if label == policy.runners { RUNS } else { LIVES };
        groups.push((household.principal_id, part, record));
    }
    let suppliers: Vec<_> = opening
        .households
        .iter()
        .filter(|row| row.location == policy.supplier)
        .map(|row| row.principal_id)
        .collect();
    let [supplier] = suppliers[..] else {
        return Err(NationalOpeningError::Policy);
    };
    if groups.iter().filter(|(_, part, _)| *part == RUNS).count() != 1 {
        return Err(NationalOpeningError::Policy);
    }
    Ok(StreetOpening {
        county_fips: policy
            .county
            .as_str()
            .parse()
            .map_err(|_| NationalOpeningError::Identity)?,
        figures: policy.figures,
        hours_known: policy.hours_known,
        hour_pay: policy.hour_pay,
        groups,
        supplier,
    })
}

fn integer(field: &str, value: u64) -> Result<SeedAttribute> {
    Ok(SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Integer(
            i64::try_from(value).map_err(|_| NationalOpeningError::Arithmetic)?,
        ),
    })
}

fn nothing(field: &str) -> SeedAttribute {
    SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Integer(0),
    }
}

fn no_money(field: &str) -> SeedAttribute {
    SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Currency(Currency::from_micro_units(0)),
    }
}

impl StreetOpening {
    /// What the node of a household group of the county carries: what the rules read and decide, all of it nothing yet.
    pub(crate) fn household(&self, principal: FinalDemandPrincipalId) -> Vec<SeedAttribute> {
        if !self.groups.iter().any(|(group, ..)| *group == principal) {
            return Vec::new();
        }
        let fields = EVIDENCE.into_iter().chain([GOES_SHORT, SPENDING]);
        fields.map(nothing).collect()
    }

    /// The place's node, every field written whole.
    ///
    /// # Errors
    /// `Arithmetic` for a figure past its range.
    pub(crate) fn node(&self) -> Result<NodeSeed> {
        let mut attributes = vec![
            integer(COUNTY, self.county_fips)?,
            integer(HOURS_KNOWN, self.hours_known)?,
            nothing(HOURS),
        ];
        for (field, value) in FIGURES.into_iter().zip(self.figures) {
            attributes.push(integer(field, value)?);
        }
        attributes.push(SeedAttribute {
            field: HOUR_PAY.to_owned(),
            value: SeedValue::Currency(self.hour_pay),
        });
        attributes.extend(MONEY.into_iter().map(no_money));
        Ok(NodeSeed {
            local_name: self.name(),
            node_type: STREET.to_owned(),
            attributes,
        })
    }

    /// The place joined to everyone with a part in the trade. `home` names a household group's node.
    ///
    /// # Errors
    /// `Identity` for a group without a node.
    pub(crate) fn hyperedge(
        &self,
        home: impl Fn(FinalDemandPrincipalId) -> Option<String>,
    ) -> Result<HyperedgeSeed> {
        let mut members = vec![MemberSeed::bare(&self.name())];
        for (principal, part, record) in
            self.groups
                .iter()
                .copied()
                .chain([(self.supplier, SUPPLIES, 0)])
        {
            let mut attributes = vec![
                integer(PART, part)?,
                nothing(GROUP_HOURS),
                nothing(GROUP_AWAY),
                nothing(GROUP_RECORD),
                integer(GROUP_RECORD_BPS, record)?,
            ];
            attributes.extend(GROUP_MONEY.into_iter().map(no_money));
            members.push(MemberSeed {
                local_name: home(principal).ok_or(NationalOpeningError::Identity)?,
                attributes,
            });
        }
        Ok(HyperedgeSeed {
            local_name: format!("street-trade-{}", self.county_fips),
            hyperedge_type: TRADE.to_owned(),
            members,
            attributes: vec![],
        })
    }

    fn name(&self) -> String {
        format!("street-{}", self.county_fips)
    }
}
