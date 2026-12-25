//! Farmland (ADR440): who holds each place's land, how hard it was worked, and what worn soil costs a harvest.
//!
//! Each place with farmland has a `LAND` node: a state, the Caribbean dependencies, or a region abroad. One
//! `HOLDING` hyperedge joins it to the farms that hold it, each with its acres. After each close the engine writes
//! what those farms made and what of it left for the other side of the border. A rule before the material period
//! says what that did to the soil, and sets `land/hours-factor`: the hours a batch takes on this soil against the
//! opening's. The period's own work stands on the ground it was planned on; every plan after it reads the new one.
//!
//! Members of the player's organization can tend common land there (ADR441). The engine writes the hours they gave in
//! the last period; the same rule says what soil those hours put back and what food they grew; and the close hands
//! that food to the households of the organization's county.
//!
//! Where a state's well water is published, its land holds that too (ADR511): the same rule draws it down by how hard
//! the farms worked, and the harvest it carried takes more hours.
//!
//! The engine decides nothing here. It measures, and it holds each farm to the hours that a rule set
//! (`content/scenarios/national/soil.bsl`).
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::EffectExecutor;
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::economic_location::{EconomicLocation, UsDependency};
use babylon_material_circuit::technique::FACTOR_ONE_PPB;
use babylon_material_circuit::{
    CommonHarvestOrder, MaterialCatalog, MaterialCircuitTransition, ProcessGround, SiteId,
    MAX_HOURS_FACTOR_PPB,
};
use std::collections::BTreeMap;

/// The native composition's governed rule identity: what the farms of each place made.
pub const EVIDENCE_RULE: &str = "metabolism/worked";
/// The node type of one place's farmland.
pub const LAND: &str = "LAND";
/// The hyperedge type of a holding: one thing in one place and everyone who holds a part of it.
pub const HOLDING: &str = "HOLDING";
/// A holder's acres of the land.
pub const ACRES_HELD: &str = "holding/acres";
/// The land's code: a state's FIPS code, [`CARIBBEAN`], or [`ABROAD`] and a region's code.
pub const CODE: &str = "land/code";
/// The land's cropland in acres.
pub const ACRES: &str = "land/acres";
/// The batches its farms were planned to make a period as the game opened.
pub const OPEN_BATCHES: &str = "land/open-batches";
/// How fast the opening's use wears the soil against how fast soil forms, in millionths.
pub const OPEN_WEAR: &str = "land/open-wear";
/// The soil that forms on an acre in a year, in pounds.
pub const FORMED_POUNDS: &str = "land/formed-pounds";
/// The part of a batch's hours that is farm work, in basis points.
pub const FARM_SHARE_BPS: &str = "land/farm-share-bps";
/// The soil that forms in a period, in billionths of the opening's.
pub const PACE: &str = "land/pace";
/// The part of the harvest that is lost with the whole of the soil, in basis points.
pub const YIELD_LOSS_BPS: &str = "land/yield-loss-bps";
/// The soil against the opening's, in parts per billion.
pub const SOIL: &str = "land/soil";
/// The water left in the wells under the farms against the opening's, in parts per billion (ADR511).
pub const WELLS: &str = "land/wells";
/// The part of the harvest that is lost with all of that water, in basis points: zero where no stock is published.
pub const WELLS_LOSS_BPS: &str = "land/wells-loss-bps";
/// What the opening's farming pumps in a period, in billionths of the opening's water.
pub const WELLS_PUMPED: &str = "land/wells-pumped";
/// The water that comes back in a period, in billionths of the opening's.
pub const WELLS_REFILL: &str = "land/wells-refill";
/// The hours a batch takes on this soil against the opening's, in parts per billion.
pub const HOURS_FACTOR: &str = "land/hours-factor";
/// The tons of soil lost in the last period.
pub const TONS_LOST: &str = "land/tons-lost";
/// Those of them lost for food that left across the border.
pub const TONS_LOST_FOR_OTHERS: &str = "land/tons-lost-for-others";
/// The batches the land's farms made in the last closed period.
pub const BATCHES: &str = "land/batches";
/// The units they made in it.
pub const MADE: &str = "land/made";
/// The units they sent across the country's border in it.
pub const SENT_ABROAD: &str = "land/sent-abroad";
/// The hours of work the land's farms were planned to take a period as the game opened.
pub const OPEN_HOURS: &str = "land/open-hours";
/// The food an hour of work by hand grows on the opening's soil, in millionths of a unit.
pub const HAND_YIELD: &str = "land/hand-yield";
/// The hours the organization's members gave to common land there in the last closed period.
pub const COMMON_HOURS: &str = "land/common-hours";
/// The units of food those hours grew.
pub const COMMON_FOOD: &str = "land/common-food";
/// The tons of soil they put back.
pub const TONS_KEPT: &str = "land/tons-kept";
/// The acres whose wear they undid: the land's part that the opening's farm work would have taken as many hours on.
pub const ACRES_KEPT: &str = "land/acres-kept";
/// The fields that only the engine writes.
pub const ENGINE_FIELDS: [&str; 4] = [BATCHES, MADE, SENT_ABROAD, COMMON_HOURS];

/// The code of the land of Puerto Rico and the Virgin Islands, which the soil survey counts as one: Puerto Rico's.
pub const CARIBBEAN: u64 = 72;
/// The codes of regions abroad stand above this one.
pub const ABROAD: u64 = 100;

/// The code of the land a place stands on, if any land there has one. A dependency in the Pacific has none.
#[must_use]
pub fn land_code(location: EconomicLocation) -> Option<u64> {
    match location {
        EconomicLocation::County(county) => {
            let digits = county
                .geoid()
                .state_fips()
                .map(|digit| u64::from(digit - b'0'));
            Some(digits[0] * 10 + digits[1])
        }
        EconomicLocation::Foreign(region) => Some(ABROAD + region as u64),
        EconomicLocation::Dependency(dependency) => matches!(
            dependency,
            UsDependency::PuertoRico | UsDependency::VirginIslands
        )
        .then_some(CARIBBEAN),
    }
}

/// The land's stable node.
#[must_use]
pub fn land_key(scope: &str, code: u64) -> StableElementKey {
    StableElementKey::Node {
        scenario: scope.to_owned(),
        local_name: format!("land-{code}"),
    }
}

/// A land whose node, holders or measures failed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FarmlandError {
    /// A land's node or one of its fields.
    Land(MaterialStaffingError),
    /// A holding with no land, with two, or with a holder that is no workplace of the composition.
    Holding(HyperedgeId),
    /// A workplace that holds land in two places.
    TwoLands(SiteId),
    /// An hours factor of zero or past the engine's bound.
    HoursFactor(NodeId),
    /// What the farms of a land made does not fit its integer.
    Measure,
    Audit(ContractError),
}

/// Each place's land as the period opens, and the ground its rule set for every process on it.
#[derive(Default)]
pub(crate) struct Farmland {
    /// The lands in the graph's order.
    lands: Vec<NodeId>,
    /// The land each farm stands on, by its place in `lands`.
    farms: BTreeMap<SiteId, usize>,
    grounds: Vec<ProcessGround>,
    /// Each land's code, in the order of `lands`.
    codes: Vec<u64>,
    /// What common land there grew and the hours that grew it, in the same order.
    common: Vec<(u64, u64)>,
}

impl Farmland {
    /// The ground each farm works from the next plan on; `None` where the world has no land.
    pub(crate) fn grounds(&self) -> Option<&[ProcessGround]> {
        (!self.lands.is_empty()).then_some(&self.grounds)
    }

    /// The place of a county's land in `lands`.
    fn land_of(&self, county: EconomicLocation) -> Option<usize> {
        let code = land_code(county)?;
        self.codes.iter().position(|land| *land == code)
    }

    /// The food common land grew this period, for the households of the organization's `county`; none where its land
    /// grew none.
    pub(crate) fn common_harvest(
        &self,
        catalog: &MaterialCatalog,
        county: EconomicLocation,
    ) -> Option<CommonHarvestOrder> {
        let land = self.land_of(county)?;
        let (quantity, hours) = self.common[land];
        let farms = &self.farms;
        let food = catalog
            .process_outputs
            .iter()
            .find(|row| farms.get(&row.site_id) == Some(&land))?;
        (quantity > 0).then_some(CommonHarvestOrder {
            location: county,
            good_id: food.good_id,
            unit_id: food.unit_id,
            quantity,
            hours,
        })
    }
}

/// Read who holds each land, and the hours that the period's rules set for its farms.
pub(crate) fn read(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    catalog: &MaterialCatalog,
) -> Result<Farmland, FarmlandError> {
    let fail = |error| FarmlandError::Land(error);
    let mut read = Farmland::default();
    let holdings = graph.hyperedges(HOLDING);
    if holdings.is_empty() {
        return Ok(read);
    }
    let sites: BTreeMap<_, _> = composition
        .bindings()
        .iter()
        .map(|row| (row.subject(), row.pool().site_id()))
        .collect();
    let mut factors = Vec::with_capacity(holdings.len());
    for holding in holdings {
        let members = graph
            .members_of(holding)
            .map_err(|error| fail(MaterialStaffingError::Graph(error)))?;
        let mut land = None;
        for node in members {
            let kind = graph
                .node_type_of(node)
                .map_err(|error| fail(MaterialStaffingError::Graph(error)))?;
            if kind == LAND {
                if land.replace(node).is_some() {
                    return Err(FarmlandError::Holding(holding));
                }
                continue;
            }
            let key = context
                .resolver
                .node_key(node)
                .map_err(|error| fail(error.into()))?;
            let site = *sites.get(key).ok_or(FarmlandError::Holding(holding))?;
            if read.farms.insert(site, read.lands.len()).is_some() {
                return Err(FarmlandError::TwoLands(site));
            }
        }
        let land = land.ok_or(FarmlandError::Holding(holding))?;
        let factor =
            material_staffing::read_stock(graph, land, HOURS_FACTOR, &context).map_err(fail)?;
        if !(1..=MAX_HOURS_FACTOR_PPB).contains(&factor) {
            return Err(FarmlandError::HoursFactor(land));
        }
        let stock =
            |field| material_staffing::read_stock(graph, land, field, &context).map_err(fail);
        read.codes.push(stock(CODE)?);
        read.common
            .push((stock(COMMON_FOOD)?, stock(COMMON_HOURS)?));
        read.lands.push(land);
        factors.push(factor);
    }
    let farms = &read.farms;
    let grounds: BTreeMap<_, _> = catalog
        .process_outputs
        .iter()
        .filter_map(|row| Some((row.process_id, factors[*farms.get(&row.site_id)?])))
        .filter(|(_, factor)| *factor != FACTOR_ONE_PPB)
        .collect();
    read.grounds = grounds
        .into_iter()
        .map(|(process_id, hours_factor_ppb)| ProcessGround {
            process_id,
            hours_factor_ppb,
        })
        .collect();
    Ok(read)
}

/// What the farms of one land made in a closed period.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Harvest {
    batches: u64,
    made: u64,
    sent_abroad: u64,
    common_hours: u64,
}

impl Harvest {
    /// Read each land's harvest from a closed period's receipts, in the order of `farmland`. `tended` is the hours the
    /// organization's members gave to common land in its county, where they gave any.
    pub(crate) fn read(
        farmland: &Farmland,
        composition: &StaffingComposition,
        catalog: &MaterialCatalog,
        transition: &MaterialCircuitTransition,
        period: u64,
        tended: Option<(EconomicLocation, u64)>,
    ) -> Result<Vec<Self>, FarmlandError> {
        let mut harvests = vec![Self::default(); farmland.lands.len()];
        if harvests.is_empty() {
            return Ok(harvests);
        }
        if let Some((county, hours)) = tended {
            if let Some(land) = farmland.land_of(county) {
                harvests[land].common_hours = hours;
            }
        }
        let add = |total: &mut u64, amount: Option<u64>| {
            *total = amount
                .and_then(|amount| total.checked_add(amount))
                .ok_or(FarmlandError::Measure)?;
            Ok::<_, FarmlandError>(())
        };
        for row in &transition.production {
            let Some(land) = farmland.farms.get(&row.site_id) else {
                continue;
            };
            let harvest = &mut harvests[*land];
            add(&mut harvest.batches, Some(row.produced_batches))?;
            for output in &catalog.process_outputs {
                if output.process_id == row.process_id {
                    let units = row.produced_batches.checked_mul(output.quantity_per_batch);
                    add(&mut harvest.made, units)?;
                }
            }
        }
        let abroad: BTreeMap<_, _> = composition
            .bindings()
            .iter()
            .filter_map(|row| {
                let home = row.members().first()?.member().residence();
                let abroad = matches!(home, EconomicLocation::Foreign(_));
                Some((row.pool().site_id(), abroad))
            })
            .collect();
        for lot in &transition.state.freight {
            if lot.dispatch_period != period {
                continue;
            }
            let Some(land) = farmland.farms.get(&lot.source_site_id) else {
                continue;
            };
            let ends = (
                abroad.get(&lot.source_site_id),
                abroad.get(&lot.destination_site_id),
            );
            if matches!(ends, (Some(from), Some(to)) if from != to) {
                add(&mut harvests[*land].sent_abroad, Some(lot.quantity))?;
            }
        }
        Ok(harvests)
    }
}

/// Write what the farms of each land made, through the observed executor that BSL uses.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    farmland: &Farmland,
    harvests: &[Harvest],
) -> Result<Vec<AuditReceipt>, FarmlandError> {
    if farmland.lands.is_empty() {
        return Ok(Vec::new());
    }
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for (land, harvest) in farmland.lands.iter().zip(harvests) {
            for (field, value) in [
                (BATCHES, harvest.batches),
                (MADE, harvest.made),
                (SENT_ABROAD, harvest.sent_abroad),
                (COMMON_HOURS, harvest.common_hours),
            ] {
                let write = material_staffing::typed_write(*land, field, value)
                    .map_err(FarmlandError::Land)?;
                executor
                    .apply_pending_write(&write, graph)
                    .map_err(|error| FarmlandError::Land(error.into()))?;
            }
        }
    }
    let contract = RuleContract {
        rule_id: EVIDENCE_RULE.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(FarmlandError::Audit)
}
