//! Immutable resident-to-workplace joins; mutable people live only in the graph.
use super::MaterialStaffingError;
use babylon_graph::stable_element::StableElementKey;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::{
    StaffingError, StaffingMemberBinding, StaffingPlace, StaffingPoolBinding,
    MAX_MATERIAL_CIRCUIT_ROWS, MAX_STAFFING_MEMBERS,
};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaffingMemberNodeBinding {
    subject: StableElementKey,
    member: StaffingMemberBinding,
}
impl StaffingMemberNodeBinding {
    /// Bind one graph member to its immutable resident account.
    /// # Errors
    /// Refuses non-node keys or inexact population controls.
    pub fn try_new(
        subject: StableElementKey,
        member: StaffingMemberBinding,
    ) -> Result<Self, MaterialStaffingError> {
        admit_key(&subject)?;
        super::exact_real(member.labor_force())?;
        Ok(Self { subject, member })
    }
    #[must_use]
    pub const fn subject(&self) -> &StableElementKey {
        &self.subject
    }
    #[must_use]
    pub const fn member(&self) -> &StaffingMemberBinding {
        &self.member
    }
}

/// One `BUSINESS` workplace owns memory; its resident `SOCIAL_CLASS` members own E/R.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaffingNodeBinding {
    subject: StableElementKey,
    pool: StaffingPoolBinding,
    members: Vec<StaffingMemberNodeBinding>,
}
impl StaffingNodeBinding {
    /// Capture a complete conserved member partition.
    /// # Errors
    /// Refuses malformed/duplicate members, row bounds or inconsistent force.
    pub fn try_new(
        subject: StableElementKey,
        pool: StaffingPoolBinding,
        mut members: Vec<StaffingMemberNodeBinding>,
    ) -> Result<Self, MaterialStaffingError> {
        admit_key(&subject)?;
        super::exact_real(pool.labor_force())?;
        if (members.is_empty() && pool.labor_force() != 0) || members.len() > MAX_STAFFING_MEMBERS {
            return Err(StaffingError::RowLimit.into());
        }
        members.sort_unstable_by_key(|m| m.member.member_id());
        if members
            .windows(2)
            .any(|p| p[0].member.member_id() == p[1].member.member_id())
        {
            return Err(StaffingError::DuplicateMember.into());
        }
        let force = members.iter().try_fold(0_u64, |n, m| {
            n.checked_add(m.member.labor_force())
                .ok_or(StaffingError::Arithmetic)
        })?;
        if force != pool.labor_force() {
            return Err(StaffingError::PopulationInvariant.into());
        }
        Ok(Self {
            subject,
            pool,
            members,
        })
    }
    #[must_use]
    pub const fn subject(&self) -> &StableElementKey {
        &self.subject
    }
    #[must_use]
    pub const fn pool(&self) -> &StaffingPoolBinding {
        &self.pool
    }
    #[must_use]
    pub fn members(&self) -> &[StaffingMemberNodeBinding] {
        &self.members
    }
}
fn admit_key(subject: &StableElementKey) -> Result<(), MaterialStaffingError> {
    if !matches!(subject, StableElementKey::Node { .. }) {
        return Err(MaterialStaffingError::NodeBinding);
    }
    subject.canonical_bytes()?;
    Ok(())
}

/// One resident household account and the `HOUSEHOLD` node that stands for it in the graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseholdNodeBinding {
    principal: FinalDemandPrincipalId,
    subject: StableElementKey,
}
impl HouseholdNodeBinding {
    /// Bind one household account to its graph node.
    /// # Errors
    /// Refuses a key that is not a node key.
    pub fn try_new(
        principal: FinalDemandPrincipalId,
        subject: StableElementKey,
    ) -> Result<Self, MaterialStaffingError> {
        admit_key(&subject)?;
        Ok(Self { principal, subject })
    }
    #[must_use]
    pub const fn principal(&self) -> FinalDemandPrincipalId {
        self.principal
    }
    #[must_use]
    pub const fn subject(&self) -> &StableElementKey {
        &self.subject
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaffingComposition {
    bindings: Vec<StaffingNodeBinding>,
    households: Vec<HouseholdNodeBinding>,
    /// The places whose pools' people look for work at one another; empty unless the catalog seeks in place.
    places: Vec<StaffingPlace>,
}
impl StaffingComposition {
    /// One workplace memory, one owner for each member, and one unit per site.
    /// # Errors
    /// Refuses empty, excessive or overlapping ownership.
    pub fn try_new(mut bindings: Vec<StaffingNodeBinding>) -> Result<Self, MaterialStaffingError> {
        if bindings.is_empty() {
            return Err(MaterialStaffingError::EmptyBindings);
        }
        if bindings.len() > MAX_MATERIAL_CIRCUIT_ROWS {
            return Err(StaffingError::RowLimit.into());
        }
        bindings.sort_unstable_by_key(|b| b.pool.pool_id());
        let mut nodes = BTreeSet::new();
        let mut pools = BTreeSet::new();
        let mut sites = BTreeSet::new();
        let mut members = BTreeSet::new();
        let mut work_sources = BTreeSet::new();
        for row in &bindings {
            if !nodes.insert(row.subject.canonical_bytes()?) {
                return Err(MaterialStaffingError::DuplicateNode);
            }
            if !pools.insert(row.pool.pool_id()) {
                return Err(StaffingError::DuplicatePool.into());
            }
            // One scalar workplace memory cannot represent two different labor units.
            if !sites.insert(row.pool.site_id()) {
                return Err(StaffingError::DuplicateSiteUnit.into());
            }
            for member in &row.members {
                if !nodes.insert(member.subject.canonical_bytes()?) {
                    return Err(MaterialStaffingError::DuplicateNode);
                }
                if !members.insert(member.member.member_id()) {
                    return Err(StaffingError::DuplicateMember.into());
                }
            }
            for source in row.pool.work_sources() {
                if !work_sources.insert(*source) {
                    return Err(StaffingError::DuplicateWorkSource.into());
                }
            }
            if members.len() > MAX_STAFFING_MEMBERS
                || work_sources.len() > babylon_material_circuit::MAX_STAFFING_WORK_SOURCES
            {
                return Err(StaffingError::RowLimit.into());
            }
        }
        Ok(Self {
            bindings,
            households: vec![],
            places: vec![],
        })
    }
    /// Name the places of a world whose people look for work in their place (PER-371).
    ///
    /// The engine reads a pool's members in member order, which is the order of a binding's members, so the
    /// composition needs no order of its own.
    /// # Errors
    /// Refuses a pool in no place or in two, and a place's pool the composition does not hold.
    pub fn with_places(
        mut self,
        places: Vec<StaffingPlace>,
    ) -> Result<Self, MaterialStaffingError> {
        let mut in_a_place = BTreeSet::new();
        for pool in places.iter().flat_map(|place| &place.pools) {
            if !in_a_place.insert(*pool) {
                return Err(StaffingError::DuplicatePool.into());
            }
        }
        if in_a_place.len() != self.bindings.len()
            || self
                .bindings
                .iter()
                .any(|row| !in_a_place.contains(&row.pool.pool_id()))
        {
            return Err(StaffingError::PopulationInvariant.into());
        }
        self.places = places;
        Ok(self)
    }
    /// The places, in the order given; empty unless the composition was given them.
    #[must_use]
    pub fn places(&self) -> &[StaffingPlace] {
        &self.places
    }
    /// Whether the composition staffs by place.
    #[must_use]
    pub fn seeks_in_place(&self) -> bool {
        !self.places.is_empty()
    }
    /// Name the graph node of each resident household, in principal order.
    ///
    /// Staffing never reads these; the class reading of ADR342 places receipts on them.
    /// # Errors
    /// Refuses a principal or a node named twice.
    pub fn with_households(
        mut self,
        mut households: Vec<HouseholdNodeBinding>,
    ) -> Result<Self, MaterialStaffingError> {
        households.sort_unstable_by_key(|row| row.principal);
        let mut nodes = BTreeSet::new();
        for (index, row) in households.iter().enumerate() {
            if index > 0 && households[index - 1].principal == row.principal {
                return Err(MaterialStaffingError::DuplicateNode);
            }
            if !nodes.insert(row.subject.canonical_bytes()?) {
                return Err(MaterialStaffingError::DuplicateNode);
            }
        }
        self.households = households;
        Ok(self)
    }
    /// Admit a deliberately unstaffed inventory boundary.
    /// # Errors
    /// Refuses any labor-consuming material activity or budget.
    pub fn inventory_only(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Self, MaterialStaffingError> {
        if !catalog.process_outputs.is_empty()
            || !catalog.input_coefficients.is_empty()
            || !catalog.labor_coefficients.is_empty()
            || !state.capacities.is_empty()
            || !state.production_commitments.is_empty()
            || !state.labor.is_empty()
            || !catalog.merchants.is_empty()
            || !catalog.handling_coefficients.is_empty()
            || catalog.maintenance_binding.is_some()
            || state.maintenance_service.is_some()
        {
            return Err(MaterialStaffingError::InventoryHasLabor);
        }
        Ok(Self {
            bindings: vec![],
            households: vec![],
            places: vec![],
        })
    }
    #[must_use]
    pub fn bindings(&self) -> &[StaffingNodeBinding] {
        &self.bindings
    }
    /// The household nodes, in principal order; empty unless the opening named them.
    #[must_use]
    pub fn households(&self) -> &[HouseholdNodeBinding] {
        &self.households
    }
}
