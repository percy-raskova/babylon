//! Native instances use the ordinary BSL declaration/type admission path.

use super::national::NationalSources;
use super::{EconomicCatalogError, EconomicHouseholdSeed, EconomicOpening};
use crate::national_economy::companies::CompanyCapture;
use crate::national_economy::{
    self, GameAbroadPolitics, GameLand, NationalAidCapture, NationalOpeningError,
    NationalSupportClaimant,
};
use babylon_bsl::scenario_seed::{
    EdgeSeed, GraphSeed, HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue,
};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::technique::FACTOR_ONE_PPB;
use babylon_material_circuit::CommodityKind;
use babylon_practice_contract::CityPdConfig;
use babylon_practice_contract::OrganizerConfig;
use babylon_tick::company_graph;
use babylon_tick::farmland;
use babylon_tick::labour_access::{self, Holder};
use babylon_tick::material_staffing::STANDING_FIELDS;
use babylon_tick::roster_graph;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, EconomicCatalogError>;
pub(super) fn attribute(field: &str, value: u64) -> Result<SeedAttribute> {
    Ok(SeedAttribute {
        field: field.to_owned(),
        value: SeedValue::Integer(
            i64::try_from(value).map_err(|_| EconomicCatalogError::Arithmetic)?,
        ),
    })
}
pub(super) fn local<'a>(scope: &str, key: &'a StableElementKey) -> Result<&'a str> {
    key.canonical_bytes()
        .map_err(|_| EconomicCatalogError::Identity)?;
    match key {
        StableElementKey::Node {
            scenario,
            local_name,
        } if scenario == scope => Ok(local_name),
        _ => Err(EconomicCatalogError::Identity),
    }
}
pub(super) fn node(
    scope: &str,
    key: &StableElementKey,
    kind: &str,
    attributes: Vec<SeedAttribute>,
) -> Result<NodeSeed> {
    Ok(NodeSeed {
        local_name: local(scope, key)?.to_owned(),
        node_type: kind.to_owned(),
        attributes,
    })
}
/// The kind of an organization node, by its `OrgKind` member.
fn organization_kind(member: &str) -> SeedAttribute {
    SeedAttribute {
        field: "organization/kind".into(),
        value: SeedValue::Enum {
            enum_type: "OrgKind".into(),
            member: member.to_owned(),
        },
    }
}

/// One organization of kind business for each company (ADR420 R1).
fn company_nodes(
    scope: &str,
    companies: Option<&CompanyCapture>,
    opening: &EconomicOpening,
) -> Result<Vec<NodeSeed>> {
    let Some(companies) = companies else {
        return Ok(Vec::new());
    };
    let mut fields = vec![
        organization_kind("BUSINESS"),
        attribute("organization/county-fips", 0)?,
    ];
    // What a company's script reads and orders, where companies rank their workplaces (ADR421): not beside growth out of
    // surplus (ADR463).
    if opening.policies.company_portfolios.is_some() {
        for field in company_graph::FIELDS {
            fields.push(attribute(field, 0)?);
        }
    }
    companies
        .companies
        .iter()
        .map(|company| {
            node(
                scope,
                &company_graph::company_key(scope, company.key.id()),
                "ORGANIZATION",
                fields.clone(),
            )
        })
        .collect()
}

/// The regions abroad whose goods pass a lane of their own (ADR392), each with who holds it and the movement and
/// prices that its politics open with; and beside them the country's own measures.
fn region_nodes(
    scope: &str,
    opening: &EconomicOpening,
    sources: &NationalSources,
) -> Result<Vec<NodeSeed>> {
    let lanes: BTreeSet<_> = opening
        .logistics
        .shared_capacity
        .iter()
        .map(|row| row.corridor_id)
        .collect();
    let mut nodes = ForeignCounterpart::ALL
        .into_iter()
        .filter(|region| lanes.contains(&labour_access::region_lane(*region)))
        .map(|region| {
            let politics = sources.abroad_politics.as_ref();
            let movement_opens = politics.and_then(|p| p.rulers_on_a_cut.get(&region));
            let holder = if movement_opens.is_some() {
                Holder::RulersOnACut
            } else {
                Holder::OwnOwners
            };
            let members = match (politics, movement_opens) {
                (Some(politics), Some(true)) => {
                    let persons = opening
                        .households
                        .iter()
                        .filter(|row| row.location == EconomicLocation::Foreign(region))
                        .try_fold(0_u64, |sum, row| sum.checked_add(row.persons));
                    persons
                        .and_then(|persons| {
                            persons.checked_mul(politics.opening_members_per_million.into())
                        })
                        .ok_or(EconomicCatalogError::Opening("a movement abroad"))?
                        / 1_000_000
                }
                _ => 0,
            };
            let price = |read: fn(&GameAbroadPolitics) -> u16| politics.map_or(0, read).into();
            node(
                scope,
                &labour_access::region_key(scope, region),
                labour_access::REGION,
                vec![
                    attribute(labour_access::CODE, region as u64)?,
                    attribute(labour_access::SHIPPED_GRAMS, 0)?,
                    attribute(labour_access::LIMITED, 0)?,
                    attribute(labour_access::LIMIT_GRAMS, 0)?,
                    attribute(labour_access::PROFITS_STAY, 0)?,
                    attribute(labour_access::PERSONS, 0)?,
                    attribute(labour_access::HOURS_GIVEN, 0)?,
                    attribute(labour_access::HOURS_BACK, 0)?,
                    attribute(labour_access::HOURS_BEYOND, 0)?,
                    attribute(labour_access::STATE_HOURS, 0)?,
                    attribute(labour_access::NEEDS_UNMET_BPS, 0)?,
                    attribute(labour_access::HOLDER, holder as u64)?,
                    attribute(labour_access::MEMBERS, members)?,
                    attribute(labour_access::MOVEMENT_HOURS, 0)?,
                    attribute(labour_access::AID_HOURS, 0)?,
                    attribute(labour_access::MEMBERS_BY_HELP, 0)?,
                    attribute(labour_access::POLICE_HOURS, 0)?,
                    attribute(labour_access::POLICE_HOURS_BEFORE, 0)?,
                    attribute(labour_access::SENT_HOURS, 0)?,
                    attribute(labour_access::NEEDS_AID, 0)?,
                    attribute(labour_access::CAUSE, 0)?,
                    attribute(labour_access::MEMBER_HOURS, price(|p| p.member_hours))?,
                    attribute(labour_access::RECRUIT_HOURS, price(|p| p.recruit_hours))?,
                    attribute(labour_access::ARREST_HOURS, price(|p| p.arrest_hours))?,
                    attribute(labour_access::POLICE_BPS, price(|p| p.police_bps))?,
                    attribute(labour_access::LIMITED_SINCE, 0)?,
                    attribute(labour_access::OPEN_GRAMS, 0)?,
                    attribute(labour_access::OPEN_AT_WORK, 0)?,
                    attribute(labour_access::OPEN_NEEDS_PAID, 0)?,
                    attribute(labour_access::OPEN_WENT_WITHOUT, 0)?,
                    attribute(labour_access::OPEN_RENT, 0)?,
                ],
            )
        })
        .collect::<Result<Vec<_>>>()?;
    if !nodes.is_empty() {
        nodes.push(node(
            scope,
            &labour_access::country_key(scope),
            labour_access::COUNTRY,
            vec![
                attribute(labour_access::AT_WORK, 0)?,
                attribute(labour_access::NEEDS_PAID, 0)?,
                attribute(labour_access::WENT_WITHOUT, 0)?,
            ],
        )?);
    }
    Ok(nodes)
}

/// Each place's farmland (ADR440) with the farms that hold it: the workplaces there that make food. They hold its
/// acres as they were planned to share its harvest, the odd acres going to the largest remainders.
fn land_rows(
    scope: &str,
    opening: &EconomicOpening,
    sources: &NationalSources,
) -> Result<(Vec<NodeSeed>, Vec<HyperedgeSeed>)> {
    let Some(land) = &sources.land else {
        return Ok((Vec::new(), Vec::new()));
    };
    let food = national_economy::commodity_good_id("food");
    let grown = opening
        .recipes
        .iter()
        .filter(|recipe| recipe.output.good_id == food);
    let recipes: BTreeMap<_, _> = grown
        .map(|recipe| {
            let hours = recipe
                .labor
                .as_ref()
                .map_or(0, |labor| labor.hours_per_batch);
            (recipe.id, hours)
        })
        .collect();
    let hand_yield = opening
        .commodities
        .iter()
        .find(|row| row.good_id == food)
        .and_then(|row| match row.kind {
            CommodityKind::Storable { grams_per_unit } => Some(grams_per_unit),
            CommodityKind::PeriodService { .. } => None,
        })
        .and_then(|grams| (u64::from(land.hand_grams_per_hour) * 1_000_000).checked_div(grams))
        .ok_or(EconomicCatalogError::Opening("the weight of food"))?;
    let mut farms: BTreeMap<u64, Vec<(&StableElementKey, u64)>> = BTreeMap::new();
    let mut work: BTreeMap<u64, u64> = BTreeMap::new();
    for site in &opening.sites {
        let mut batches = 0;
        let mut hours = 0;
        for process in &site.processes {
            if let Some(per_batch) = recipes.get(&process.recipe) {
                batches += process.planned_batches;
                hours += process.planned_batches * per_batch;
            }
        }
        let code = farmland::land_code(site.location).filter(|code| land.places.contains_key(code));
        if let Some(code) = code.filter(|_| batches > 0) {
            farms
                .entry(code)
                .or_default()
                .push((&site.subject, batches));
            *work.entry(code).or_default() += hours;
        }
    }
    let mut nodes = Vec::new();
    let mut hyperedges = Vec::new();
    for (code, farms) in farms {
        let place = land.places[&code];
        let batches: Vec<_> = farms.iter().map(|(_, batches)| *batches).collect();
        let key = farmland::land_key(scope, code);
        nodes.push(node(
            scope,
            &key,
            farmland::LAND,
            land_fields(code, land, batches.iter().sum(), work[&code], hand_yield)?,
        )?);
        let land_name = local(scope, &key)?;
        let mut members = vec![MemberSeed::bare(land_name)];
        for ((farm, _), acres) in farms.iter().zip(shares(place.acres, &batches)) {
            members.push(MemberSeed {
                local_name: local(scope, farm)?.to_owned(),
                attributes: vec![attribute(farmland::ACRES_HELD, acres)?],
            });
        }
        hyperedges.push(HyperedgeSeed {
            local_name: format!("holding-{land_name}"),
            hyperedge_type: farmland::HOLDING.to_owned(),
            members,
            attributes: vec![],
        });
    }
    Ok((nodes, hyperedges))
}

/// One place's land as the game opens: whole soil and full wells, and nothing yet made on it. Its farms were planned
/// to make `open_batches` in `open_hours` a period.
fn land_fields(
    code: u64,
    land: &GameLand,
    open_batches: u64,
    open_hours: u64,
    hand_yield: u64,
) -> Result<Vec<SeedAttribute>> {
    let place = land.places[&code];
    // Where no stock is published, nothing is pumped from it and no harvest waits on it.
    let wells = place.wells.unwrap_or_default();
    let one = FACTOR_ONE_PPB;
    Ok(vec![
        attribute(farmland::CODE, code)?,
        attribute(farmland::ACRES, place.acres)?,
        attribute(farmland::OPEN_WEAR, place.open_wear_ppm)?,
        attribute(farmland::FORMED_POUNDS, place.formed_pounds)?,
        attribute(farmland::FARM_SHARE_BPS, land.farm_share_bps.into())?,
        attribute(farmland::PACE, land.pace_ppb.into())?,
        attribute(farmland::YIELD_LOSS_BPS, land.yield_loss_bps.into())?,
        attribute(farmland::SOIL, one)?,
        attribute(farmland::HOURS_FACTOR, one)?,
        attribute(farmland::WELLS, one)?,
        attribute(farmland::WELLS_LOSS_BPS, wells.loss_bps.into())?,
        attribute(farmland::WELLS_PUMPED, wells.pumped_ppb.into())?,
        attribute(farmland::WELLS_REFILL, wells.refill_ppb.into())?,
        attribute(farmland::TONS_LOST, 0)?,
        attribute(farmland::TONS_LOST_FOR_OTHERS, 0)?,
        attribute(farmland::OPEN_BATCHES, open_batches)?,
        attribute(farmland::BATCHES, 0)?,
        attribute(farmland::MADE, 0)?,
        attribute(farmland::SENT_ABROAD, 0)?,
        attribute(farmland::OPEN_HOURS, open_hours)?,
        attribute(farmland::HAND_YIELD, hand_yield)?,
        attribute(farmland::COMMON_HOURS, 0)?,
        attribute(farmland::COMMON_FOOD, 0)?,
        attribute(farmland::TONS_KEPT, 0)?,
        attribute(farmland::ACRES_KEPT, 0)?,
    ])
}

/// `total` shared by `weights`, whole, with the units left over going to the largest remainders and, among equal
/// ones, to the first. The weights sum to more than zero.
fn shares(total: u64, weights: &[u64]) -> Vec<u64> {
    let whole: u128 = weights.iter().map(|weight| u128::from(*weight)).sum();
    let parts: Vec<_> = weights
        .iter()
        .map(|weight| u128::from(*weight) * u128::from(total))
        .collect();
    let mut shares: Vec<_> = parts
        .iter()
        .map(|part| u64::try_from(part / whole).unwrap_or(total))
        .collect();
    let left = total.saturating_sub(shares.iter().sum());
    let mut order: Vec<_> = (0..weights.len()).collect();
    order.sort_by_key(|index| std::cmp::Reverse(parts[*index] % whole));
    for index in order.into_iter().take(usize::try_from(left).unwrap_or(0)) {
        shares[index] += 1;
    }
    shares
}

/// One territory for each county of the campaign.
fn county_nodes(sources: &NationalSources) -> Result<Vec<NodeSeed>> {
    let mut nodes = Vec::new();
    for county in sources.counties.counties() {
        let geoid = county.geoid();
        let code = geoid
            .as_str()
            .parse()
            .map_err(|_| EconomicCatalogError::Identity)?;
        nodes.push(NodeSeed {
            local_name: format!("county-{geoid}"),
            node_type: "TERRITORY".to_owned(),
            attributes: vec![attribute("territory/county-fips", code)?],
        });
    }
    Ok(nodes)
}

pub(super) fn national_seed(
    scope: &str,
    opening: &EconomicOpening,
    sources: &NationalSources,
    organizer: Option<&OrganizerConfig>,
    city_pd: Option<&CityPdConfig>,
) -> Result<GraphSeed> {
    let mut nodes = company_nodes(scope, sources.companies.as_ref(), opening)?;
    nodes.extend(county_nodes(sources)?);
    let seeks_in_place = opening.seeks_in_place();
    let pools: BTreeMap<_, _> = opening.staffing.iter().map(|r| (&r.workplace, r)).collect();
    if pools.len() != opening.staffing.len() {
        return Err(EconomicCatalogError::Opening("duplicate workplace memory"));
    }
    let mut sites = BTreeSet::new();
    for site in &opening.sites {
        if !sites.insert(&site.subject) {
            return Err(EconomicCatalogError::Identity);
        }
        let pool = pools
            .get(&site.subject)
            .ok_or(EconomicCatalogError::Opening("absent workplace memory"))?;
        let mut fields = vec![attribute(
            "business/previous-unretained-labor-hours",
            pool.previous_unretained_hours,
        )?];
        if seeks_in_place {
            // What the stop rule remembers of a workplace (PER-371): free, with nothing counted.
            for field in STANDING_FIELDS {
                fields.push(attribute(field, 0)?);
            }
        }
        nodes.push(node(scope, &site.subject, "BUSINESS", fields)?);
    }
    if sites != pools.keys().copied().collect() {
        return Err(EconomicCatalogError::Opening("extra workplace memory"));
    }
    for household in &opening.households {
        let fields = household_fields(household, sources)?;
        nodes.push(node(scope, &household.subject, "HOUSEHOLD", fields)?);
    }
    for pool in &opening.staffing {
        for member in &pool.members {
            nodes.push(node(
                scope,
                &member.subject,
                "SOCIAL_CLASS",
                vec![
                    attribute("social-class/employed-population", member.employed)?,
                    attribute("social-class/reserve-population", member.reserve)?,
                ],
            )?);
        }
    }
    append_aid_classes(scope, opening, &sources.aid, &mut nodes)?;
    let mut edges = Vec::new();
    let mut hyperedges = Vec::new();
    if let Some(config) = organizer {
        let organizer = organizer_rows(scope, opening, sources, config)?;
        nodes.extend(organizer.nodes);
        edges = organizer.edges;
        hyperedges = organizer.hyperedges;
    }
    append_layers(scope, opening, sources, &mut nodes, &mut hyperedges)?;
    if city_pd.is_some() {
        nodes.push(node(
            scope,
            &crate::national_economy::city_pd::actor_key(),
            "ORGANIZATION",
            vec![
                organization_kind("STATE_APPARATUS"),
                attribute("organization/county-fips", 26163)?,
            ],
        )?);
    }
    if sources.companies.is_some() {
        open_rosters(&mut nodes)?;
    }
    GraphSeed::try_new(nodes, edges, hyperedges).map_err(EconomicCatalogError::from)
}

/// A household's opening fields: its persons and households, and where the country has homes, whose they are,
/// and a street economy, what its rules read.
fn household_fields(
    household: &EconomicHouseholdSeed,
    sources: &NationalSources,
) -> Result<Vec<SeedAttribute>> {
    let mut fields = vec![
        attribute("household/persons", household.persons)?,
        attribute("household/households", household.households)?,
    ];
    if let Some(homes) = &sources.homes {
        fields.extend(
            homes
                .household(household.principal_id)
                .map_err(EconomicCatalogError::NationalOpening)?,
        );
    }
    if let Some(street) = &sources.street {
        fields.extend(street.household(household.principal_id));
    }
    if sources.class_hypergraph {
        fields.extend(super::prisons::household(household, sources)?);
    }
    Ok(fields)
}

/// The layers over the households: the class bodies with the regions abroad (ADR342), the homes (ADR430), the
/// nations (ADR480) and the street economy (ADR490), each where the scenario has it.
fn append_layers(
    scope: &str,
    opening: &EconomicOpening,
    sources: &NationalSources,
    nodes: &mut Vec<NodeSeed>,
    hyperedges: &mut Vec<HyperedgeSeed>,
) -> Result<()> {
    if sources.class_hypergraph {
        hyperedges.extend(super::class_graph::class_hyperedges(
            scope, opening, sources,
        )?);
        nodes.extend(super::class_graph::class_bodies(scope, opening)?);
        nodes.extend(region_nodes(scope, opening, sources)?);
        let (lands, holdings) = land_rows(scope, opening, sources)?;
        nodes.extend(lands);
        hyperedges.extend(holdings);
        nodes.extend(super::prisons::nodes(scope, sources)?);
    }
    let mut names = BTreeMap::new();
    for row in &opening.households {
        names.insert(row.principal_id, local(scope, &row.subject)?.to_owned());
    }
    let home = |principal| names.get(&principal).cloned();
    if let Some(homes) = &sources.homes {
        append(nodes, hyperedges, homes.nodes(), homes.hyperedges(home))?;
    }
    if let Some(nations) = &sources.nations {
        append(nodes, hyperedges, nations.nodes(), nations.hyperedges(home))?;
    }
    if let Some(street) = &sources.street {
        let node = street.node().map(|node| vec![node]);
        let trade = street.hyperedge(home).map(|trade| vec![trade]);
        append(nodes, hyperedges, node, trade)?;
    }
    Ok(())
}

/// One layer's nodes and what joins them.
fn append(
    nodes: &mut Vec<NodeSeed>,
    hyperedges: &mut Vec<HyperedgeSeed>,
    added: StdResult<Vec<NodeSeed>, NationalOpeningError>,
    joined: StdResult<Vec<HyperedgeSeed>, NationalOpeningError>,
) -> Result<()> {
    nodes.extend(added.map_err(EconomicCatalogError::NationalOpening)?);
    hyperedges.extend(joined.map_err(EconomicCatalogError::NationalOpening)?);
    Ok(())
}

/// The company graph's declarations hold the rosters and locals (ADR423). The engine counts them each period, so every
/// organization opens with none.
fn open_rosters(nodes: &mut [NodeSeed]) -> Result<()> {
    for node in nodes
        .iter_mut()
        .filter(|node| node.node_type == "ORGANIZATION")
    {
        node.attributes.push(attribute(roster_graph::MEMBERS, 0)?);
        // Whether an agreement with a standing partner holds is the engine's to write as each period opens.
        if [
            roster_graph::WORKPLACE_COMMITTEE,
            roster_graph::NEIGHBORHOOD,
        ]
        .contains(&node.local_name.as_str())
        {
            node.attributes
                .push(attribute(roster_graph::IN_AGREEMENT, 0)?);
        }
    }
    Ok(())
}

// Recipient classes have no fabricated staffing. Existing donor membership is
// checked against the same captured child before reusing its native node.
fn append_aid_classes(
    scope: &str,
    opening: &EconomicOpening,
    aid: &NationalAidCapture,
    nodes: &mut Vec<NodeSeed>,
) -> Result<()> {
    let staffing_keys: BTreeSet<_> = opening
        .staffing
        .iter()
        .flat_map(|pool| &pool.members)
        .map(|member| &member.subject)
        .collect();
    for child in &aid.children {
        if staffing_keys.contains(&child.class_subject) {
            let member = opening
                .staffing
                .iter()
                .flat_map(|pool| &pool.members)
                .find(|member| member.subject == child.class_subject)
                .ok_or(EconomicCatalogError::Identity)?;
            if child.employed == 0
                || member.member.household_id() != child.principal
                || member.employed != child.employed
                || member.reserve != child.reserve
            {
                return Err(EconomicCatalogError::Identity);
            }
            continue;
        }
        if child.employed != 0 || child.reserve != 0 {
            return Err(EconomicCatalogError::Identity);
        }
        nodes.push(node(
            scope,
            &child.class_subject,
            "SOCIAL_CLASS",
            vec![
                attribute("social-class/employed-population", 0)?,
                attribute("social-class/reserve-population", 0)?,
            ],
        )?);
    }
    Ok(())
}

struct OrganizerSeedRows {
    nodes: Vec<NodeSeed>,
    edges: Vec<EdgeSeed>,
    hyperedges: Vec<HyperedgeSeed>,
}
type OrganizerActor = (u64, &'static str, u64);
fn organizer_rows(
    scope: &str,
    opening: &EconomicOpening,
    sources: &NationalSources,
    config: &OrganizerConfig,
) -> Result<OrganizerSeedRows> {
    validate_organizer_seed(scope, opening, &sources.aid, config)?;
    let actors = organizer_actors(config);
    let mut nodes = organization_nodes(&actors)?;
    let names = participant_nodes(
        &sources.aid,
        sources.support_claimant.as_ref(),
        config,
        &mut nodes,
    )?;
    let hyperedges = participant_bodies(&actors, config, &names)?;
    Ok(OrganizerSeedRows {
        nodes,
        edges: ordinary_contacts(),
        hyperedges,
    })
}
fn validate_organizer_seed(
    scope: &str,
    opening: &EconomicOpening,
    aid: &NationalAidCapture,
    config: &OrganizerConfig,
) -> Result<()> {
    babylon_practice_contract::validate_organizer_config(config)
        .map_err(|_| EconomicCatalogError::Identity)?;
    if scope != crate::national_economy::NATIONAL_SCENARIO_ID
        || aid.children.len() != 3
        || config.controlled_actor_id != aid.children[0].actor
        || config.aid_bindings.len() != 2
    {
        return Err(EconomicCatalogError::Identity);
    }
    let workplace = opening
        .sites
        .iter()
        .find(|s| {
            s.processes
                .iter()
                .any(|p| p.process_id.as_bytes() == config.workplace_process_id)
        })
        .ok_or(EconomicCatalogError::Identity)?;
    if !opening
        .employment
        .iter()
        .any(|e| e.site_id == workplace.site_id && e.payee == aid.children[0].principal)
    {
        return Err(EconomicCatalogError::Identity);
    }
    for (binding, child) in config.aid_bindings.iter().zip(&aid.children[1..]) {
        if binding.partner.actor_id != child.actor
            || binding.recipient_principal_id != child.principal.as_bytes()
            || binding.social_class_target
                != babylon_kernel::content_digest::sha256_of(
                    &child
                        .class_subject
                        .canonical_bytes()
                        .map_err(|_| EconomicCatalogError::Identity)?,
                )
        {
            return Err(EconomicCatalogError::Identity);
        }
    }
    Ok(())
}
fn organizer_actors(config: &OrganizerConfig) -> Vec<OrganizerActor> {
    let mut actors = vec![
        (config.controlled_actor_id, roster_graph::COLLECTIVE, 26163),
        (
            config.workplace_partner.actor_id,
            roster_graph::WORKPLACE_COMMITTEE,
            26163,
        ),
        (
            config.neighborhood_partner.actor_id,
            roster_graph::NEIGHBORHOOD,
            26163,
        ),
        (
            config.aid_bindings[0].partner.actor_id,
            "wayne-local-aid-partners",
            26163,
        ),
        (
            config.aid_bindings[1].partner.actor_id,
            "cook-independent-solidarity-partners",
            17031,
        ),
    ];
    if let Some(hearing) = &config.hearing {
        actors.push((
            hearing.claimant_actor_id,
            crate::national_economy::organizer::CLAIMANTS_ASSEMBLY,
            26163,
        ));
    }
    actors
}
fn organization_nodes(actors: &[OrganizerActor]) -> Result<Vec<NodeSeed>> {
    let mut nodes = Vec::new();
    for (_, name, county) in actors {
        nodes.push(NodeSeed {
            local_name: (*name).into(),
            node_type: "ORGANIZATION".into(),
            attributes: vec![
                organization_kind("CIVIL_SOCIETY"),
                attribute("organization/county-fips", *county)?,
            ],
        });
    }
    Ok(nodes)
}
fn participant_nodes(
    aid: &NationalAidCapture,
    claimant: Option<&NationalSupportClaimant>,
    config: &OrganizerConfig,
    nodes: &mut Vec<NodeSeed>,
) -> Result<BTreeMap<u64, String>> {
    let mut participant_names = BTreeMap::new();
    let babylon_practice_contract::OrganizerTimeBindingMode::Household { bindings } =
        &config.time_binding
    else {
        return Err(EconomicCatalogError::Identity);
    };
    for participant in &config.participants {
        let claimant_member = config.hearing.as_ref().is_some_and(|hearing| {
            participant
                .commitments
                .iter()
                .any(|c| c.actor_id == hearing.claimant_actor_id)
        });
        let principal = if claimant_member {
            claimant.ok_or(EconomicCatalogError::Identity)?.principal
        } else {
            aid.children
                .iter()
                .find(|child| child.contributor == participant.contributor_id)
                .ok_or(EconomicCatalogError::Identity)?
                .principal
        };
        if !bindings.iter().any(|binding| {
            binding.contributor_id == participant.contributor_id
                && binding.principal_id == principal.as_bytes()
        }) {
            return Err(EconomicCatalogError::Identity);
        }
        let name = format!("organizer-contributor-{}", participant.contributor_id);
        participant_names.insert(participant.contributor_id, name.clone());
        nodes.push(NodeSeed {
            local_name: name,
            node_type: "PARTICIPANT_BODY".into(),
            attributes: vec![],
        });
    }
    Ok(participant_names)
}
fn participant_bodies(
    actors: &[OrganizerActor],
    config: &OrganizerConfig,
    participant_names: &BTreeMap<u64, String>,
) -> Result<Vec<HyperedgeSeed>> {
    let mut hyperedges = Vec::new();
    for (actor, name, _) in actors {
        let mut members = vec![MemberSeed::bare(name)];
        for participant in &config.participants {
            if participant.commitments.iter().any(|c| c.actor_id == *actor) {
                members.push(MemberSeed::bare(
                    participant_names
                        .get(&participant.contributor_id)
                        .ok_or(EconomicCatalogError::Identity)?,
                ));
            }
        }
        if members.len() < 2 {
            return Err(EconomicCatalogError::Identity);
        }
        hyperedges.push(HyperedgeSeed {
            local_name: format!("organizer-participant-body-{actor}"),
            hyperedge_type: "ORGANIZATION_BODY".into(),
            members,
            attributes: vec![],
        });
    }
    Ok(hyperedges)
}
fn ordinary_contacts() -> Vec<EdgeSeed> {
    // Initial ordinary contacts are captured routine relations. Gift consent
    // creates no contact/agreement with an independent aid partner.
    [
        roster_graph::WORKPLACE_COMMITTEE,
        roster_graph::NEIGHBORHOOD,
    ]
    .into_iter()
    .map(|target| EdgeSeed {
        edge_type: "CONTACT".into(),
        source: roster_graph::COLLECTIVE.into(),
        target: target.into(),
        strength: SeedValue::Integer(1),
        attributes: vec![],
    })
    .collect()
}

#[cfg(test)]
mod organizer_seed_tests {
    use super::*;
    use crate::identity::CampaignId;
    use crate::michigan_defines::MichiganDefines;
    use babylon_graph::hypergraph_store::HypergraphStore;
    use uuid::Uuid;
    #[test]
    fn shared_contributor_bodies_load_as_native_public_incidence_without_extra_people() {
        let defines = MichiganDefines::parse(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/scenarios/michigan/defines.toml"
        )))
        .expect("the authored literal parses as the declared type");
        let mut config = crate::organizer_content::config(
            CampaignId::from_uuid(Uuid::from_u128(26163)),
            &defines.organizer,
            [7; 32],
        )
        .expect("the fixture call `config` succeeds for the authored inputs");
        let actors = [
            (1, "wayne-organizing-collective", 26163),
            (2, "wayne-workplace-committee", 26163),
            (3, "wayne-neighborhood-contact-group", 26163),
            (4, "wayne-local-aid-partners", 26163),
            (5, "cook-independent-solidarity-partners", 17031),
        ];
        let promises = [vec![1, 2], vec![3, 4], vec![5]];
        let mut names = BTreeMap::new();
        let mut nodes = organization_nodes(&actors)
            .expect("the fixture call `organization_nodes` succeeds for the authored inputs");
        for (participant, actors) in config.participants.iter_mut().zip(promises) {
            participant.commitments = actors
                .into_iter()
                .map(
                    |actor_id| babylon_practice_contract::OrganizerContribution {
                        actor_id,
                        hours: 2,
                    },
                )
                .collect();
            let name = format!("organizer-contributor-{}", participant.contributor_id);
            names.insert(participant.contributor_id, name.clone());
            nodes.push(NodeSeed {
                local_name: name,
                node_type: "PARTICIPANT_BODY".into(),
                attributes: vec![],
            });
        }
        let bodies = participant_bodies(&actors, &config, &names)
            .expect("the fixture call `participant_bodies` succeeds for the authored inputs");
        assert_eq!(bodies.len(), 5);
        assert!(bodies.iter().all(|body| body.members.len() == 2));
        let occurrences = names
            .values()
            .map(|name| {
                bodies
                    .iter()
                    .filter(|body| body.members.iter().any(|m| &m.local_name == name))
                    .count()
            })
            .collect::<Vec<_>>();
        assert_eq!(occurrences, vec![2, 2, 1]);
        assert_eq!(
            nodes
                .iter()
                .filter(|node| node.node_type == "PARTICIPANT_BODY")
                .count(),
            3
        );
        assert!(nodes.iter().all(|node| !node
            .attributes
            .iter()
            .any(|a| a.field.starts_with("social-class/"))));
        let contacts = ordinary_contacts();
        assert_eq!(contacts.len(), 2);
        assert!(contacts
            .iter()
            .all(|edge| edge.target != "wayne-local-aid-partners"
                && edge.target != "cook-independent-solidarity-partners"));
        let seed = GraphSeed::try_new(nodes, contacts, bodies)
            .expect("the authored fixture satisfies the constructor invariants");
        let mut store = HypergraphStore::new();
        let loaded = babylon_bsl::scenario_seed::load_scenario_with_seed(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../content/scenarios/national/structure.bscn"
            )),
            None,
            &seed,
            &mut store,
        )
        .expect("the authored scenario compiles with its seed");
        assert_eq!(loaded.id, crate::national_economy::NATIONAL_SCENARIO_ID);
        let missing = BTreeMap::new();
        assert!(matches!(
            participant_bodies(&actors, &config, &missing),
            Err(EconomicCatalogError::Identity)
        ));
    }
}
