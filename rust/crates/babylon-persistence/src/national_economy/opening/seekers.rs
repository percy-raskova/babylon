//! The seekers' member rows of the adjusted economy (PER-371).
//!
//! So that people looking for work can move to any workplace of their place (`SeekingInPlace`), each
//! household holds one member at each pool of its place. The opening writes, for each household of a place
//! at each pool of the place where it has no member, one member of nobody and one wage term. The catalog
//! compiler then writes the member's 0 hours of period 1 and its graph node, as for every member.
//!
//! This is the country bench's `seeker_rows` with the place's average wage, moved into the opening: the bench
//! asserts that its own rows are these.
use super::{NationalOpeningError as Error, Result};
use crate::economic_catalog::{
    EconomicOpening, ResidentStaffingMemberSeed, ResidentStaffingPoolSeed,
};
use crate::national_economy::NATIONAL_SCENARIO_ID;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    EmploymentTerms, FinalDemandPrincipalId, LaborCompensation, SiteId, StaffingMemberBinding,
    StaffingMemberId, StaffingPoolId, MAX_STAFFING_MEMBERS,
};
use std::collections::{BTreeMap, BTreeSet};

/// The id of the member a household holds at a pool it has no person at: the first 32 bytes of
/// `sha256_of(b"CountryBenchSeekerMemberV1\0" ++ pool_id bytes ++ household_id bytes)`. The domain is the
/// bench's, which named these members first, so a run of the bench and a campaign name the same member.
#[must_use]
pub fn seeker_member_id(
    pool: StaffingPoolId,
    household: FinalDemandPrincipalId,
) -> StaffingMemberId {
    let mut bytes = b"CountryBenchSeekerMemberV1\0".to_vec();
    bytes.extend_from_slice(&pool.as_bytes());
    bytes.extend_from_slice(&household.as_bytes());
    StaffingMemberId::from_bytes(content_digest::sha256_of(&bytes))
}

/// The wage of each member that has a wage term, in millionths.
fn wage_terms(opening: &EconomicOpening) -> BTreeMap<StaffingMemberId, i128> {
    opening
        .employment
        .iter()
        .filter_map(|term| match term.compensation {
            LaborCompensation::Wage(rate) => Some((term.member_id, rate.micro_units())),
            LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => None,
        })
        .collect()
}

/// The households that live in a place, each with that place as its residence. One that only comes in to work holds
/// the rows it opens with and no more (ADR550).
fn place_households(
    pools: &[&ResidentStaffingPoolSeed],
    place: EconomicLocation,
) -> BTreeMap<FinalDemandPrincipalId, EconomicLocation> {
    let mut households = BTreeMap::new();
    let members = pools.iter().flat_map(|seed| &seed.members);
    for member in members.filter(|member| member.member.residence() == place) {
        households
            .entry(member.member.household_id())
            .or_insert_with(|| member.member.residence());
    }
    households
}

/// What a place's pools offer where a pool has no wage term of its own: the average wage of the place's
/// members paid a wage, the sum of wage times employed persons over the sum of those persons, rounded down.
///
/// # Errors
/// `MissingObservation` for a place with no employed person paid a wage; `Arithmetic` for an overflow.
fn place_offer(
    pools: &[&ResidentStaffingPoolSeed],
    wages: &BTreeMap<StaffingMemberId, i128>,
) -> Result<i128> {
    let (mut paid, mut persons) = (0_i128, 0_i128);
    for member in pools.iter().flat_map(|seed| &seed.members) {
        if let Some(rate) = wages.get(&member.member.member_id()) {
            let employed = i128::from(member.employed);
            paid = rate
                .checked_mul(employed)
                .and_then(|pay| paid.checked_add(pay))
                .ok_or(Error::Arithmetic)?;
            persons = persons.checked_add(employed).ok_or(Error::Arithmetic)?;
        }
    }
    if persons == 0 {
        return Err(Error::MissingObservation);
    }
    Ok(paid / persons)
}

/// The highest wage among a pool's wage terms, else the place's offer.
fn pool_wage(
    seed: &ResidentStaffingPoolSeed,
    wages: &BTreeMap<StaffingMemberId, i128>,
    otherwise: i128,
) -> Currency {
    let highest = seed
        .members
        .iter()
        .filter_map(|member| wages.get(&member.member.member_id()).copied())
        .max()
        .unwrap_or(otherwise);
    Currency::from_micro_units(highest)
}

/// The rows one pool gains: a member and a wage term for each household of its place that has no member at
/// it, in household order.
fn pool_rows(
    seed: &ResidentStaffingPoolSeed,
    households: &BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
    wage: Currency,
) -> (Vec<ResidentStaffingMemberSeed>, Vec<EmploymentTerms>) {
    let held: BTreeSet<_> = seed
        .members
        .iter()
        .map(|member| member.member.household_id())
        .collect();
    let pool = seed.pool.pool_id();
    let mut members = Vec::new();
    let mut terms = Vec::new();
    for (household, residence) in households {
        if held.contains(household) {
            continue;
        }
        let member_id = seeker_member_id(pool, *household);
        // A full base32 identity preserves every digest bit within the graph's name bound.
        let subject = StableElementKey::Node {
            scenario: NATIONAL_SCENARIO_ID.into(),
            local_name: format!("member-{}", content_digest::base32(&member_id.as_bytes())),
        };
        members.push(ResidentStaffingMemberSeed {
            subject,
            member: StaffingMemberBinding::from_living_force(member_id, *household, *residence, 0),
            employed: 0,
            reserve: 0,
        });
        terms.push(EmploymentTerms {
            member_id,
            site_id: seed.pool.site_id(),
            unit_id: seed.pool.unit_id(),
            payee: *household,
            compensation: LaborCompensation::Wage(wage),
        });
    }
    (members, terms)
}

/// Add the seekers' members and wage terms to a finished opening. Each pool keeps its own members first and
/// gains its seekers after them in household order; the wage terms stay in member order.
///
/// # Errors
/// `Identity` when a pool's site is no site of the opening; `MissingObservation` when a place has no employed
/// person paid a wage; `Bounds` when the members would pass the engine's limit; `Arithmetic` for an overflow.
pub(super) fn wire(opening: &mut EconomicOpening) -> Result<()> {
    let places = opening.staffing_places().map_err(|_| Error::Identity)?;
    let at: BTreeMap<StaffingPoolId, usize> = opening
        .staffing
        .iter()
        .enumerate()
        .map(|(index, seed)| (seed.pool.pool_id(), index))
        .collect();
    let locations: BTreeMap<SiteId, EconomicLocation> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let wages = wage_terms(opening);
    let mut gained = Vec::new();
    for place in &places {
        let indices = place
            .pools
            .iter()
            .map(|pool| at.get(pool).copied().ok_or(Error::Identity))
            .collect::<Result<Vec<_>>>()?;
        let pools: Vec<&ResidentStaffingPoolSeed> = indices
            .iter()
            .map(|&index| &opening.staffing[index])
            .collect();
        let site = pools.first().ok_or(Error::Identity)?.pool.site_id();
        let here = *locations.get(&site).ok_or(Error::Identity)?;
        let households = place_households(&pools, here);
        let otherwise = place_offer(&pools, &wages)?;
        for (&index, seed) in indices.iter().zip(&pools) {
            let wage = pool_wage(seed, &wages, otherwise);
            gained.push((index, pool_rows(seed, &households, wage)));
        }
    }
    for (index, (members, terms)) in gained {
        opening.staffing[index].members.extend(members);
        opening.employment.extend(terms);
    }
    if opening.employment.len() > MAX_STAFFING_MEMBERS {
        return Err(Error::Bounds);
    }
    opening.employment.sort_unstable_by_key(|row| row.member_id);
    Ok(())
}
