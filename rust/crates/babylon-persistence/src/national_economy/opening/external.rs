//! Bounded world cohorts. Trade dollars create neither people nor capacity.
use super::{actors, ActorContext, Builder, NationalOpeningError, Result};
use crate::economic_catalog::{
    EconomicSiteSource, ResidentStaffingMemberSeed, ResidentStaffingPoolSeed,
};
use crate::national_economy::{GameProfile, GameProfileWage};
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::world_reference::WorldReference;

use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart, UsDependency};

use crate::national_economy;
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    EmploymentTerms, LaborCompensation, SiteId, StaffingMemberBinding, StaffingMemberId,
    StaffingPolicy, StaffingPoolBinding, StaffingPoolId,
};

pub(super) fn world(builder: &mut Builder<'_>, source: &WorldReference) -> Result<()> {
    for counterpart in ForeignCounterpart::ALL {
        let profile = builder
            .policy
            .counterparts
            .get(&counterpart)
            .ok_or(NationalOpeningError::Policy)?
            .clone();
        let persons = source.counterpart(counterpart).population().known_persons();
        add(
            builder,
            EconomicLocation::Foreign(counterpart),
            persons,
            &profile,
            counterpart.as_str(),
        )?;
    }
    for dependency in UsDependency::ALL {
        let persons = source
            .dependency(dependency)
            .population()
            .persons()
            .unwrap_or(builder.policy.dependency.missing_population_game_persons);
        let profile = builder.policy.dependency.profile.clone();
        add(
            builder,
            EconomicLocation::Dependency(dependency),
            persons,
            &profile,
            source.dependency(dependency).name(),
        )?;
    }
    Ok(())
}

fn add(
    builder: &mut Builder<'_>,
    location: EconomicLocation,
    persons: u64,
    profile: &GameProfile,
    label: &str,
) -> Result<()> {
    let counts = profile
        .opening_counts(persons)
        .map_err(|_| NationalOpeningError::Policy)?;
    let owners = owning_class(builder, counts.persons, counts.households)?;
    actors::household(
        builder,
        location,
        HouseholdBudgetKey::PooledExternal,
        counts.persons - owners.0,
        counts.households - owners.1,
        profile.price_scale_bps,
    )?;
    if owners.1 > 0 {
        actors::household(
            builder,
            location,
            HouseholdBudgetKey::NoEarnerOwner,
            owners.0,
            owners.1,
            profile.price_scale_bps,
        )?;
    }
    let functions = builder.policy.trades.functions();
    let weights = profile.function_weights_bps.as_slice();
    if weights.len() != functions.len() {
        return Err(NationalOpeningError::Policy);
    }
    let mut employed = partition(counts.employed, weights)?;
    if builder.policy.trades == TradeSet::Twelve {
        staff(&mut employed);
    }
    let reserve = partition(counts.reserve, weights)?;
    for (index, function) in functions.iter().copied().enumerate() {
        let mut identity = b"NationalExternalSiteV1\0".to_vec();
        identity.extend_from_slice(&location.canonical_bytes());
        identity.extend_from_slice(function.source_key().as_bytes());
        let site_id = SiteId::from_bytes(content_digest::sha256_of(&identity));
        let workforce = employed[index]
            .checked_add(reserve[index])
            .ok_or(NationalOpeningError::Arithmetic)?;
        let wage = super::technique::periphery_wage(
            builder,
            function,
            location,
            foreign_wage(builder, profile, function)?,
        )?;
        let context = ActorContext {
            site_id,
            function,
            source_ownership: None,
            location,
            employed: employed[index],
            employee_persons: employed[index],
            force: workforce,
            wage,
            price_scale_bps: profile.price_scale_bps,
            planned_batches: 0,
            process_id: None,
        };
        let subject = actors::subject(location, function.source_key());
        // In words where the game plays, as `actors::domestic` names a county's.
        let trade = if builder.policy.trades == TradeSet::Twelve {
            function.label()
        } else {
            function.source_key()
        };
        actors::site(
            builder,
            context,
            subject.clone(),
            EconomicSiteSource::Designed {
                source_ownership: None,
                key: "bounded-counterpart-function".into(),
            },
            format!("{label}: {trade}"),
        )?;
        staffing(builder, site_id, subject, employed[index], reserve[index])?;
    }
    Ok(())
}

/// The persons and households of a place's owners under `[abroad] owning_class` (PER-378): the policy's
/// `private_owner_households_bps` of its households, rounded down, and the same share of its persons, rounded
/// down; none where the switch is off or where the share leaves the pooled household with no household or with
/// fewer persons than its workforce needs. Owners work no shift: the workforce stays in the pooled household.
fn owning_class(builder: &Builder<'_>, persons: u64, households: u64) -> Result<(u64, u64)> {
    if !builder.policy.abroad_owning_class {
        return Ok((0, 0));
    }
    let share = u128::from(builder.policy.households.private_owner_households_bps);
    let owner_households = u64::try_from(u128::from(households) * share / 10_000)
        .map_err(|_| NationalOpeningError::Arithmetic)?;
    let owner_persons = u64::try_from(u128::from(persons) * share / 10_000)
        .map_err(|_| NationalOpeningError::Arithmetic)?;
    if owner_households == 0
        || owner_persons < owner_households
        || owner_households >= households
        || owner_persons >= persons
    {
        return Ok((0, 0));
    }
    Ok((owner_persons, owner_households))
}

/// A foreign region or dependency pays a designed wage per hour (schema 7 and earlier), or, in
/// trade `f`, `floor(national_wage(f) x bps / 10_000)` (schema 8); a result of 0 is refused.
fn foreign_wage(
    builder: &Builder<'_>,
    profile: &GameProfile,
    function: EconomicFunction,
) -> Result<Currency> {
    match profile.wage {
        GameProfileWage::PerHour(wage) => Ok(wage),
        GameProfileWage::FractionOfUnitedStates { bps } => {
            let national = builder
                .pay
                .ok_or(NationalOpeningError::Policy)?
                .national_wage(function);
            let micro = national
                .micro_units()
                .checked_mul(i128::from(bps))
                .ok_or(NationalOpeningError::Arithmetic)?
                / 10_000;
            if micro <= 0 {
                return Err(NationalOpeningError::Policy);
            }
            Ok(Currency::from_micro_units(micro))
        }
    }
}

fn staffing(
    builder: &mut Builder<'_>,
    site: SiteId,
    workplace: StableElementKey,
    employed: u64,
    reserve: u64,
) -> Result<()> {
    let context = builder
        .actors
        .get(&site)
        .ok_or(NationalOpeningError::Identity)?;
    let mut pool_bytes = b"NationalStaffingPoolV1\0".to_vec();
    pool_bytes.extend_from_slice(&site.as_bytes());
    let pool = StaffingPoolBinding::try_new(
        StaffingPoolId::from_bytes(content_digest::sha256_of(&pool_bytes)),
        site,
        builder.labor_unit,
        context.force,
        StaffingPolicy::one_period(builder.policy.work_hours_per_person)
            .map_err(|_| NationalOpeningError::Policy)?,
        actors::sources(context),
    )
    .map_err(|_| NationalOpeningError::Policy)?;
    let mut members = vec![];
    if context.force > 0 {
        let principal = national_economy::household_principal(
            context.location,
            HouseholdBudgetKey::PooledExternal,
        );
        let mut bytes = b"NationalExternalWorkforceV2\0".to_vec();
        bytes.extend_from_slice(&site.as_bytes());
        bytes.extend_from_slice(&principal.as_bytes());
        let identity = content_digest::sha256_of(&bytes);
        let member = StaffingMemberBinding::try_new(
            StaffingMemberId::from_bytes(identity),
            principal,
            context.location,
            context.force,
        )
        .map_err(|_| NationalOpeningError::Policy)?;
        // A full base32 identity preserves every digest bit within the graph's name bound.
        let subject = StableElementKey::Node {
            scenario: crate::national_economy::NATIONAL_SCENARIO_ID.into(),
            local_name: format!("member-{}", content_digest::base32(&identity)),
        };
        builder.opening.employment.push(EmploymentTerms {
            member_id: member.member_id(),
            site_id: site,
            unit_id: builder.labor_unit,
            payee: member.household_id(),
            compensation: LaborCompensation::Wage(context.wage),
        });
        members.push(ResidentStaffingMemberSeed {
            subject,
            member,
            employed,
            reserve,
        });
    }
    builder.opening.staffing.push(ResidentStaffingPoolSeed {
        workplace,
        pool,
        previous_unretained_hours: super::quantity(employed, builder.policy.work_hours_per_person)?,
        members,
    });
    Ok(())
}

/// Schema 8: one person at work for every trade that the apportionment left with nobody, each taken from the
/// trade that then has the most at work (a tie to the trade first in the order) while that trade has two or more.
/// A place abroad buys in its own place: a household each period service (`markets::households`, which refuses an
/// opening where one has nobody at work) and its shop each good it does not take from the country. A place too
/// small for its mix of jobs to reach every trade is staffed so: the dependency with no observed residents opens
/// with 19 persons at work, and its mix by hours gives none to consumer goods, energy, extraction or leisure. A
/// larger place has someone in every trade by its mix and is left as written. Where nobody can be spared the
/// place is left as it is, and the opening is refused where its households are wired.
///
/// Staffed so, a place is lawful and may still make next to nothing: a trade whose batch takes more hours than
/// its persons work plans no batch, and a service is served only by a provider that plans one
/// (`babylon-material-circuit`, `services/close.rs` `allocate`). In the rebuilt scenario the place of 50 is so
/// for energy, and most recipes take utility: it is a placeholder, not a working place.
fn staff(employed: &mut [u64]) {
    for index in 0..employed.len() {
        if employed[index] > 0 {
            continue;
        }
        let Some(most) = (0..employed.len())
            .filter(|at| employed[*at] >= 2)
            .max_by(|a, b| employed[*a].cmp(&employed[*b]).then(b.cmp(a)))
        else {
            return;
        };
        employed[most] -= 1;
        employed[index] += 1;
    }
}

/// Exact apportionment over any number of trades. Remainder ties follow the captured source-key order.
fn partition(persons: u64, weights: &[u16]) -> Result<Vec<u64>> {
    if weights.iter().map(|w| u64::from(*w)).sum::<u64>() != 10_000 {
        return Err(NationalOpeningError::Policy);
    }
    let mut allocated = vec![0_u64; weights.len()];
    let mut residuals = Vec::with_capacity(weights.len());
    let mut assigned = 0_u64;
    for (i, weight) in weights.iter().enumerate() {
        let numerator = u128::from(persons) * u128::from(*weight);
        allocated[i] =
            u64::try_from(numerator / 10_000).map_err(|_| NationalOpeningError::Arithmetic)?;
        assigned = assigned
            .checked_add(allocated[i])
            .ok_or(NationalOpeningError::Arithmetic)?;
        residuals.push((i, numerator % 10_000));
    }
    residuals.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let missing = persons
        .checked_sub(assigned)
        .ok_or(NationalOpeningError::Arithmetic)?;
    let missing = usize::try_from(missing).map_err(|_| NationalOpeningError::Arithmetic)?;
    if missing > residuals.len() {
        return Err(NationalOpeningError::Arithmetic);
    }
    for (i, _) in residuals.into_iter().take(missing) {
        allocated[i] = allocated[i]
            .checked_add(1)
            .ok_or(NationalOpeningError::Arithmetic)?;
    }
    Ok(allocated)
}

#[cfg(test)]
mod tests {
    use super::{partition, staff};

    #[test]
    fn a_small_place_has_someone_in_every_trade() {
        // The dependency's mix of jobs by hours (27 November), in the policy's order of the twelve trades.
        let hours = [1644, 310, 658, 222, 1930, 70, 49, 226, 3791, 9, 406, 685];
        // The dependency with no observed residents: 50 game residents, 19 of them at work. Consumer goods,
        // energy and extraction take one each from household services, then leisure from distribution, which
        // ties with household services at 4 and comes first.
        let mut small = partition(19, &hours).expect("the weights sum to 10,000");
        assert_eq!(small, [3, 1, 1, 0, 4, 0, 0, 1, 7, 0, 1, 1]);
        staff(&mut small);
        assert_eq!(small, [3, 1, 1, 1, 3, 1, 1, 1, 4, 1, 1, 1]);
        // The smallest observed dependency, the Northern Mariana Islands with 17,932 at work, has someone
        // in every trade by its mix and is left as written.
        let mut large = partition(17_932, &hours).expect("the weights sum to 10,000");
        let written = large.clone();
        staff(&mut large);
        assert_eq!(large, written);
        assert!(large.iter().all(|at_work| *at_work > 0));
        // A trade is never emptied to fill another: with nobody to spare the place stays as it is.
        let mut none_to_spare = vec![1, 0, 1];
        staff(&mut none_to_spare);
        assert_eq!(none_to_spare, [1, 0, 1]);
        let mut one_to_spare = vec![2, 0, 0];
        staff(&mut one_to_spare);
        assert_eq!(one_to_spare, [1, 1, 0]);
    }

    #[test]
    fn partition_keeps_its_rule() {
        let ten = [1200, 300, 1000, 1200, 800, 1800, 800, 2000, 600, 300];
        assert_eq!(
            partition(1000, &ten),
            Ok(vec![120, 30, 100, 120, 80, 180, 80, 200, 60, 30])
        );
        // One person over: the largest remainder (2,000 of the eighth weight) takes it.
        assert_eq!(
            partition(1001, &ten),
            Ok(vec![120, 30, 100, 120, 80, 180, 80, 201, 60, 30])
        );
        let twelve = [
            1200, 300, 1000, 1000, 200, 800, 1800, 800, 1800, 600, 300, 200,
        ];
        for persons in [0_u64, 1, 7, 1000, 123_457] {
            let parts = partition(persons, &twelve).expect("twelve weights sum to 10,000");
            assert_eq!(parts.len(), 12);
            assert_eq!(parts.iter().sum::<u64>(), persons);
        }
        assert!(partition(10, &[5_000, 4_000]).is_err());
    }
}
