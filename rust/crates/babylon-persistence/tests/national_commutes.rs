//! Commutes between regions (ADR550): the game opens with the survey's largest commutes, nobody is made or lost, and
//! whoever only comes in to work holds a job there and no more.
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::MAX_STAFFING_MEMBERS;
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy::grain::CapturedCommute;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use uuid::Uuid;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036))
}

fn game() -> &'static CapturedEconomicCatalog {
    static GAME: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    GAME.get_or_init(|| {
        let input = economic_catalog::national_game_catalog_input();
        CapturedEconomicCatalog::capture_national_campaign(input, campaign())
            .expect("the game captures")
    })
}

/// The people at work on every row whose people live in one region and work in another, by home and work.
fn on_the_road() -> BTreeMap<(EconomicLocation, EconomicLocation), (u64, usize)> {
    let opening = game().opening();
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let mut found = BTreeMap::<_, (u64, usize)>::new();
    for pool in &opening.staffing {
        let work = sites[&pool.pool.site_id()];
        for row in &pool.members {
            let home = row.member.residence();
            if home != work {
                assert_eq!(row.reserve, 0, "a commuter opens at work");
                assert!(row.employed > 0, "a commute has no empty row");
                let entry = found.entry((home, work)).or_default();
                entry.0 += row.employed;
                entry.1 += 1;
            }
        }
    }
    found
}

/// The rows that these commutes would have if each household of the home had one at each workplace there.
fn every_household_at_every_workplace<'a>(
    commutes: impl Iterator<Item = &'a (EconomicLocation, EconomicLocation)>,
) -> usize {
    let opening = game().opening();
    let mut households = BTreeMap::<_, BTreeSet<_>>::new();
    let mut workplaces = BTreeMap::<_, usize>::new();
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    for pool in &opening.staffing {
        *workplaces.entry(sites[&pool.pool.site_id()]).or_default() += 1;
        for row in &pool.members {
            let member = &row.member;
            households
                .entry(member.residence())
                .or_default()
                .insert(member.household_id());
        }
    }
    commutes
        .map(|(home, work)| households[home].len() * workplaces[work])
        .sum()
}

fn county(geoid: &str) -> EconomicLocation {
    format!("county:{geoid}").parse().expect("a county")
}

fn commute(home: &str, work: &str) -> CapturedCommute {
    let commuting = &game().national_generation().expect("a witness").commuting;
    let mut rows = commuting.commutes.iter();
    *rows
        .find(|row| row.home.as_str() == home && row.work.as_str() == work)
        .expect("the commute is kept")
}

#[test]
fn the_opening_s_rows_are_the_kept_commutes() {
    let commuting = &game().national_generation().expect("a witness").commuting;
    assert_eq!(commuting.commutes.len(), 1_000);
    let rows = on_the_road();
    assert_eq!(rows.len(), commuting.commutes.len());
    for row in &commuting.commutes {
        let pair = (county(row.home.as_str()), county(row.work.as_str()));
        assert_eq!(rows[&pair].0, row.persons, "{row:?}");
        assert!(row.surveyed > 0 && row.well_paid_bps <= 10_000);
    }
    // The survey has 17.7 million people between two regions; those kept are 95 of every 100.
    let kept: u64 = commuting.commutes.iter().map(|row| row.surveyed).sum();
    let (_, left_out) = commuting.left_out;
    assert!(kept * 100 > (kept + left_out) * 94);
    // A commute is a few rows, not every household at every workplace.
    let members: usize = rows.values().map(|row| row.1).sum();
    let every = every_household_at_every_workplace(rows.keys());
    println!("commuters' rows {members}, every household at every workplace {every}");
    assert!(members * 4 < every, "{members} rows of {every}");
}

/// Oakland's region sends more of its people into Wayne than Wayne sends there, and more of them are well paid.
#[test]
fn wayne_s_better_pay_goes_home_to_oakland() {
    let (come_in, go_out) = (commute("26125", "26163"), commute("26163", "26125"));
    assert!(come_in.persons > go_out.persons);
    assert!(come_in.well_paid_bps > go_out.well_paid_bps + 1_000);
    let opening = game().opening();
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let pay_a_person = |home: &str, work: &str| {
        let (mut paid, mut people) = (0_i128, 0_i128);
        for pool in &opening.staffing {
            if sites[&pool.pool.site_id()] != county(work) {
                continue;
            }
            let wage = game()
                .national_workplace_wage(pool.pool.site_id())
                .expect("a wage");
            for row in &pool.members {
                if row.member.residence() == county(home) {
                    paid += wage.micro_units() * i128::from(row.employed);
                    people += i128::from(row.employed);
                }
            }
        }
        paid / people
    };
    assert!(pay_a_person("26125", "26163") > pay_a_person("26163", "26163"));
}

/// Each household has as many people at work as it has in the opening's own controls, wherever they work.
#[test]
fn nobody_is_made_or_lost_on_the_way_to_work() {
    let opening = game().opening();
    let witness = game().national_generation().expect("a witness");
    let mut at_work = BTreeMap::<_, u64>::new();
    for row in opening.staffing.iter().flat_map(|pool| &pool.members) {
        *at_work.entry(row.member.household_id()).or_default() += row.employed;
    }
    let mut controls = BTreeMap::<_, u64>::new();
    for row in &witness.household_incidence {
        *controls.entry(row.destination).or_default() += row.margins.employed;
    }
    // The households that the scenario names by themselves are carved out of a counted group of Wayne's.
    let wayne: BTreeSet<_> = opening
        .households
        .iter()
        .filter(|row| row.location == county("26163"))
        .map(|row| row.principal_id)
        .collect();
    let mut checked = 0;
    for (household, employed) in controls {
        if !wayne.contains(&household) {
            assert_eq!(at_work.get(&household).copied().unwrap_or(0), employed);
            checked += 1;
        }
    }
    assert!(checked > 1_000);
}

/// People who live in a region can look at every workplace of it; those who come in hold the rows they open with.
#[test]
fn a_region_s_own_people_have_a_row_at_each_of_its_workplaces() {
    let opening = game().opening();
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let mut homes = BTreeMap::<_, BTreeSet<_>>::new();
    for pool in &opening.staffing {
        let work = sites[&pool.pool.site_id()];
        for row in &pool.members {
            if row.member.residence() == work {
                homes
                    .entry(work)
                    .or_default()
                    .insert(row.member.household_id());
            }
        }
    }
    for pool in &opening.staffing {
        let work = sites[&pool.pool.site_id()];
        let own: BTreeSet<_> = pool
            .members
            .iter()
            .filter(|row| row.member.residence() == work)
            .map(|row| row.member.household_id())
            .collect();
        assert_eq!(own, homes[&work]);
    }
}

#[test]
fn an_opening_that_keeps_commutes_needs_the_survey() {
    let mut input = economic_catalog::national_game_catalog_input();
    input
        .sources
        .retain(|row| row.kind() != SourceArtifactKind::NationalCommuting);
    assert_eq!(
        CapturedEconomicCatalog::capture_national_campaign(input, campaign()).err(),
        Some(EconomicCatalogError::Source(
            SourceArtifactKind::NationalCommuting
        ))
    );
}

/// Anyone may be at work on any row they hold, and each row at work leaves a receipt for its wage. A turn that hires
/// widely is refused only past the limit on those receipts, which is the limit on the rows themselves. The book of shifts
/// doesn't fill up: a shift is paid and leaves it before the next one is written
/// (`more_rows_than_an_ordinary_family_holds_are_all_paid_in_one_period` in the circuit's `paid_circuit.rs`).
#[test]
fn every_row_may_be_paid_in_one_period() {
    let pools = &game().opening().staffing;
    let rows: usize = pools.iter().map(|pool| pool.members.len()).sum();
    let at_work: usize = pools
        .iter()
        .flat_map(|pool| &pool.members)
        .filter(|row| row.employed > 0)
        .count();
    println!("staffing rows {rows}, at work {at_work}");
    assert!(rows <= MAX_STAFFING_MEMBERS);
}
