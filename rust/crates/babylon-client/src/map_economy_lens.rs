//! Exact county readings from one already scoped, committed observation.
//! Goods with the same unit remain separate; this module performs no mechanics.

use std::collections::BTreeMap;

use babylon_kernel::economic_location::EconomicLocation;

use crate::map_soil;
use crate::workforce::StaffingIdentity;
use babylon_persistence::observer_reader::{ObserverCountyEconomy, ObserverEconomySnapshot};
use babylon_persistence::production_observation::ProductionSnapshot;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EconomyMetric {
    #[default]
    Employment,
    Payroll,
    WeeklyWage,
    Establishments,
}

impl EconomyMetric {
    pub const ALL: [Self; 4] = [
        Self::Employment,
        Self::Payroll,
        Self::WeeklyWage,
        Self::Establishments,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Employment => "Employment",
            Self::Payroll => "Annual payroll, 2024",
            Self::WeeklyWage => "Mean weekly wage, 2024",
            Self::Establishments => "Establishments",
        }
    }

    #[must_use]
    pub const fn unit(self) -> &'static str {
        match self {
            Self::Employment => "annual average jobs",
            Self::Payroll => "USD / year",
            Self::WeeklyWage => "USD / employee / week",
            Self::Establishments => "annual average establishments",
        }
    }

    #[must_use]
    pub const fn value(self, county: &ObserverCountyEconomy) -> Option<u64> {
        match self {
            Self::Employment => county.annual_avg_emplvl,
            Self::Payroll => county.total_annual_wages,
            Self::WeeklyWage => county.annual_avg_wkly_wage,
            Self::Establishments => county.annual_avg_estabs_count,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialLensKind {
    ProducedThisPeriod,
    OnHand,
    InboundInTransit,
}

impl MaterialLensKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ProducedThisPeriod => "Production this period",
            Self::OnHand => "Inventory on hand",
            Self::InboundInTransit => "Inbound in transit",
        }
    }
}

/// Material and unit identities are authoritative; neither display string is a key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MaterialGoodKey {
    pub good_id: String,
    pub unit_id: String,
}

impl MaterialGoodKey {
    fn matches(&self, good_id: &str, unit_id: &str) -> bool {
        self.good_id == good_id && self.unit_id == unit_id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialGoodChoice {
    pub key: MaterialGoodKey,
    pub label: String,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapLens {
    /// Settled monetary connections of the selected county.
    Money,
    /// Schematic relationships, without a numeric county encoding.
    Relationships,
    Workforce(WorkforceMetric),
    Qcew(EconomyMetric),
    Material {
        kind: MaterialLensKind,
        good: Option<MaterialGoodKey>,
    },
    /// Our organization's agitation readiness by H3 cell, without a county encoding.
    Readiness,
    /// The soil the farms of each county's state have lost (ADR440), from the organizer's page of the land.
    Soil,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkforceMetric {
    Employed,
    Reserve,
}

/// Whether the observation scope changed since the previous reconciliation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeTransition {
    /// The campaign or perspective changed; a selected material identity cannot cross the boundary.
    Changed,
    /// The same campaign and perspective still scope the observation.
    Unchanged,
}

/// The direction one material-good cycle advances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleDirection {
    /// Advance to the following good in retained order.
    Forward,
    /// Step back to the preceding good in retained order.
    Backward,
}
impl WorkforceMetric {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Employed => "Modeled employed",
            Self::Reserve => "Modeled reserve",
        }
    }
}
impl Default for MapLens {
    fn default() -> Self {
        Self::Workforce(WorkforceMetric::Employed)
    }
}

impl MapLens {
    /// The caller supplies only `ObserverFrame::for_session`; no retained label
    /// or raw identity can enter logs after a capability or context invalidation.
    #[must_use]
    pub fn label_for_log(&self, snapshot: Option<&ObserverEconomySnapshot>) -> String {
        match self {
            Self::Money => "Settled payments".to_owned(),
            Self::Relationships => "Supply relationships".to_owned(),
            Self::Readiness => "Agitation readiness".to_owned(),
            Self::Soil => map_soil::LABEL.to_owned(),
            Self::Workforce(metric) => metric.label().to_owned(),
            Self::Qcew(metric) => metric.label().to_owned(),
            Self::Material { kind, good } => snapshot
                .and_then(|snapshot| material_choices(snapshot, *kind).ok())
                .and_then(|choices| {
                    choices
                        .into_iter()
                        .find(|row| Some(&row.key) == good.as_ref())
                })
                .map_or_else(
                    || format!("{} / unavailable", kind.label()),
                    |row| format!("{} / {} / {}", kind.label(), row.label, row.unit),
                ),
        }
    }

    /// Preserve the selected identity across periods. A different campaign or
    /// capability clears it, including while its new observation is pending.
    pub fn reconcile(
        &mut self,
        snapshot: Option<&ObserverEconomySnapshot>,
        scope: ScopeTransition,
    ) {
        let Self::Material { kind, good } = self else {
            return;
        };
        if scope == ScopeTransition::Changed {
            *good = None;
        }
        let Some(snapshot) = snapshot else {
            return;
        };
        let choices = material_choices(snapshot, *kind).unwrap_or_default();
        if !choices.iter().any(|row| Some(&row.key) == good.as_ref()) {
            *good = choices.first().map(|row| row.key.clone());
        }
    }

    pub fn cycle_good(
        &mut self,
        snapshot: Option<&ObserverEconomySnapshot>,
        direction: CycleDirection,
    ) {
        let Self::Material { kind, good } = self else {
            return;
        };
        let Some(choices) = snapshot.and_then(|snapshot| material_choices(snapshot, *kind).ok())
        else {
            return;
        };
        if choices.is_empty() {
            *good = None;
            return;
        }
        let index = choices
            .iter()
            .position(|row| Some(&row.key) == good.as_ref());
        let next = index.map_or(0, |index| {
            if direction == CycleDirection::Backward {
                (index + choices.len() - 1) % choices.len()
            } else {
                (index + 1) % choices.len()
            }
        });
        *good = Some(choices[next].key.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensUnavailable {
    Loading,
    NotKnown,
    CapabilityUnavailable,
    NoGoodSelected,
    NotModeled,
    NoProductionPeriod,
    InvalidObservation,
    Arithmetic,
}

impl LensUnavailable {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading committed observation",
            Self::NotKnown => "Not known in this observation",
            Self::CapabilityUnavailable => "Material evidence unavailable in this perspective",
            Self::NoGoodSelected => "Choose an available commodity",
            Self::NotModeled => "Not modeled for this commodity and lens",
            Self::NoProductionPeriod => "Foundation: no committed production period",
            Self::InvalidObservation => "Observation refused: inconsistent material identity",
            Self::Arithmetic => "Observation refused: quantity overflow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountyLensReading {
    Available(u64),
    Unavailable(LensUnavailable),
}

impl CountyLensReading {
    #[must_use]
    pub const fn value(self) -> Option<u64> {
        match self {
            Self::Available(value) => Some(value),
            Self::Unavailable(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapLensProjection {
    pub label: String,
    pub good_label: Option<String>,
    pub unit: String,
    pub evidence: &'static str,
    pub counties: BTreeMap<String, CountyLensReading>,
    pub unavailable: LensUnavailable,
}

impl MapLensProjection {
    #[must_use]
    pub fn county(&self, geoid: &str) -> CountyLensReading {
        self.counties
            .get(geoid)
            .copied()
            .unwrap_or(CountyLensReading::Unavailable(self.unavailable))
    }

    #[must_use]
    pub fn maximum(&self) -> Option<u64> {
        self.counties.values().filter_map(|row| row.value()).max()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapLensError {
    Identity,
    Arithmetic,
}

fn add_choice(
    choices: &mut BTreeMap<MaterialGoodKey, MaterialGoodChoice>,
    good_id: &str,
    unit_id: &str,
    label: &str,
    unit: &str,
) -> Result<(), MapLensError> {
    // Presentation refuses missing identities rather than falling back to labels.
    if [good_id, unit_id]
        .iter()
        .any(|id| id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err(MapLensError::Identity);
    }
    let key = MaterialGoodKey {
        good_id: good_id.to_owned(),
        unit_id: unit_id.to_owned(),
    };
    let row = MaterialGoodChoice {
        key: key.clone(),
        label: label.to_owned(),
        unit: unit.to_owned(),
    };
    if choices.get(&key).is_some_and(|previous| previous != &row) {
        return Err(MapLensError::Identity);
    }
    choices.insert(key, row);
    Ok(())
}

/// Goods admitted by this observation and lens, including exact zero accounts.
///
/// # Errors
/// Refuses missing material identities or conflicting labels for one identity.
pub fn material_choices(
    snapshot: &ObserverEconomySnapshot,
    kind: MaterialLensKind,
) -> Result<Vec<MaterialGoodChoice>, MapLensError> {
    // The role boundary already withholds this projection, and checking the
    // capability here also prevents accidental reuse of a mismatched fixture.
    if snapshot.visibility != babylon_persistence::observer_reader::ObserverVisibility::FullObserver
    {
        return Ok(Vec::new());
    }
    let Some(production) = &snapshot.production else {
        return Ok(Vec::new());
    };
    let mut choices = BTreeMap::new();
    match kind {
        MaterialLensKind::ProducedThisPeriod => {
            for site in production.sites.iter().flat_map(|site| &site.processes) {
                add_choice(
                    &mut choices,
                    &site.output_good_id,
                    &site.output_unit_id,
                    &site.output_good,
                    &site.output_unit,
                )?;
            }
        }
        MaterialLensKind::OnHand => {
            for stock in production.sites.iter().flat_map(|site| &site.inventory) {
                add_choice(
                    &mut choices,
                    &stock.good_id,
                    &stock.unit_id,
                    &stock.good,
                    &stock.unit,
                )?;
            }
        }
        MaterialLensKind::InboundInTransit => {
            for route in &production.routes {
                add_choice(
                    &mut choices,
                    &route.good_id,
                    &route.unit_id,
                    &route.good,
                    &route.unit,
                )?;
            }
        }
    }
    let mut choices: Vec<_> = choices.into_values().collect();
    choices.sort_by(|a, b| (&a.label, &a.unit, &a.key).cmp(&(&b.label, &b.unit, &b.key)));
    Ok(choices)
}

/// Every consumer uses this same reading, including refused or absent data.
#[must_use]
pub fn project_map_lens(
    snapshot: Option<&ObserverEconomySnapshot>,
    lens: &MapLens,
) -> MapLensProjection {
    let mut result = MapLensProjection {
        label: lens.label_for_log(snapshot),
        good_label: None,
        unit: String::new(),
        evidence: "DESIGNED | modeled economic locations and material accounts\nRegional accounts can cover more than one county in a regional catchment, shown at its hub county. Detailed accounts keep their county scope. Game totals are separate from observed county data.",
        counties: BTreeMap::new(),
        unavailable: LensUnavailable::Loading,
    };
    if let MapLens::Qcew(metric) = lens {
        metric.unit().clone_into(&mut result.unit);
        result.evidence = "OBSERVED | BLS QCEW | 2024 annual baseline";
    }
    if matches!(lens, MapLens::Readiness) {
        // The lens reads H3 cells of the organizer's view, so no county has a reading.
        result.evidence = "OUR ORGANIZATION'S VIEW | agitation readiness by H3 cell";
        result.unavailable = LensUnavailable::NotModeled;
        return result;
    }
    if matches!(
        lens,
        MapLens::Money | MapLens::Relationships | MapLens::Soil
    ) {
        // The soil is read from the organizer's page (`map_soil::read`); an observation alone has none.
        result.evidence = "SCHEMATIC | county aggregates; no physical route geometry";
        result.unavailable = if snapshot.is_some() {
            LensUnavailable::NotModeled
        } else {
            LensUnavailable::Loading
        };
        return result;
    }
    let Some(snapshot) = snapshot else {
        return result;
    };
    if let MapLens::Qcew(metric) = lens {
        result.unavailable = LensUnavailable::NotKnown;
        result.counties = snapshot
            .counties
            .iter()
            .map(|county| {
                (
                    county.county_geoid.clone(),
                    metric.value(county).map_or(
                        CountyLensReading::Unavailable(LensUnavailable::NotKnown),
                        CountyLensReading::Available,
                    ),
                )
            })
            .collect();
        return result;
    }
    if let MapLens::Workforce(metric) = lens {
        return project_workforce(snapshot, *metric, result);
    }
    let MapLens::Material { kind, good } = lens else {
        return result;
    };
    let Some(production) = snapshot.production.as_ref().filter(|_| {
        snapshot.visibility
            == babylon_persistence::observer_reader::ObserverVisibility::FullObserver
    }) else {
        result.unavailable = LensUnavailable::CapabilityUnavailable;
        return result;
    };
    let Ok(choices) = material_choices(snapshot, *kind) else {
        result.unavailable = LensUnavailable::InvalidObservation;
        return result;
    };
    let Some(choice) = choices
        .iter()
        .find(|choice| Some(&choice.key) == good.as_ref())
    else {
        result.unavailable = LensUnavailable::NoGoodSelected;
        return result;
    };
    result.label = format!("{} / {}", kind.label(), choice.label);
    result.unit.clone_from(&choice.unit);
    result.good_label = Some(choice.label.clone());
    result.unavailable = LensUnavailable::NotModeled;
    match project_material_counties(production, *kind, &choice.key) {
        Ok(counties) => result.counties = counties,
        Err(error) => {
            result.unavailable = match error {
                MapLensError::Identity => LensUnavailable::InvalidObservation,
                MapLensError::Arithmetic => LensUnavailable::Arithmetic,
            }
        }
    }
    result
}

fn project_workforce(
    snapshot: &ObserverEconomySnapshot,
    metric: WorkforceMetric,
    mut result: MapLensProjection,
) -> MapLensProjection {
    result.label = metric.label().into();
    result.unit = "people".into();
    result.evidence = if snapshot.resolve_tick == 0 {
        "DESIGNED | modeled workforce at foundation\nRegional accounts can cover more than one county in a regional catchment, shown at its hub county. Detailed accounts keep their county scope. Game totals are separate from observed county data."
    } else {
        "DERIVED | committed modeled workforce\nRegional accounts can cover more than one county in a regional catchment, shown at its hub county. Detailed accounts keep their county scope. Game totals are separate from observed county data."
    };
    let Some(production) = snapshot.production.as_ref().filter(|_| {
        snapshot.visibility
            == babylon_persistence::observer_reader::ObserverVisibility::FullObserver
    }) else {
        result.unavailable = LensUnavailable::CapabilityUnavailable;
        return result;
    };
    result.unavailable = LensUnavailable::NotModeled;
    let sites: BTreeMap<_, _> = production
        .sites
        .iter()
        .map(|site| (site.id.as_str(), site))
        .collect();
    if sites.len() != production.sites.len() {
        result.unavailable = LensUnavailable::InvalidObservation;
        return result;
    }
    let mut identities = BTreeSet::new();
    for account in &production.staffing_accounts {
        let Some(site) = sites.get(account.site_id.as_str()) else {
            result.counties.clear();
            result.unavailable = LensUnavailable::InvalidObservation;
            return result;
        };
        if !identities.insert(StaffingIdentity::from(account))
            || crate::workforce::validate_staffing_balance(account).is_err()
            || crate::workforce::validate_staffing_period(account, snapshot.resolve_tick).is_err()
        {
            result.counties.clear();
            result.unavailable = LensUnavailable::InvalidObservation;
            return result;
        }
        let quantity = match metric {
            WorkforceMetric::Employed => account.employed,
            WorkforceMetric::Reserve => account.reserve,
        };
        let Some(county) = site.county_geoid() else {
            continue;
        };
        if add_quantity(&mut result.counties, &county, Some(quantity)).is_err() {
            result.counties.clear();
            result.unavailable = LensUnavailable::Arithmetic;
            return result;
        }
    }
    result
}

fn add_quantity(
    counties: &mut BTreeMap<String, CountyLensReading>,
    county: &str,
    quantity: Option<u64>,
) -> Result<(), MapLensError> {
    let row = counties
        .entry(county.to_owned())
        .or_insert(CountyLensReading::Available(0));
    *row = match (*row, quantity) {
        (CountyLensReading::Available(before), Some(quantity)) => CountyLensReading::Available(
            before
                .checked_add(quantity)
                .ok_or(MapLensError::Arithmetic)?,
        ),
        _ => CountyLensReading::Unavailable(LensUnavailable::NoProductionPeriod),
    };
    Ok(())
}

fn project_material_counties(
    production: &ProductionSnapshot,
    kind: MaterialLensKind,
    good: &MaterialGoodKey,
) -> Result<BTreeMap<String, CountyLensReading>, MapLensError> {
    Ok(project_material_locations(production, kind, good)?
        .into_iter()
        .filter_map(|(location, quantity)| {
            let EconomicLocation::County(county) = location else {
                return None;
            };
            Some((
                county.geoid().to_string(),
                quantity.map_or(
                    CountyLensReading::Unavailable(LensUnavailable::NoProductionPeriod),
                    CountyLensReading::Available,
                ),
            ))
        })
        .collect())
}

type MaterialLocations = BTreeMap<EconomicLocation, Option<u64>>;

fn add_location_quantity(
    rows: &mut MaterialLocations,
    location: EconomicLocation,
    quantity: Option<u64>,
) -> Result<(), MapLensError> {
    let row = rows.entry(location).or_insert(Some(0));
    *row = match (*row, quantity) {
        (Some(before), Some(quantity)) => Some(
            before
                .checked_add(quantity)
                .ok_or(MapLensError::Arithmetic)?,
        ),
        _ => None,
    };
    Ok(())
}

/// The county map and whole-campaign totals share one typed-location fold.
/// `None` preserves an absent completed-production receipt rather than inventing zero.
pub(crate) fn project_material_locations(
    production: &ProductionSnapshot,
    kind: MaterialLensKind,
    good: &MaterialGoodKey,
) -> Result<MaterialLocations, MapLensError> {
    let mut rows = BTreeMap::new();
    match kind {
        MaterialLensKind::ProducedThisPeriod => {
            for owner in &production.sites {
                for process in &owner.processes {
                    if good.matches(&process.output_good_id, &process.output_unit_id) {
                        let produced = process
                            .produced_batches
                            .map(|batches| {
                                batches
                                    .checked_mul(process.output_per_batch)
                                    .ok_or(MapLensError::Arithmetic)
                            })
                            .transpose()?;
                        add_location_quantity(&mut rows, owner.location, produced)?;
                    }
                }
            }
        }
        MaterialLensKind::OnHand => {
            for site in &production.sites {
                for stock in &site.inventory {
                    if good.matches(&stock.good_id, &stock.unit_id) {
                        add_location_quantity(&mut rows, site.location, Some(stock.quantity))?;
                    }
                }
            }
        }
        MaterialLensKind::InboundInTransit => add_inbound(production, good, &mut rows)?,
    }
    Ok(rows)
}

fn add_inbound(
    production: &ProductionSnapshot,
    good: &MaterialGoodKey,
    rows: &mut MaterialLocations,
) -> Result<(), MapLensError> {
    let routes: BTreeMap<_, _> = production
        .routes
        .iter()
        .filter(|route| good.matches(&route.good_id, &route.unit_id))
        .map(|route| {
            (
                (
                    route.physical_route_id.as_str(),
                    route.supplier_site_id.as_str(),
                    route.buyer_site_id.as_str(),
                    route.good_id.as_str(),
                    route.unit_id.as_str(),
                ),
                route,
            )
        })
        .collect();
    let sites: BTreeMap<_, _> = production
        .sites
        .iter()
        .map(|site| (site.id.as_str(), site))
        .collect();
    for route in routes.values() {
        let buyer = sites
            .get(route.buyer_site_id.as_str())
            .ok_or(MapLensError::Identity)?;
        add_location_quantity(rows, buyer.location, Some(0))?;
    }
    for lot in &production.freight {
        if !good.matches(&lot.good_id, &lot.unit_id) {
            continue;
        }
        let route = routes
            .get(&(
                lot.route_id.as_str(),
                lot.source_site_id.as_str(),
                lot.destination_site_id.as_str(),
                lot.good_id.as_str(),
                lot.unit_id.as_str(),
            ))
            .ok_or(MapLensError::Identity)?;
        if route.buyer_site_id != lot.destination_site_id
            || route.supplier_site_id != lot.source_site_id
        {
            return Err(MapLensError::Identity);
        }
        let buyer = sites
            .get(lot.destination_site_id.as_str())
            .ok_or(MapLensError::Identity)?;
        add_location_quantity(rows, buyer.location, Some(lot.quantity))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn relationships_do_not_fabricate_numeric_county_readings() {
        let lens = MapLens::Relationships;
        let observation = snapshot();
        for observation in [None, Some(&observation)] {
            let projection = super::project_map_lens(observation, &lens);
            assert!(projection.counties.is_empty());
            assert_eq!(projection.maximum(), None);
            assert_eq!(projection.unit.len(), 0);
        }
        assert_eq!(lens.label_for_log(None), "Supply relationships");
    }

    use super::*;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::production_observation::{
        ProductionFreight, ProductionRoute, ProductionSite, ProductionStock,
    };

    fn key(letter: char) -> MaterialGoodKey {
        MaterialGoodKey {
            good_id: letter.to_string().repeat(64),
            unit_id: "c".repeat(64),
        }
    }

    fn site(id: &str, county: &str, good: char, quantity: u64) -> ProductionSite {
        ProductionSite {
            function: "manufacturing".into(),
            id: id.into(),
            location: format!("county:{county}")
                .parse()
                .expect("the authored literal parses as the declared type"),
            name: id.into(),
            industry_code: Some("331".into()),
            observed_employment: None,
            inventory: vec![ProductionStock {
                good_id: key(good).good_id,
                unit_id: key(good).unit_id,
                good: format!("Good {good}"),
                unit: "kg".into(),
                quantity,
            }],
            roles: vec![
                babylon_persistence::production_observation::ProductionSiteRole::Production,
            ],
            sector_code: Some("31-33".into()),
            processes: vec![
                babylon_persistence::production_observation::ProductionProcess {
                    id: "fixture-process".into(),
                    name: "Fixture process".into(),
                    output_good_id: key(good).good_id,
                    output_unit_id: key(good).unit_id,
                    output_good: format!("Good {good}"),
                    output_unit: "kg".into(),
                    output_per_batch: 5,
                    available_batches: 10,
                    planned_batches: Some(2),
                    produced_batches: Some(2),
                    inputs: vec![],
                    labor: vec![],
                },
            ],
        }
    }

    fn snapshot() -> ObserverEconomySnapshot {
        ObserverEconomySnapshot {
            campaign_id: "4ae8c232-9b98-4a24-8a89-23821373da99".into(),
            resolve_tick: 1,
            foundation_digest: "f".repeat(64),
            nominal_world_hash: Some("d".repeat(64)),
            tick_content_hash: Some("e".repeat(64)),
            envelope_digest: Some("b".repeat(64)),
            visibility: ObserverVisibility::FullObserver,
            counties: vec![],
            production: Some(ProductionSnapshot {
            physical_routes: vec![babylon_persistence::production_observation::PhysicalRouteDefinition { id: "route".into(), travel_periods: 3, stages: vec![babylon_persistence::production_observation::ProductionRouteStage { stage_index: 0, travel_periods: 3, capacity_ids: vec!["fixture-capacity".into()] }], transport_kind: babylon_persistence::production_observation::ProductionRouteTransport::Staged, physical_edge_ids: Vec::new(), distance_mm: None }],

                household_accounts: Vec::new(),
                household_service_accounts: Vec::new(),
            goods_price_accounts: Vec::new(),
                maintenance_account: None,
                content_authority_sha256: "a".repeat(64),
                road_source: None,
                physical_edges: Vec::new(),
                merchant_handling_accounts: Vec::new(),
                final_demand_accounts: Vec::new(),
                freight_capacity_accounts: Vec::new(),
freight_order_definitions: Vec::new(),
                material_balance: None,
                labor_accounts: Vec::new(),
                staffing_accounts: Vec::new(),
                scenario_label: "Designed lens fixture".into(),
                duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
                sites: vec![
                    site("source", "26163", 'a', 0),
                    site("other", "26163", 'b', 500),
                    site("buyer", "26099", 'b', 0),
                ],
                routes: vec![ProductionRoute {
                    physical_route_id: "route".into(),
                    grams_per_unit: 1000,
                    id: "route".into(),
                    supplier_site_id: "source".into(),
                    buyer_site_id: "buyer".into(),
                    good_id: key('a').good_id.into(),
                    unit_id: key('a').unit_id.into(),
                    good: "Good a".into(),
                    unit: "kg".into(),
                    ordered: 100,
                    shipped: 90,
                    delivered: 60,
                    lost: 0,
                    realized: 60,
                    backlog: 10,
                }],
                freight: vec![ProductionFreight {
                    current_stage_index: 0,
                    grams_per_unit: 1000,
                    mass_grams: 1000,
                    id: "lot".into(),
                    route_id: "route".into(),
                    source_site_id: "source".into(),
                    destination_site_id: "buyer".into(),
                    good_id: key('a').good_id.into(),
                    unit_id: key('a').unit_id.into(),
                    good: "Good a".into(),
                    unit: "kg".into(),
                    quantity: 30,
                    dispatch_period: 1,
                    arrival_period: 4,
                }],
                events: vec![],
                observed_contexts: Vec::new(),
                national_observed_contexts: Vec::new(),
                process_attributions: Vec::new(),
                workplace_causes: Vec::new(),
                value_against_price: None,
                provenance: vec![],
            }),
        }
    }

    fn lens(kind: MaterialLensKind) -> MapLens {
        MapLens::Material {
            kind,
            good: Some(key('a')),
        }
    }

    #[test]
    fn modeled_map_readings_explain_hub_scope_without_relabeling_county_observations() {
        let mut observation = snapshot();
        for period in [0, 1] {
            observation.resolve_tick = period;
            for lens in [
                lens(MaterialLensKind::OnHand),
                MapLens::Workforce(WorkforceMetric::Employed),
            ] {
                let reading = project_map_lens(Some(&observation), &lens);
                assert!(
                    reading.evidence.contains("regional catchment"),
                    "{}",
                    reading.evidence
                );
                assert!(reading.evidence.contains("hub county"));
                assert!(reading.evidence.contains("observed county data"));
            }
        }
        let observed = project_map_lens(
            Some(&observation),
            &MapLens::Qcew(EconomyMetric::Employment),
        );
        assert_eq!(
            observed.evidence,
            "OBSERVED | BLS QCEW | 2024 annual baseline"
        );
        assert!(!observed.evidence.contains("regional catchment"));
    }

    #[test]
    fn same_unit_and_county_never_merge_different_goods() {
        let snapshot = snapshot();
        let produced =
            project_map_lens(Some(&snapshot), &lens(MaterialLensKind::ProducedThisPeriod));
        assert_eq!(produced.county("26163"), CountyLensReading::Available(10));
        assert_eq!(
            produced.county("26099"),
            CountyLensReading::Unavailable(LensUnavailable::NotModeled)
        );
        let stock = project_map_lens(Some(&snapshot), &lens(MaterialLensKind::OnHand));
        assert_eq!(stock.county("26163"), CountyLensReading::Available(0));
        assert_eq!(stock.maximum(), Some(0));
        assert_eq!(
            stock.county("26001"),
            CountyLensReading::Unavailable(LensUnavailable::NotModeled)
        );
    }

    #[test]
    fn modeled_workforce_counts_the_owner_once_across_processes_and_refuses_preview() {
        use babylon_persistence::production_observation::{
            ProductionStaffingAccount, ProductionStaffingSubject,
        };

        let mut snapshot = snapshot();
        snapshot.resolve_tick = 0;
        let production = snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        let mut second_process = production.sites[0].processes[0].clone();
        second_process.id = "another-process".into();
        second_process.output_good_id = "different-output".into();
        production.sites[0].processes.push(second_process);
        production
            .staffing_accounts
            .push(ProductionStaffingAccount {
                members: vec![],
                pool_id: "owner-pool".into(),
                site_id: "source".into(),
                unit_id: "hours".into(),
                subject: ProductionStaffingSubject {
                    scenario: "fixture".into(),
                    local_name: "owner-pool".into(),
                },
                hours_per_person: 100,
                labor_force: 20,
                employed: 12,
                reserve: 8,
                previous_unretained_hours: 0,
                next_opening_period: 1,
                next_opening_hours: 1200,
                completed: None,
            });
        assert_eq!(
            MapLens::default(),
            MapLens::Workforce(WorkforceMetric::Employed)
        );
        assert_eq!(
            project_map_lens(Some(&snapshot), &MapLens::default()).county("26163"),
            CountyLensReading::Available(12)
        );
        assert_eq!(
            project_map_lens(
                Some(&snapshot),
                &MapLens::Workforce(WorkforceMetric::Reserve)
            )
            .county("26163"),
            CountyLensReading::Available(8)
        );
        assert_eq!(
            project_map_lens(Some(&snapshot), &MapLens::default()).county("26099"),
            CountyLensReading::Unavailable(LensUnavailable::NotModeled)
        );
        snapshot.visibility = ObserverVisibility::KnownPreview;
        let restricted = project_map_lens(Some(&snapshot), &MapLens::default());
        assert!(restricted.counties.is_empty());
        assert_eq!(
            restricted.unavailable,
            LensUnavailable::CapabilityUnavailable
        );
        snapshot.visibility = ObserverVisibility::FullObserver;
        let production = snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        production
            .staffing_accounts
            .push(production.staffing_accounts[0].clone());
        let duplicate = project_map_lens(Some(&snapshot), &MapLens::default());
        assert!(duplicate.counties.is_empty());
        assert_eq!(duplicate.unavailable, LensUnavailable::InvalidObservation);
    }

    #[test]
    fn foundation_unavailable_and_committed_zero_are_distinct() {
        let mut snapshot = snapshot();
        let site = &mut snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[0];
        site.processes[0].produced_batches = None;
        snapshot.resolve_tick = 0;
        let projected =
            project_map_lens(Some(&snapshot), &lens(MaterialLensKind::ProducedThisPeriod));
        assert_eq!(
            projected.county("26163"),
            CountyLensReading::Unavailable(LensUnavailable::NoProductionPeriod)
        );
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[0]
            .processes[0]
            .produced_batches = Some(0);
        snapshot.resolve_tick = 1;
        assert_eq!(
            project_map_lens(Some(&snapshot), &lens(MaterialLensKind::ProducedThisPeriod))
                .county("26163"),
            CountyLensReading::Available(0)
        );
    }

    #[test]
    fn inbound_counts_actual_lots_once_and_empty_routes_remain_zero() {
        let mut snapshot = snapshot();
        let selection = lens(MaterialLensKind::InboundInTransit);
        let projected = project_map_lens(Some(&snapshot), &selection);
        assert_eq!(projected.county("26099"), CountyLensReading::Available(30));
        assert_eq!(
            projected.county("26163"),
            CountyLensReading::Unavailable(LensUnavailable::NotModeled)
        );
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .freight
            .clear();
        let projected = project_map_lens(Some(&snapshot), &selection);
        assert_eq!(projected.county("26099"), CountyLensReading::Available(0));
        assert_eq!(
            material_choices(&snapshot, MaterialLensKind::InboundInTransit)
                .expect("the fixture call `material_choices` succeeds for the authored inputs")
                .len(),
            1
        );
    }

    #[test]
    fn multiplication_and_county_sum_overflow_refuse_the_whole_reading() {
        let mut snapshot = snapshot();
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[0]
            .processes[0]
            .output_per_batch = u64::MAX;
        assert_eq!(
            project_map_lens(Some(&snapshot), &lens(MaterialLensKind::ProducedThisPeriod))
                .unavailable,
            LensUnavailable::Arithmetic
        );
        let mut snapshot = self::snapshot();
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites
            .push(site("overflow", "26163", 'a', u64::MAX));
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[0]
            .inventory[0]
            .quantity = 1;
        let result = project_map_lens(Some(&snapshot), &lens(MaterialLensKind::OnHand));
        assert_eq!(result.unavailable, LensUnavailable::Arithmetic);
        assert!(result.counties.is_empty());
    }

    #[test]
    fn identities_are_required_even_when_labels_match() {
        let mut snapshot = snapshot();
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[0]
            .processes[0]
            .output_good_id
            .clear();
        let result = project_map_lens(Some(&snapshot), &lens(MaterialLensKind::ProducedThisPeriod));
        assert_eq!(result.unavailable, LensUnavailable::InvalidObservation);
        assert!(result.counties.is_empty());
    }

    #[test]
    fn dangling_freight_destination_is_refused() {
        let mut snapshot = snapshot();
        snapshot
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .freight[0]
            .destination_site_id = "missing".into();
        assert_eq!(
            project_map_lens(Some(&snapshot), &lens(MaterialLensKind::InboundInTransit))
                .unavailable,
            LensUnavailable::InvalidObservation
        );
    }

    #[test]
    fn historical_reading_never_uses_a_later_snapshot() {
        let historical = snapshot();
        let mut live = historical.clone();
        live.resolve_tick = 2;
        live.production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[0]
            .processes[0]
            .produced_batches = Some(7);
        let selection = lens(MaterialLensKind::ProducedThisPeriod);
        assert_eq!(
            project_map_lens(Some(&historical), &selection).county("26163"),
            CountyLensReading::Available(10)
        );
        assert_eq!(
            project_map_lens(Some(&live), &selection).county("26163"),
            CountyLensReading::Available(35)
        );
    }

    #[test]
    fn capability_change_clears_choices_and_never_logs_stale_identity() {
        let mut snapshot = snapshot();
        let mut selection = lens(MaterialLensKind::ProducedThisPeriod);
        assert!(selection.label_for_log(Some(&snapshot)).contains("Good a"));
        assert!(!selection.label_for_log(None).contains("Good a"));
        selection.reconcile(None, ScopeTransition::Changed);
        assert_eq!(
            selection,
            MapLens::Material {
                kind: MaterialLensKind::ProducedThisPeriod,
                good: None
            }
        );
        // Even an accidentally attached full payload cannot open preview choices.
        snapshot.visibility = ObserverVisibility::KnownPreview;
        selection.reconcile(Some(&snapshot), ScopeTransition::Unchanged);
        assert_eq!(
            material_choices(&snapshot, MaterialLensKind::ProducedThisPeriod)
                .expect("the fixture call `material_choices` succeeds for the authored inputs")
                .len(),
            0
        );
        assert_eq!(
            project_map_lens(Some(&snapshot), &selection).unavailable,
            LensUnavailable::CapabilityUnavailable
        );
        assert_eq!(
            selection.label_for_log(Some(&snapshot)),
            "Production this period / unavailable"
        );
    }

    #[test]
    fn selected_good_survives_same_scope_history_loading_and_cycles_by_identity() {
        let snapshot = snapshot();
        let mut selection = lens(MaterialLensKind::ProducedThisPeriod);
        selection.cycle_good(Some(&snapshot), CycleDirection::Forward);
        assert_eq!(
            selection,
            MapLens::Material {
                kind: MaterialLensKind::ProducedThisPeriod,
                good: Some(key('b'))
            }
        );
        selection.reconcile(None, ScopeTransition::Unchanged);
        selection.reconcile(Some(&snapshot), ScopeTransition::Unchanged);
        assert!(selection.label_for_log(Some(&snapshot)).contains("Good b"));
        selection.cycle_good(Some(&snapshot), CycleDirection::Backward);
        assert_eq!(selection, lens(MaterialLensKind::ProducedThisPeriod));
    }
}
