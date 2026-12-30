//! Indexed graph stocks and receipt joins; no staffing policy is recomputed here.
use std::collections::BTreeMap;

use babylon_bsl::types::{BslType, EnumRegistry, FieldDecl, FieldKind};

use babylon_graph::stable_element::StableElementKey;

use babylon_material_circuit::{
    CircuitAccounting, EmploymentTerms, LaborCompensation, ResidentWorkforceAttrition,
    StaffingMemberBinding, StaffingMemberId, StaffingMemberReceipt,
};
use babylon_tick::material_staffing::{
    StaffingMemberNodeBinding, StaffingNodeBinding, EMPLOYED_POPULATION, PREVIOUS_UNRETAINED_HOURS,
    RESERVE_POPULATION,
};
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister, PlaceMoves};

use super::{ProductionProjectionError, Result, Stocks};
use crate::graph_keyframe::GraphNodeView;
use crate::michigan_economy;
use crate::production_observation::{
    CompletedProductionStaffingMember, ProductionLaborCompensation,
    ProductionStaffingMemberAccount, ProductionStaffingSubject,
};
use babylon_bsl::identity_codec;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::FinalDemandPrincipalId;

pub(super) struct StaffingGraph<'a> {
    scope: &'a str,
    kinds: BTreeMap<&'a str, &'a str>,
    values: BTreeMap<(&'a str, &'a str), u64>,
    /// Whether people look for work in their place: a member or a pool then holds the persons its node
    /// holds, which moves may raise above the force the catalog opened it with.
    seeks_in_place: bool,
}
impl<'a> StaffingGraph<'a> {
    /// The graph of a world whose people may move between the pools of their place.
    pub(super) fn seeking_in_place(mut self, seeks: bool) -> Self {
        self.seeks_in_place = seeks;
        self
    }
    /// The graph's node rows. Where the view holds the Currency node rows, none may carry a
    /// staffing stock; a view of node rows alone holds none.
    pub(super) fn new(graph: GraphNodeView<'a>) -> Result<Self> {
        let kinds: BTreeMap<_, _> = graph
            .nodes
            .iter()
            .map(|(name, kind)| (name.as_str(), kind.as_str()))
            .collect();
        if kinds.len() != graph.nodes.len() {
            return Err(ProductionProjectionError::State);
        }
        let owned = |field: &str| {
            [
                EMPLOYED_POPULATION,
                RESERVE_POPULATION,
                PREVIOUS_UNRETAINED_HOURS,
            ]
            .contains(&field)
        };
        if graph
            .node_currency
            .is_some_and(|rows| rows.iter().any(|(_, field, _)| owned(field)))
        {
            return Err(ProductionProjectionError::State);
        }
        let mut values = BTreeMap::new();
        for (name, field, bits) in graph.node_f64.iter().filter(|(_, field, _)| owned(field)) {
            let value = identity_codec::project_stored_field_value(
                &FieldDecl {
                    ty: BslType::Int,
                    kind: FieldKind::Extensive,
                },
                Some(*bits),
                None,
                &EnumRegistry::default(),
            )
            .map_err(|_| ProductionProjectionError::State)?;
            if values
                .insert((name.as_str(), field.as_str()), super::integer(&value)?)
                .is_some()
            {
                return Err(ProductionProjectionError::State);
            }
        }
        Ok(Self {
            scope: graph.scope,
            kinds,
            values,
            seeks_in_place: false,
        })
    }
    fn node(&self, key: &'a StableElementKey, kind: &str) -> Result<&'a str> {
        let StableElementKey::Node {
            scenario,
            local_name,
        } = key
        else {
            return Err(ProductionProjectionError::Content);
        };
        if scenario != self.scope || self.kinds.get(local_name.as_str()).copied() != Some(kind) {
            return Err(ProductionProjectionError::State);
        }
        Ok(local_name)
    }
    fn field(&self, name: &str, field: &str) -> Result<u64> {
        self.values
            .get(&(name, field))
            .copied()
            .ok_or(ProductionProjectionError::State)
    }
    fn member(&self, binding: &'a StaffingMemberNodeBinding) -> Result<(u64, u64)> {
        let name = self.node(binding.subject(), "SOCIAL_CLASS")?;
        let employed = self.field(name, EMPLOYED_POPULATION)?;
        let reserve = self.field(name, RESERVE_POPULATION)?;
        if employed
            .checked_add(reserve)
            .is_none_or(|count| !self.seeks_in_place && count > binding.member().labor_force())
        {
            return Err(ProductionProjectionError::State);
        }
        Ok((employed, reserve))
    }
    pub(super) fn stocks(&self, binding: &'a StaffingNodeBinding) -> Result<Stocks> {
        let name = self.node(binding.subject(), "BUSINESS")?;
        let mut stocks = Stocks {
            employed: 0,
            reserve: 0,
            previous: self.field(name, PREVIOUS_UNRETAINED_HOURS)?,
        };
        for member in binding.members() {
            let (employed, reserve) = self.member(member)?;
            stocks.employed = stocks
                .employed
                .checked_add(employed)
                .ok_or(ProductionProjectionError::Arithmetic)?;
            stocks.reserve = stocks
                .reserve
                .checked_add(reserve)
                .ok_or(ProductionProjectionError::Arithmetic)?;
        }
        if stocks
            .employed
            .checked_add(stocks.reserve)
            .is_none_or(|count| !self.seeks_in_place && count > binding.pool().labor_force())
        {
            return Err(ProductionProjectionError::State);
        }
        Ok(stocks)
    }
}

/// A member's or a pool's persons at work and looking for work as the staffing decision left them, and the
/// hours of those at work: the persons the graph closes with, less those who came from another pool and
/// plus those who left for one.
///
/// # Errors
/// `History` where more arrived than are at work; `Arithmetic` on overflow.
pub(super) fn decided_before_moves(
    (employed, reserve): (u64, u64),
    (arrived, left): (u64, u64),
    hours_per_person: u64,
) -> Result<(u64, u64, u64)> {
    let employed = employed
        .checked_sub(arrived)
        .ok_or(ProductionProjectionError::History)?;
    let reserve = reserve
        .checked_add(left)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    employed
        .checked_add(reserve)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    let hours = employed
        .checked_mul(hours_per_person)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    Ok((employed, reserve, hours))
}

pub(super) struct StaffingWitnesses<'a> {
    register: &'a MaterialWorldRegister,
    receipts: BTreeMap<StaffingMemberId, &'a StaffingMemberReceipt>,
    attrition: BTreeMap<StaffingMemberId, &'a ResidentWorkforceAttrition>,
    terms: Option<BTreeMap<StaffingMemberId, &'a EmploymentTerms>>,
    hours: BTreeMap<StaffingMemberId, u64>,
    residences: BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
    /// The persons the period moved between the pools of their place, after the staffing decision.
    moves: PlaceMoves,
}
impl<'a> StaffingWitnesses<'a> {
    pub(super) fn new(
        register: &'a MaterialWorldRegister,
        receipts: Option<&'a MaterialTickReceipts>,
    ) -> Result<Self> {
        let rows = receipts.map_or(&[][..], |r| r.staffing_members.as_slice());
        let receipt_map: BTreeMap<_, _> = rows.iter().map(|r| (r.member.member_id(), r)).collect();
        if receipt_map.len() != rows.len() {
            return Err(ProductionProjectionError::History);
        }
        let losses = receipts.map_or(&[][..], |r| r.resident_workforce_attrition.as_slice());
        let attrition: BTreeMap<_, _> = losses.iter().map(|r| (r.member_id, r)).collect();
        if attrition.len() != losses.len() {
            return Err(ProductionProjectionError::History);
        }
        let moves = PlaceMoves::new(receipts.map_or(&[][..], |r| r.adjustments.as_slice()))
            .map_err(|_| ProductionProjectionError::Arithmetic)?;
        let (terms, hours) = match &register.state().accounting {
            CircuitAccounting::PhysicalControl => (None, BTreeMap::new()),
            CircuitAccounting::Monetary(economy) => {
                let terms: BTreeMap<_, _> = economy
                    .employment
                    .iter()
                    .map(|r| (r.member_id, r))
                    .collect();
                let rows: Vec<_> = economy
                    .member_labor
                    .iter()
                    .filter(|r| r.period == register.state().period)
                    .collect();
                let hours: BTreeMap<_, _> = rows
                    .iter()
                    .map(|r| (r.member_id, r.available_hours))
                    .collect();
                if terms.len() != economy.employment.len() || hours.len() != rows.len() {
                    return Err(ProductionProjectionError::State);
                }
                (Some(terms), hours)
            }
        };
        Ok(Self {
            register,
            receipts: receipt_map,
            attrition,
            terms,
            hours,
            moves,
            residences: register
                .state()
                .final_demand_principals
                .iter()
                .map(|r| (r.id, r.location))
                .collect(),
        })
    }
    pub(super) fn project_members(
        &mut self,
        pool: &'a StaffingNodeBinding,
        current: &StaffingGraph<'a>,
        prior: Option<&StaffingGraph<'a>>,
    ) -> Result<Vec<ProductionStaffingMemberAccount>> {
        pool.members()
            .iter()
            .map(|binding| self.project_member(pool, binding, current, prior))
            .collect()
    }
    fn has_lifecycle(&self, household: FinalDemandPrincipalId) -> bool {
        self.register.completed_tick() > 0
            && self
                .register
                .state()
                .household_lifecycle()
                .and_then(|life| life.position(household))
                .is_some()
    }

    /// The residents who left work, who left the reserve, and who came of age or came home from jail into it.
    fn population_removals(
        &mut self,
        pool: &StaffingNodeBinding,
        binding: &StaffingMemberNodeBinding,
        opening: (u64, u64),
    ) -> Result<(u64, u64, u64)> {
        let member = binding.member();
        let Some(loss) = self.attrition.remove(&member.member_id()) else {
            return Ok((0, 0, 0));
        };
        if !self.has_lifecycle(member.household_id())
            || loss.principal_id != member.household_id()
            || loss.pool_id != pool.pool().pool_id()
            || (loss.opening_employed, loss.opening_reserve) != opening
        {
            return Err(ProductionProjectionError::History);
        }
        loss.validate()
            .map_err(|_| ProductionProjectionError::History)?;
        Ok((
            loss.employed_removed,
            loss.reserve_removed,
            loss.reserve_returned,
        ))
    }

    fn project_member(
        &mut self,
        pool: &'a StaffingNodeBinding,
        binding: &'a StaffingMemberNodeBinding,
        current: &StaffingGraph<'a>,
        prior: Option<&StaffingGraph<'a>>,
    ) -> Result<ProductionStaffingMemberAccount> {
        let member = binding.member();
        let id = member.member_id();
        let (employed, reserve) = current.member(binding)?;
        let living = employed
            .checked_add(reserve)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        let seeks = current.seeks_in_place;
        let modeled = (seeks && self.register.completed_tick() > 0)
            || self.has_lifecycle(member.household_id());
        if !modeled && living != member.labor_force() {
            return Err(ProductionProjectionError::State);
        }
        let next_hours = employed
            .checked_mul(pool.pool().policy().hours_per_person())
            .ok_or(ProductionProjectionError::Arithmetic)?;
        let compensation = self.compensation(pool, binding, next_hours)?;
        let completed = prior
            .map(|prior| self.completed_member(pool, binding, prior, (employed, reserve), modeled))
            .transpose()?;
        let StableElementKey::Node {
            scenario,
            local_name,
        } = binding.subject()
        else {
            return Err(ProductionProjectionError::Content);
        };
        Ok(ProductionStaffingMemberAccount {
            member_id: michigan_economy::digest_hex(&id.as_bytes()),
            household_id: michigan_economy::digest_hex(&member.household_id().as_bytes()),
            residence: member.residence(),
            subject: ProductionStaffingSubject {
                scenario: scenario.clone(),
                local_name: local_name.clone(),
            },
            labor_force: living,
            employed,
            reserve,
            next_opening_hours: next_hours,
            compensation,
            completed,
        })
    }
    /// The member's completed period: its receipt, decided before any move, against the persons the graph
    /// opened and closed with.
    fn completed_member(
        &mut self,
        pool: &'a StaffingNodeBinding,
        binding: &'a StaffingMemberNodeBinding,
        prior: &StaffingGraph<'a>,
        (employed, reserve): (u64, u64),
        modeled: bool,
    ) -> Result<CompletedProductionStaffingMember> {
        let member = binding.member();
        let id = member.member_id();
        let seeks = prior.seeks_in_place;
        let (opening_employed, opening_reserve) = prior.member(binding)?;
        let original_total = opening_employed
            .checked_add(opening_reserve)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        if (!modeled || self.register.completed_tick() == 1)
            && original_total != member.labor_force()
        {
            return Err(ProductionProjectionError::State);
        }
        let (employed_removed, reserve_removed, reserve_returned) =
            self.population_removals(pool, binding, (opening_employed, opening_reserve))?;
        let staffed_employed = opening_employed
            .checked_sub(employed_removed)
            .ok_or(ProductionProjectionError::History)?;
        let staffed_reserve = opening_reserve
            .checked_sub(reserve_removed)
            .and_then(|n| n.checked_add(reserve_returned))
            .ok_or(ProductionProjectionError::History)?;
        let row = self
            .receipts
            .remove(&id)
            .ok_or(ProductionProjectionError::History)?;
        row.validate()
            .map_err(|_| ProductionProjectionError::History)?;
        // The receipt is the decision before any move; the graph holds the persons after the moves.
        let pool_id = pool.pool().pool_id();
        let (arrived, left) = (
            self.moves.arrived(pool_id, id),
            self.moves.left(pool_id, id),
        );
        let decided = decided_before_moves(
            (employed, reserve),
            (arrived, left),
            pool.pool().policy().hours_per_person(),
        )?;
        let expected = if seeks {
            StaffingMemberBinding::from_living_force(
                id,
                member.household_id(),
                member.residence(),
                decided.0 + decided.1,
            )
        } else {
            member
                .with_living_force(decided.0 + decided.1)
                .map_err(|_| ProductionProjectionError::History)?
        };
        if row.member != expected
            || row.pool_id != pool.pool().pool_id()
            || row.site_id != pool.pool().site_id()
            || row.unit_id != pool.pool().unit_id()
            || row.period != self.register.completed_tick()
            || row.hours_per_person != pool.pool().policy().hours_per_person()
            || (
                row.opening_employed,
                row.opening_reserve,
                row.closing_employed,
                row.closing_reserve,
                row.next_opening_hours,
            ) != (
                staffed_employed,
                staffed_reserve,
                decided.0,
                decided.1,
                decided.2,
            )
        {
            return Err(ProductionProjectionError::History);
        }
        Ok(CompletedProductionStaffingMember {
            period: row.period,
            opening_employed,
            opening_reserve,
            employed_removed,
            reserve_removed,
            reserve_returned,
            hires: row.hires,
            separations: row.separations,
            arrived,
            left,
        })
    }
    fn compensation(
        &mut self,
        pool: &StaffingNodeBinding,
        binding: &StaffingMemberNodeBinding,
        next_hours: u64,
    ) -> Result<Option<ProductionLaborCompensation>> {
        let Some(terms) = &mut self.terms else {
            return Ok(None);
        };
        let member = binding.member();
        let row = terms
            .remove(&member.member_id())
            .ok_or(ProductionProjectionError::State)?;
        if (row.site_id, row.unit_id, row.payee)
            != (
                pool.pool().site_id(),
                pool.pool().unit_id(),
                member.household_id(),
            )
            || self.residences.get(&member.household_id()) != Some(&member.residence())
            || self.hours.remove(&member.member_id()) != Some(next_hours)
        {
            return Err(ProductionProjectionError::State);
        }
        Ok(Some(match row.compensation {
            LaborCompensation::Wage(rate) => ProductionLaborCompensation::Wage {
                hourly_micro_units: rate.micro_units(),
            },
            LaborCompensation::WorkingOwner => ProductionLaborCompensation::WorkingOwner,
            LaborCompensation::UnpaidFamily => ProductionLaborCompensation::UnpaidFamily,
        }))
    }
    pub(super) fn finish(self) -> Result<()> {
        if !self.attrition.is_empty()
            || !self.receipts.is_empty()
            || !self.hours.is_empty()
            || self.terms.is_some_and(|r| !r.is_empty())
        {
            return Err(ProductionProjectionError::History);
        }
        Ok(())
    }
}
