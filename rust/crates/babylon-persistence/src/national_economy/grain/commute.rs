//! People who live in one region and work in another (ADR550).
//!
//! The survey's county-to-county counts are added up by region, and the largest commutes between two regions are kept.
//! Each sends the share of the home region's employees that the survey has on it. Who goes and which jobs they hold
//! follow the pair's share of well-paid jobs: the better paid of the home region go to the better-paid workplaces of
//! the other, corner by corner, so a commute is a few counted rows and every sum is exact. A workplace's opening stock
//! and money follow its workers.
use super::build::{
    CapturedNationalMembership, ContributionDestination, NationalCommutePolicy, NationalGrainError,
    NationalOpeningRoster, OpeningProductiveEndowment,
};
use crate::national_commuting::NationalCommutingReference;
use crate::national_economy::NationalGamePolicy;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::national_resident_allocation::{
    self, AssignedResidentWorkplace, ResidentAttendanceMode,
};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId, StaffingMemberBinding};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, NationalGrainError>;

/// The commuting an opening starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapturedCommuting {
    /// The commutes kept, by home and then by work.
    pub commutes: Vec<CapturedCommute>,
    /// How many commutes between two regions are left out, and how many workers the survey has on them. In the game
    /// they work where they live.
    pub left_out: (u64, u64),
}

/// The people who live in one region and work in another; each region by its hub county.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapturedCommute {
    pub home: CountyGeoid,
    pub work: CountyGeoid,
    /// Observed: the workers the survey has on it.
    pub surveyed: u64,
    /// Derived: the percent of its jobs that pay over $3,333 a month, times 100.
    pub well_paid_bps: u32,
    /// Derived: the game's people on it at the opening.
    pub persons: u64,
}

fn overflow() -> NationalGrainError {
    NationalGrainError::Arithmetic
}

fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or_else(overflow)
}

/// `n * part / whole`, rounded down.
fn share(n: u64, part: u64, whole: u64) -> Result<u64> {
    u128::from(n)
        .checked_mul(u128::from(part))
        .and_then(|product| product.checked_div(u128::from(whole)))
        .and_then(|share| u64::try_from(share).ok())
        .ok_or_else(overflow)
}

/// Workers, and of those on the payroll record how many there are and how many hundredths of them are well paid.
#[derive(Clone, Copy, Default)]
struct Surveyed {
    workers: u64,
    on_record: u64,
    well_paid_percent: u64,
}

impl Surveyed {
    fn add(&mut self, workers: u64, top_band_percent: Option<u8>) -> Result<()> {
        self.workers = add(self.workers, workers)?;
        if let Some(percent) = top_band_percent {
            self.on_record = add(self.on_record, workers)?;
            let well_paid = workers
                .checked_mul(u64::from(percent))
                .ok_or_else(overflow)?;
            self.well_paid_percent = add(self.well_paid_percent, well_paid)?;
        }
        Ok(())
    }

    /// The well-paid share, or `otherwise` where the record has nobody.
    fn well_paid_bps(self, otherwise: u32) -> Result<u32> {
        if self.on_record == 0 {
            return Ok(otherwise);
        }
        let bps = share(self.well_paid_percent, 100, self.on_record)?;
        u32::try_from(bps).map_err(|_| overflow())
    }
}

/// The survey by region.
struct Survey {
    /// The workers who live in each region, wherever they work.
    homes: BTreeMap<EconomicLocation, Surveyed>,
    /// The workers of each region, wherever they live.
    works: BTreeMap<EconomicLocation, Surveyed>,
    commutes: Vec<((EconomicLocation, EconomicLocation), Surveyed)>,
}

fn regions(
    membership: &CapturedNationalMembership,
) -> Result<BTreeMap<CountyGeoid, (CountyGeoid, EconomicLocation)>> {
    let hubs: BTreeMap<_, _> = membership
        .witness
        .catchments
        .iter()
        .map(|region| (region.id, region.key.hub))
        .collect();
    membership
        .witness
        .counties
        .iter()
        .map(|county| {
            let hub = match county.destination {
                ContributionDestination::Detailed(hub) => hub,
                ContributionDestination::Representative { catchment, .. } => *hubs
                    .get(&catchment)
                    .ok_or(NationalGrainError::SourceIncidenceMismatch)?,
            };
            let location = EconomicLocation::domestic_county(hub)
                .map_err(|_| NationalGrainError::SourceIncidenceMismatch)?;
            Ok((county.controls.county, (hub, location)))
        })
        .collect()
}

fn survey(
    reference: &NationalCommutingReference,
    regions: &BTreeMap<CountyGeoid, (CountyGeoid, EconomicLocation)>,
) -> Result<Survey> {
    let at = |county| {
        regions
            .get(&county)
            .map(|region| region.1)
            .ok_or(NationalGrainError::IncompleteCountyMembership)
    };
    let mut homes = BTreeMap::<_, Surveyed>::new();
    let mut works = BTreeMap::<_, Surveyed>::new();
    let mut commutes = BTreeMap::<_, Surveyed>::new();
    for row in reference.rows() {
        let (home, work) = (at(row.home)?, at(row.work)?);
        homes
            .entry(home)
            .or_default()
            .add(row.workers, row.top_band_percent)?;
        works
            .entry(work)
            .or_default()
            .add(row.workers, row.top_band_percent)?;
        if home != work {
            commutes
                .entry((home, work))
                .or_default()
                .add(row.workers, row.top_band_percent)?;
        }
    }
    let mut commutes: Vec<_> = commutes.into_iter().collect();
    commutes.sort_by_key(|(pair, surveyed)| (Reverse(surveyed.workers), *pair));
    Ok(Survey {
        homes,
        works,
        commutes,
    })
}

/// The employees of one household at one workplace who still work at home.
struct Employees {
    workplace: usize,
    member: usize,
    household: FinalDemandPrincipalId,
    /// The well paid, then the others.
    persons: [u64; 2],
}

/// One region: who of its people can go, and what its workplaces can take.
#[derive(Default)]
struct Region {
    /// Every employee, in the order of pay.
    people: Vec<Employees>,
    /// All of them, before anybody goes.
    employees: u64,
    /// Its workplaces in the order of pay, each with its employees before anybody comes, well paid and others.
    jobs: Vec<(usize, [u64; 2])>,
}

/// The best-paid `cut` persons of `rows`, given in the order of pay, and the others.
fn split<T>(rows: Vec<(T, u64)>, mut cut: u64) -> Vec<(T, [u64; 2])> {
    rows.into_iter()
        .map(|(row, persons)| {
            let well_paid = persons.min(cut);
            cut -= well_paid;
            (row, [well_paid, persons - well_paid])
        })
        .collect()
}

/// The order the better-paid jobs are dealt in, as the opening deals the jobs of each county.
const fn group_rank(key: HouseholdBudgetKey) -> u8 {
    match key {
        HouseholdBudgetKey::EarningNonowner => 0,
        HouseholdBudgetKey::EarningOwner => 1,
        HouseholdBudgetKey::EarningBetterPaidForty => 2,
        HouseholdBudgetKey::EarningLowerPaidHalf => 3,
        HouseholdBudgetKey::NoEarnerNonowner => 4,
        HouseholdBudgetKey::NoEarnerOwner => 5,
        HouseholdBudgetKey::CollectiveResidence => 6,
        HouseholdBudgetKey::PooledExternal => 7,
    }
}

/// The employees of a region, each by workplace, place on its list and household.
type People = Vec<((usize, usize, FinalDemandPrincipalId), u64)>;

/// The regions with their employees and jobs. Only the counted groups of a region commute: a household that the
/// scenario names by itself, such as an aid child, works where it opens.
fn region_rows(
    workplaces: &[AssignedResidentWorkplace],
    wages: &BTreeMap<SiteId, Currency>,
    ranks: &BTreeMap<FinalDemandPrincipalId, u8>,
    survey: &Survey,
) -> Result<BTreeMap<EconomicLocation, Region>> {
    let mut order: Vec<(Reverse<Currency>, SiteId, usize)> = workplaces
        .iter()
        .enumerate()
        .map(|(at, row)| {
            let site = row.target.site_id;
            let wage = wages.get(&site).ok_or(NationalGrainError::MissingPay)?;
            Ok((Reverse(*wage), site, at))
        })
        .collect::<Result<_>>()?;
    order.sort_unstable();
    let mut found = BTreeMap::<EconomicLocation, (People, Vec<(usize, u64)>)>::new();
    for (_, _, at) in order {
        let row = &workplaces[at];
        let region = found.entry(row.target.location).or_default();
        let mut members: Vec<_> = row
            .members
            .iter()
            .enumerate()
            .filter(|(_, member)| member.mode == ResidentAttendanceMode::Employee)
            .filter_map(|(slot, member)| {
                let household = member.seed.member.household_id();
                Some((
                    *ranks.get(&household)?,
                    household,
                    slot,
                    member.seed.employed,
                ))
            })
            .collect();
        members.sort_unstable();
        let mut jobs = 0;
        for (_, household, slot, employed) in members {
            jobs = add(jobs, employed)?;
            region.0.push(((at, slot, household), employed));
        }
        region.1.push((at, jobs));
    }
    found
        .into_iter()
        .map(|(location, (people, jobs))| {
            let employees = people.iter().try_fold(0, |n, row| add(n, row.1))?;
            let cut = |by: &BTreeMap<EconomicLocation, Surveyed>| {
                let surveyed = by.get(&location).copied().unwrap_or_default();
                share(employees, u64::from(surveyed.well_paid_bps(0)?), 10_000)
            };
            let people = split(people, cut(&survey.homes)?)
                .into_iter()
                .map(|((workplace, member, household), persons)| Employees {
                    workplace,
                    member,
                    household,
                    persons,
                })
                .collect();
            let jobs = split(jobs, cut(&survey.works)?);
            Ok((
                location,
                Region {
                    people,
                    employees,
                    jobs,
                },
            ))
        })
        .collect()
}

/// Take `persons` of one band out of a region's workplaces, each household and workplace by what it has left of the
/// band. Whom it took, in the order the better-paid jobs are dealt.
fn leave(
    region: &mut Region,
    band: usize,
    persons: u64,
    ranks: &BTreeMap<FinalDemandPrincipalId, u8>,
) -> Result<Vec<(FinalDemandPrincipalId, u64)>> {
    let left: Vec<u64> = region.people.iter().map(|row| row.persons[band]).collect();
    let mut gone = BTreeMap::<(u8, FinalDemandPrincipalId), u64>::new();
    let shares = national_resident_allocation::apportion(persons, &left).map_err(|_| overflow())?;
    for (row, share) in region.people.iter_mut().zip(shares) {
        if share > 0 {
            row.persons[band] = row.persons[band].checked_sub(share).ok_or_else(overflow)?;
            let entry = gone
                .entry((ranks[&row.household], row.household))
                .or_default();
            *entry = add(*entry, share)?;
        }
    }
    Ok(gone.into_iter().map(|((_, h), n)| (h, n)).collect())
}

/// Fill the jobs with the people corner by corner: both in the order of pay, the first household into the first
/// workplace until one of the two is used up. The rows are at most as many as both together, less one.
fn corners(
    people: Vec<(FinalDemandPrincipalId, u64)>,
    jobs: impl IntoIterator<Item = (usize, u64)>,
    mut place: impl FnMut(usize, FinalDemandPrincipalId, u64) -> Result<()>,
) -> Result<()> {
    let mut people = people.into_iter();
    let mut next = people.next();
    for (workplace, mut wanted) in jobs {
        while wanted > 0 {
            let (household, left) = next.as_mut().ok_or_else(overflow)?;
            let persons = wanted.min(*left);
            place(workplace, *household, persons)?;
            wanted -= persons;
            *left -= persons;
            if *left == 0 {
                next = people.next();
            }
        }
    }
    Ok(())
}

/// How many of a commute's people are in each band. A band that the home region has too few people of, or the other
/// region no job in, passes its people to the other band.
fn bands(persons: u64, well_paid_bps: u32, home: &Region, work: &Region) -> Result<[u64; 2]> {
    let have = |band: usize| {
        home.people
            .iter()
            .try_fold(0, |n, row| add(n, row.persons[band]))
    };
    let (well_paid, others) = (have(0)?, have(1)?);
    let offers = |band: usize| work.jobs.iter().any(|job| job.1[band] > 0);
    let mut top = share(persons, u64::from(well_paid_bps), 10_000)?.min(well_paid);
    if !offers(0) {
        top = 0;
    } else if !offers(1) {
        top = persons;
    }
    let top = top.max(persons.saturating_sub(others)).min(well_paid);
    Ok([top, (persons - top).min(others)])
}

/// Put the kept commutes into the opening.
/// # Errors
/// `MissingPay` for a workplace without a wage, `Arithmetic` for an overflow or a region the survey has nobody in, and
/// the endowment's own refusal.
pub(super) fn apply(
    roster: &mut NationalOpeningRoster,
    membership: &CapturedNationalMembership,
    reference: &NationalCommutingReference,
    terms: NationalCommutePolicy,
    policy: &NationalGamePolicy,
) -> Result<()> {
    let counties = regions(membership)?;
    let hubs: BTreeMap<EconomicLocation, CountyGeoid> = counties
        .values()
        .map(|(hub, location)| (*location, *hub))
        .collect();
    let survey = survey(reference, &counties)?;
    let ranks: BTreeMap<FinalDemandPrincipalId, u8> = roster
        .households
        .iter()
        .map(|row| (row.principal, group_rank(row.margins.key)))
        .collect();
    let homes: BTreeMap<FinalDemandPrincipalId, EconomicLocation> = roster
        .households
        .iter()
        .map(|row| (row.principal, row.domain.location))
        .collect();
    let workplaces = &mut roster.workplaces.workplaces;
    let mut regions = region_rows(workplaces, &roster.workplace_wages, &ranks, &survey)?;
    let kept = usize::try_from(terms.kept).map_err(|_| overflow())?;
    let mut captured = CapturedCommuting::default();
    let mut arrivals = BTreeMap::<(usize, FinalDemandPrincipalId), u64>::new();
    for (at, ((home, work), surveyed)) in survey.commutes.iter().enumerate() {
        if at >= kept {
            captured.left_out.0 += 1;
            captured.left_out.1 = add(captured.left_out.1, surveyed.workers)?;
            continue;
        }
        let mut region = regions
            .remove(home)
            .ok_or(NationalGrainError::SourceIncidenceMismatch)?;
        let other = regions
            .get(work)
            .ok_or(NationalGrainError::SourceIncidenceMismatch)?;
        let all = survey.homes[home];
        let well_paid_bps = surveyed.well_paid_bps(all.well_paid_bps(0)?)?;
        let persons = share(region.employees, surveyed.workers, all.workers)?;
        let bands = bands(persons, well_paid_bps, &region, other)?;
        for (band, persons) in bands.into_iter().enumerate() {
            let people = leave(&mut region, band, persons, &ranks)?;
            let offers: Vec<u64> = other.jobs.iter().map(|job| job.1[band]).collect();
            let wanted = national_resident_allocation::apportion(persons, &offers)
                .map_err(|_| overflow())?;
            let jobs = other.jobs.iter().map(|job| job.0).zip(wanted);
            corners(people, jobs, |workplace, household, persons| {
                let entry = arrivals.entry((workplace, household)).or_default();
                *entry = add(*entry, persons)?;
                Ok(())
            })?;
        }
        captured.commutes.push(CapturedCommute {
            home: hubs[home],
            work: hubs[work],
            surveyed: surveyed.workers,
            well_paid_bps,
            persons: add(bands[0], bands[1])?,
        });
        regions.insert(*home, region);
    }
    captured.commutes.sort_by_key(|row| (row.home, row.work));
    let before = headcounts(workplaces)?;
    settle(
        workplaces,
        regions.into_values().flat_map(|r| r.people),
        arrivals,
        &homes,
    )?;
    let after = headcounts(workplaces)?;
    for (row, _) in workplaces
        .iter()
        .zip(before.iter().zip(&after))
        .filter(|(_, (before, after))| before != after)
    {
        let site = row.target.site_id;
        if let Some(endowment) = roster.workplace_endowments.get_mut(&site) {
            let wage = *roster
                .workplace_wages
                .get(&site)
                .ok_or(NationalGrainError::MissingPay)?;
            let mut row = row.clone();
            row.county_wage = Some(wage);
            *endowment = OpeningProductiveEndowment::source(&row, policy)?;
        }
    }
    roster.representation.commuting = captured;
    Ok(())
}

fn headcounts(workplaces: &[AssignedResidentWorkplace]) -> Result<Vec<u64>> {
    workplaces
        .iter()
        .map(|row| {
            row.members
                .iter()
                .try_fold(0, |n, member| add(n, member.seed.employed))
        })
        .collect()
}

/// Write who stays and who comes into the workplaces' rows.
fn settle(
    workplaces: &mut [AssignedResidentWorkplace],
    staying: impl Iterator<Item = Employees>,
    arrivals: BTreeMap<(usize, FinalDemandPrincipalId), u64>,
    homes: &BTreeMap<FinalDemandPrincipalId, EconomicLocation>,
) -> Result<()> {
    for row in staying {
        let seed = &mut workplaces[row.workplace].members[row.member].seed;
        seed.employed = add(row.persons[0], row.persons[1])?;
        seed.member = StaffingMemberBinding::from_living_force(
            seed.member.member_id(),
            seed.member.household_id(),
            seed.member.residence(),
            add(seed.employed, seed.reserve)?,
        );
    }
    for ((workplace, household), persons) in arrivals {
        let row = &mut workplaces[workplace];
        let member = national_resident_allocation::member_from(
            &row.target,
            homes[&household],
            ResidentAttendanceMode::Employee,
            household,
            persons,
            0,
        )
        .map_err(|_| NationalGrainError::SourceIncidenceMismatch)?;
        row.members.push(member);
    }
    for row in workplaces {
        row.members
            .sort_by_key(|member| member.seed.member.member_id());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{bands, corners, leave, split, Employees, Region, Surveyed};
    use babylon_material_circuit::FinalDemandPrincipalId;
    use std::collections::BTreeMap;

    fn household(n: u8) -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([n; 32])
    }

    /// A region with these employees, as (household, well paid, others), and these jobs.
    fn region(people: &[(u8, u64, u64)], jobs: &[[u64; 2]]) -> Region {
        let people: Vec<Employees> = people
            .iter()
            .enumerate()
            .map(|(at, &(h, well_paid, others))| Employees {
                workplace: at,
                member: 0,
                household: household(h),
                persons: [well_paid, others],
            })
            .collect();
        Region {
            employees: people
                .iter()
                .map(|row| row.persons[0] + row.persons[1])
                .sum(),
            people,
            jobs: jobs.iter().copied().enumerate().collect(),
        }
    }

    #[test]
    fn the_best_paid_are_cut_off_in_the_order_of_pay() {
        let rows = split(vec![("a", 5), ("b", 5), ("c", 5)], 7);
        assert_eq!(rows, vec![("a", [5, 0]), ("b", [2, 3]), ("c", [0, 5])]);
    }

    #[test]
    fn the_well_paid_share_is_read_from_the_pairs_on_the_record() {
        let mut surveyed = Surveyed::default();
        surveyed.add(300, Some(50)).expect("a sum");
        surveyed.add(100, Some(90)).expect("a sum");
        surveyed.add(600, None).expect("a sum");
        assert_eq!(surveyed.workers, 1_000);
        assert_eq!(surveyed.well_paid_bps(1), Ok(6_000));
        assert_eq!(Surveyed::default().well_paid_bps(4_000), Ok(4_000));
    }

    /// The better paid go into the better-paid workplaces, every sum is exact, and the rows are few.
    #[test]
    fn people_and_jobs_are_matched_corner_by_corner() {
        let people = vec![(household(1), 30), (household(2), 50), (household(3), 20)];
        let mut rows = Vec::new();
        corners(people, [(7, 10), (8, 0), (9, 65), (4, 25)], |at, h, n| {
            rows.push((at, h, n));
            Ok(())
        })
        .expect("the people fill the jobs");
        assert_eq!(
            rows,
            vec![
                (7, household(1), 10),
                (9, household(1), 20),
                (9, household(2), 45),
                (4, household(2), 5),
                (4, household(3), 20),
            ]
        );
    }

    #[test]
    fn those_who_leave_are_taken_from_every_row_by_what_it_has() {
        let mut home = region(&[(2, 40, 10), (1, 20, 0), (2, 20, 0)], &[]);
        let ranks = BTreeMap::from([(household(1), 1), (household(2), 2)]);
        let gone = leave(&mut home, 0, 20, &ranks).expect("enough of them");
        assert_eq!(gone, vec![(household(1), 5), (household(2), 15)]);
        let left: Vec<_> = home.people.iter().map(|row| row.persons).collect();
        assert_eq!(left, vec![[30, 10], [15, 0], [15, 0]]);
    }

    #[test]
    fn a_band_with_nobody_or_no_job_gives_its_people_to_the_other() {
        let home = region(&[(1, 30, 70)], &[]);
        let both = region(&[], &[[5, 0], [0, 5]]);
        assert_eq!(bands(40, 2_500, &home, &both), Ok([10, 30]));
        // Only 30 of the home region's people are well paid.
        assert_eq!(bands(40, 10_000, &home, &both), Ok([30, 10]));
        let poorly_paid = region(&[], &[[0, 5]]);
        assert_eq!(bands(40, 2_500, &home, &poorly_paid), Ok([0, 40]));
    }
}
