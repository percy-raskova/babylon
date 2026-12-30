//! Aggregate resident/workplace opening assignments, not simulated individuals.
use super::{technique, ActorContext, Builder, NationalOpeningError, Result};
use crate::economic_catalog::{
    CommodityAmount, EconomicHouseholdSeed, EconomicSiteSeed, EconomicSiteSource,
    HouseholdTemplateId, MerchantSeed, OpeningCommodityStock, ProcessInstallation,
};
use crate::national_counties::NationalCountyReference;
use crate::national_economy::grain::OpeningHouseholdAllocation;
use crate::national_economy::{GameWages, ResidentWorkplaceSource, ResidentWorkplaceTarget};
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::national_resident_allocation::{ResidentAttendanceMode, ResidentWorkplaceAllocation};

use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::EconomicLocation;

use crate::economic_catalog::EconomicOpening;
use crate::economic_catalog::HandlingRequirement;
use crate::national_economy;
use crate::national_economy::grain::ReservePosition;
use crate::national_resident_allocation::AllocationError;
use crate::national_resident_allocation::AssignedResidentWorkplace;
use babylon_kernel::content_digest;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::{
    CommodityKind, CorridorId, EmploymentTerms, HouseholdKind, HouseholdNeedBasis,
    LaborCompensation, LogisticsNodeId, MerchantRole, ProcessId, SiteId, StaffingPolicy,
    StaffingWorkSource,
};
use std::collections::BTreeMap;

/// The name of a county's workplace. The game names it in words; the shipped ten-trade world keeps the bytes its
/// saved games open as.
fn workplace_label(
    trades: TradeSet,
    target: &ResidentWorkplaceTarget,
    county_name: &str,
) -> String {
    if trades == TradeSet::Twelve {
        let trade = target.function.label();
        // A county holds one such place beside the private workplaces of the same trade.
        let owner = if target.source == ResidentWorkplaceSource::HouseholdEnterprise {
            "households' own"
        } else {
            target.ownership.words()
        };
        // One place stands for every county of a freight area whose share of people out of work lies on the same
        // side of the area's. The county is the area's hub.
        let counties = match &target.source {
            ResidentWorkplaceSource::Representative(key) => match key.position {
                ReservePosition::NoLaborForce => ", where nobody works",
                ReservePosition::BelowCellReserveRate => ", where fewer are out of work",
                ReservePosition::AtCellReserveRate | ReservePosition::WholeCell => "",
                ReservePosition::AboveCellReserveRate => ", where more are out of work",
            },
            _ => "",
        };
        format!("{county_name}: {trade} ({owner}{counties})")
    } else if let ResidentWorkplaceSource::Representative(key) = &target.source {
        format!(
            "representative {} — {county_name}/{:?}",
            target.function.source_key(),
            key.position
        )
    } else {
        format!(
            "{county_name}: {} ({})",
            target.function.source_key(),
            target.ownership.source_code()
        )
    }
}

pub(super) fn domestic(
    builder: &mut Builder<'_>,
    counties: &NationalCountyReference,
    allocation: &ResidentWorkplaceAllocation,
    household_budgets: &[OpeningHouseholdAllocation],
) -> Result<()> {
    domestic_households(builder, household_budgets)?;
    for row in &allocation.workplaces {
        let target = &row.target;
        let employed = row.members.iter().try_fold(0_u64, |n, member| {
            n.checked_add(member.seed.employed)
                .ok_or(NationalOpeningError::Arithmetic)
        })?;
        let force = row.members.iter().try_fold(0_u64, |n, member| {
            n.checked_add(member.seed.member.labor_force())
                .ok_or(NationalOpeningError::Arithmetic)
        })?;
        let employee_persons = row
            .members
            .iter()
            .filter(|m| m.mode == ResidentAttendanceMode::Employee)
            .try_fold(0_u64, |n, member| {
                n.checked_add(member.seed.employed)
                    .ok_or(NationalOpeningError::Arithmetic)
            })?;
        let source = match &target.source {
            ResidentWorkplaceSource::Qcew(key) => EconomicSiteSource::Qcew(*key),
            ResidentWorkplaceSource::Representative(_) => EconomicSiteSource::Designed {
                source_ownership: Some(target.ownership),
                key: format!(
                    "representative-{}",
                    content_digest::base32(&target.site_id.as_bytes())
                ),
            },
            ResidentWorkplaceSource::HouseholdEnterprise => EconomicSiteSource::Designed {
                source_ownership: None,
                key: "household-enterprise".into(),
            },
            ResidentWorkplaceSource::ResidentEmployerFallback => EconomicSiteSource::Designed {
                source_ownership: None,
                key: format!("resident-employer-{}", target.ownership.source_code()),
            },
        };
        let EconomicLocation::County(county) = target.location else {
            return Err(NationalOpeningError::SourceScope);
        };
        let county_name = counties
            .county(county.geoid())
            .map_err(|_| NationalOpeningError::SourceScope)?
            .name();
        let label = workplace_label(builder.policy.trades, target, county_name);
        let context = ActorContext {
            site_id: target.site_id,
            function: target.function,
            source_ownership: if matches!(
                target.source,
                ResidentWorkplaceSource::Representative(_) | ResidentWorkplaceSource::Qcew(_)
            ) {
                Some(target.ownership)
            } else {
                None
            },
            location: target.location,
            employed,
            employee_persons,
            force,
            wage: site_wage(builder, target.site_id)?,
            price_scale_bps: 10_000,
            planned_batches: 0,
            process_id: None,
        };
        site(builder, context, target.workplace.clone(), source, label)?;
        employment(builder, row)?;
    }
    builder.opening.staffing = allocation
        .staffing_seeds(|target| {
            let actor = builder
                .actors
                .get(&target.site_id)
                .ok_or(AllocationError::Identity)?;
            let work_sources = sources(actor);
            let previous = actor
                .employed
                .checked_mul(builder.policy.work_hours_per_person)
                .ok_or(AllocationError::Arithmetic)?;
            Ok((
                builder.labor_unit,
                StaffingPolicy::one_period(builder.policy.work_hours_per_person)
                    .map_err(|_| AllocationError::Policy)?,
                previous,
                work_sources,
            ))
        })
        .map_err(NationalOpeningError::Workforce)?;
    Ok(())
}

/// The wage a domestic site pays: the scenario's one wage (schema 7 and earlier), or the observed
/// wage of its trade and place.
fn site_wage(builder: &Builder<'_>, site: SiteId) -> Result<Currency> {
    match builder.policy.wages {
        GameWages::Single(wage) => Ok(wage),
        GameWages::Observed => builder
            .workplace_wages
            .get(&site)
            .copied()
            .ok_or(NationalOpeningError::Policy),
    }
}

fn employment(builder: &mut Builder<'_>, row: &AssignedResidentWorkplace) -> Result<()> {
    let wage = builder
        .actors
        .get(&row.target.site_id)
        .ok_or(NationalOpeningError::Identity)?
        .wage;
    for member in &row.members {
        let compensation = match member.mode {
            ResidentAttendanceMode::Employee => LaborCompensation::Wage(wage),
            ResidentAttendanceMode::WorkingOwner => LaborCompensation::WorkingOwner,
            ResidentAttendanceMode::UnpaidFamily => LaborCompensation::UnpaidFamily,
        };
        builder.opening.employment.push(EmploymentTerms {
            member_id: member.seed.member.member_id(),
            site_id: row.target.site_id,
            unit_id: builder.labor_unit,
            payee: member.seed.member.household_id(),
            compensation,
        });
    }
    Ok(())
}

pub(super) fn sources(actor: &ActorContext) -> Vec<StaffingWorkSource> {
    actor.process_id.map_or_else(
        || vec![StaffingWorkSource::MerchantHandling(actor.site_id)],
        |process| vec![StaffingWorkSource::Production(process)],
    )
}

pub(super) fn household(
    builder: &mut Builder<'_>,
    location: EconomicLocation,
    budget: HouseholdBudgetKey,
    persons: u64,
    households: u64,
    price_scale_bps: u16,
) -> Result<()> {
    household_identity(
        builder,
        location,
        budget,
        persons,
        households,
        price_scale_bps,
        (
            national_economy::household_principal(location, budget),
            subject(location, &format!("household-{}", budget.label())),
        ),
    )
}
pub(super) fn household_identity(
    builder: &mut Builder<'_>,
    location: EconomicLocation,
    budget: HouseholdBudgetKey,
    persons: u64,
    households: u64,
    price_scale_bps: u16,
    identity: (FinalDemandPrincipalId, StableElementKey),
) -> Result<()> {
    let kind = if budget == HouseholdBudgetKey::CollectiveResidence {
        HouseholdKind::CollectiveResidence
    } else {
        HouseholdKind::Ordinary
    };
    if !kind.admits_counts(persons, households) {
        return Err(NationalOpeningError::MissingObservation);
    }
    let mut stock = vec![];
    let mut period_needs_cost = Currency::from_micro_units(0);
    for need in &builder.policy.household_needs {
        let (basis, per) = super::technique::need_row(builder, location, kind, need)?;
        if kind == HouseholdKind::CollectiveResidence && basis == HouseholdNeedBasis::Households {
            continue;
        }
        let good = builder.commodity(&need.key)?;
        let units = super::quantity(
            match basis {
                HouseholdNeedBasis::Persons => persons,
                HouseholdNeedBasis::Households => households,
            },
            per,
        )?;
        let price = good
            .price
            .as_ref()
            .ok_or(NationalOpeningError::Policy)?
            .scaled(price_scale_bps)
            .map_err(|_| NationalOpeningError::Arithmetic)?
            .opening;
        period_needs_cost = super::sum_amount(period_needs_cost, super::amount(units, price)?)?;
        if matches!(good.kind, CommodityKind::Storable { .. }) {
            stock.push(OpeningCommodityStock {
                amount: CommodityAmount {
                    good_id: good.good_id,
                    unit_id: good.unit_id,
                    quantity: super::quantity(units, builder.policy.opening_pantry_periods)?,
                },
                total_cost: super::amount(
                    super::quantity(units, builder.policy.opening_pantry_periods)?,
                    price,
                )?,
            });
        }
    }
    let (principal_id, subject) = identity;
    let template = super::technique::template_at(
        builder,
        location,
        kind,
        HouseholdTemplateId(if kind == HouseholdKind::CollectiveResidence {
            2
        } else {
            1
        }),
    );
    if builder
        .household_keys
        .insert(principal_id, budget)
        .is_some()
    {
        return Err(NationalOpeningError::Identity);
    }
    builder.opening.households.push(EconomicHouseholdSeed {
        kind,
        principal_id,
        subject,
        location,
        persons,
        households,
        template,
        opening_stock: stock,
        opening_cash: super::amount(builder.policy.working_capital_periods, period_needs_cost)?,
    });
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum HouseholdEndowment {
    Transfer,
    RetainAtParent,
}

/// Debit the most recently appended child from its source parent.
pub(super) fn debit_household_parent(
    builder: &mut Builder<'_>,
    parent_principal: FinalDemandPrincipalId,
    endowment: HouseholdEndowment,
) -> Result<()> {
    let (child, preceding) = builder
        .opening
        .households
        .split_last_mut()
        .ok_or(NationalOpeningError::Identity)?;
    let parent = preceding
        .iter_mut()
        .find(|row| row.principal_id == parent_principal && row.location == child.location)
        .ok_or(NationalOpeningError::Identity)?;
    parent.persons = parent
        .persons
        .checked_sub(child.persons)
        .ok_or(NationalOpeningError::SourceScope)?;
    parent.households = parent
        .households
        .checked_sub(child.households)
        .ok_or(NationalOpeningError::SourceScope)?;
    if !parent.kind.admits_counts(parent.persons, parent.households) {
        return Err(NationalOpeningError::SourceScope);
    }
    if matches!(endowment, HouseholdEndowment::Transfer) {
        parent.opening_cash = parent
            .opening_cash
            .checked_sub(child.opening_cash)
            .map_err(|_| NationalOpeningError::Arithmetic)?;
        for stock in &child.opening_stock {
            let target = parent
                .opening_stock
                .iter_mut()
                .find(|s| {
                    s.amount.good_id == stock.amount.good_id
                        && s.amount.unit_id == stock.amount.unit_id
                })
                .ok_or(NationalOpeningError::Identity)?;
            target.amount.quantity = target
                .amount
                .quantity
                .checked_sub(stock.amount.quantity)
                .ok_or(NationalOpeningError::Arithmetic)?;
            target.total_cost = target
                .total_cost
                .checked_sub(stock.total_cost)
                .map_err(|_| NationalOpeningError::Arithmetic)?;
        }
    } else {
        child.opening_cash = Currency::from_micro_units(0);
        for stock in &mut child.opening_stock {
            stock.amount.quantity = 0;
            stock.total_cost = Currency::from_micro_units(0);
        }
    }
    Ok(())
}

pub(super) fn site(
    builder: &mut Builder<'_>,
    mut context: ActorContext,
    subject: StableElementKey,
    source: EconomicSiteSource,
    label: String,
) -> Result<()> {
    let logistics_node_id = *builder
        .logistics_nodes
        .get(&context.location)
        .ok_or(NationalOpeningError::SourceScope)?;
    let mut processes = vec![];
    let mut opening_stock = vec![];
    let mut inputs_cost = Currency::from_micro_units(0);
    let merchant = if context.function == EconomicFunction::DistributionTransport {
        let mut capacity = b"NationalMerchantHandlingV1\0".to_vec();
        capacity.extend_from_slice(&context.site_id.as_bytes());
        Some(MerchantSeed {
            role: MerchantRole::Retail,
            capacity_id: CorridorId::from_bytes(content_digest::sha256_of(&capacity)),
            labor_unit_id: builder.labor_unit,
            handling: handling_requirements(builder)?,
        })
    } else {
        let (installation, cost) = process(builder, &mut context, &mut opening_stock)?;
        processes.push(installation);
        inputs_cost = cost;
        None
    };
    let wages = super::amount(
        super::quantity(
            context.employee_persons,
            builder.policy.work_hours_per_person,
        )?,
        context.wage,
    )?;
    let opening_cash = super::amount(
        builder.policy.working_capital_periods,
        super::sum_amount(wages, inputs_cost)?,
    )?;
    let opening_cash = if let Some(endowment) = builder.endowments.get(&context.site_id) {
        opening_stock.clone_from(&endowment.opening_stock);
        Currency::from_micro_units(endowment.opening_cash_micros)
    } else {
        opening_cash
    };
    builder.add_site(
        context.clone(),
        EconomicSiteSeed {
            site_id: context.site_id,
            label,
            function: context.function,
            subject,
            location: context.location,
            logistics_node_id,
            source,
            processes,
            merchant,
            opening_stock,
            opening_cash,
        },
    )
}

fn process(
    builder: &Builder<'_>,
    context: &mut ActorContext,
    opening_stock: &mut Vec<OpeningCommodityStock>,
) -> Result<(ProcessInstallation, Currency)> {
    let mut inputs_cost = Currency::from_micro_units(0);
    let recipe = builder
        .policy
        .recipes
        .get(&context.function)
        .ok_or(NationalOpeningError::Policy)?;
    let hours = technique::hours(builder, context.function, context.location)?;
    context.planned_batches = if let Some(endowment) = builder.endowments.get(&context.site_id) {
        endowment.batches
    } else {
        super::quantity(context.employed, builder.policy.work_hours_per_person)? / hours
    };
    let mut identity = b"NationalProcessV1\0".to_vec();
    identity.extend_from_slice(&context.site_id.as_bytes());
    let process_id = ProcessId::from_bytes(content_digest::sha256_of(&identity));
    context.process_id = Some(process_id);
    let output_units = super::quantity(context.planned_batches, recipe.output_units_per_batch)?;
    let finished = super::stock_for(
        output_units,
        builder.policy.finished_stock_bps(context.function),
    )?;
    let output = builder.commodity(&recipe.output)?;
    let stored_output = matches!(output.kind, CommodityKind::Storable { .. });
    let installation = ProcessInstallation {
        process_id,
        recipe: technique::recipe_id(builder.policy, context.function, context.location)?,
        planned_batches: context.planned_batches,
        output_buffer: if stored_output { finished } else { 0 },
    };
    for (key, coefficient) in &recipe.inputs {
        let good = builder.commodity(key)?;
        let needed = super::quantity(context.planned_batches, *coefficient)?;
        if let Some(price) = &good.price {
            let price = price
                .scaled(context.price_scale_bps)
                .map_err(|_| NationalOpeningError::Arithmetic)?
                .opening;
            inputs_cost = super::sum_amount(inputs_cost, super::amount(needed, price)?)?;
        }
        if matches!(good.kind, CommodityKind::Storable { .. }) {
            let units = if key == "resource_deposit" {
                super::quantity(needed, builder.policy.resource_reserve_output_periods)?
            } else {
                super::stock_for(
                    needed,
                    builder.policy.supplies_target_bps(context.function, key),
                )?
            };
            opening_stock.push(stock(builder, key, units, context.price_scale_bps)?);
        }
    }
    if stored_output {
        opening_stock.push(stock(
            builder,
            &recipe.output,
            finished,
            context.price_scale_bps,
        )?);
    }

    Ok((installation, inputs_cost))
}

pub(super) fn stock(
    builder: &Builder<'_>,
    key: &str,
    units: u64,
    price_scale_bps: u16,
) -> Result<OpeningCommodityStock> {
    let good = builder.commodity(key)?;
    let cost = match &good.price {
        Some(price) => super::amount(
            units,
            price
                .scaled(price_scale_bps)
                .map_err(|_| NationalOpeningError::Arithmetic)?
                .opening,
        )?,
        None => Currency::from_micro_units(0),
    };
    Ok(OpeningCommodityStock {
        amount: CommodityAmount {
            good_id: good.good_id,
            unit_id: good.unit_id,
            quantity: units,
        },
        total_cost: cost,
    })
}

pub(super) fn subject(location: EconomicLocation, prefix: &str) -> StableElementKey {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let encoded: String = location
        .canonical_bytes()
        .into_iter()
        .flat_map(|byte| {
            [
                char::from(HEX[usize::from(byte >> 4)]),
                char::from(HEX[usize::from(byte & 15)]),
            ]
        })
        .collect();
    StableElementKey::Node {
        scenario: crate::national_economy::NATIONAL_SCENARIO_ID.into(),
        local_name: format!("{}-{encoded}", prefix.replace('_', "-")),
    }
}
pub(super) fn node_id(source: &str) -> LogisticsNodeId {
    let mut bytes = b"NationalLogisticsNodeV1\0".to_vec();
    bytes.extend_from_slice(source.as_bytes());
    LogisticsNodeId::from_bytes(content_digest::sha256_of(&bytes))
}

/// One handling row for each shop good: every storable good a need or a want names.
pub(super) fn handling_requirements(builder: &Builder<'_>) -> Result<Vec<HandlingRequirement>> {
    super::templates::shop_goods(builder.policy)?
        .into_iter()
        .map(|(key, handling)| {
            let good = builder.commodity(&key)?;
            Ok(HandlingRequirement {
                good_id: good.good_id,
                unit_id: good.unit_id,
                hours_per_unit: handling.hours,
                units: handling.units,
            })
        })
        .collect()
}

/// National authoring guard: no graph member force is funded by invented residents.
pub(super) fn validate_people(opening: &EconomicOpening) -> Result<()> {
    let households: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h))
        .collect();
    if households.len() != opening.households.len() {
        return Err(NationalOpeningError::Identity);
    }
    let mut forces = BTreeMap::<_, u64>::new();
    for member in opening.staffing.iter().flat_map(|pool| &pool.members) {
        let household = households
            .get(&member.member.household_id())
            .ok_or(NationalOpeningError::Identity)?;
        if member.member.residence() != household.location {
            return Err(NationalOpeningError::SourceScope);
        }
        let force = forces.entry(household.principal_id).or_default();
        *force = force
            .checked_add(member.member.labor_force())
            .ok_or(NationalOpeningError::Arithmetic)?;
        if *force > household.persons {
            return Err(NationalOpeningError::Workforce(
                AllocationError::PopulationControl,
            ));
        }
    }
    Ok(())
}

fn domestic_households(
    builder: &mut Builder<'_>,
    household_budgets: &[OpeningHouseholdAllocation],
) -> Result<()> {
    for household in household_budgets {
        let budget = &household.margins;
        if household.domain.representative.is_some() {
            builder
                .eligible_overrides
                .insert(household.principal, household.time.eligible_16_plus);
            household_identity(
                builder,
                household.domain.location,
                budget.key,
                budget.persons,
                budget.households,
                10_000,
                (household.principal, household.subject.clone()),
            )?;
        } else {
            super::aid::households(
                builder,
                household.domain.location,
                budget.key,
                budget.persons,
                budget.households,
                10_000,
            )?;
        }
    }
    Ok(())
}
