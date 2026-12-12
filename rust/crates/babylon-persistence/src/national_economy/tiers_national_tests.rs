//! The god-mode tier pages (ADR347 A) on the national game's real opening: Wayne, Michigan and
//! the nation, each the exact sum of the tier below it, and the same after a reopen.
use super::{TierAccount, TierLedger, TierPage, TierSources};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::national_economy;
use crate::national_economy::laws::Jurisdiction;
use crate::national_economy::tiers;
use babylon_kernel::currency::Currency;
use babylon_kernel::geography::CountyGeoid;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{AccountId, CircuitAccounting};
use babylon_tick::material_world::MaterialWorldRegister;
use std::collections::BTreeSet;
use uuid::Uuid;

fn place(county: &str) -> Jurisdiction {
    Jurisdiction::Place(CountyGeoid::try_from(county).expect("a five-digit county"))
}

fn admission() -> EconomicContentAdmission {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures")
    .create_foundation(
        ReplaySessionId::try_from("national/tier-pages").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the national game founds");
    EconomicContentAdmission::from_foundation(foundation).expect("the foundation is admitted")
}

fn add(total: Currency, value: Currency) -> Currency {
    total
        .checked_add(value)
        .expect("no overflow at national scale")
}

/// Every line of a page as numbers, so a sum can be compared line by line.
fn lines(page: &TierPage) -> [i128; 11] {
    [
        page.households.households.into(),
        page.households.persons.into(),
        page.employed.private.into(),
        page.employed.local.into(),
        page.employed.state.into(),
        page.employed.federal.into(),
        page.employed.unattributed.into(),
        page.public_payroll.local.micro_units(),
        page.public_payroll.state.micro_units(),
        page.public_payroll.federal.micro_units(),
        page.public_cash.micro_units(),
    ]
}

fn sum_of(pages: impl IntoIterator<Item = TierPage>) -> [i128; 11] {
    let mut sum = [0_i128; 11];
    for page in pages {
        for (total, line) in sum.iter_mut().zip(lines(&page)) {
            *total += line;
        }
    }
    sum
}

fn ledger_of(admission: &EconomicContentAdmission, register: &MaterialWorldRegister) -> TierLedger {
    let index = admission.tier_index().expect("the opening indexes");
    TierLedger::collect(
        index,
        &TierSources::of_state(register.state()).expect("a monetary recurring economy"),
    )
    .expect("every row of the opening is placed")
}

/// Each state is the sum of its places, and the nation the sum of its states.
fn assert_each_tier_sums_the_one_below(ledger: &TierLedger) -> TierPage {
    let tree = ledger.jurisdictions();
    let page = |jurisdiction| ledger.page(jurisdiction).expect("a page in the tree");
    let states: Vec<_> = tree
        .iter()
        .copied()
        .filter(|j| matches!(j, Jurisdiction::State(_)))
        .collect();
    for state in &states {
        let places = tree
            .iter()
            .copied()
            .filter(|j| j.parent() == Some(*state))
            .map(page);
        assert_eq!(lines(&page(*state)), sum_of(places), "{state:?}");
    }
    assert_eq!(states.len(), 51, "the fifty states and DC");
    let nation = page(Jurisdiction::Nation);
    assert_eq!(lines(&nation), sum_of(states.into_iter().map(page)));
    nation
}

/// The nation against independent totals: the state's own cohorts, the opening's staffing seeds
/// and the book's public accounts, less what stands outside the tree.
fn assert_the_nation_holds_every_domestic_row(
    admission: &EconomicContentAdmission,
    nation: &TierPage,
) -> Jurisdiction {
    let state = admission.initial_register().state();
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the national game is monetary");
    };
    let outside: BTreeSet<_> = state
        .final_demand_principals
        .iter()
        .filter(|p| Jurisdiction::located(p.location).level().is_none())
        .map(|p| p.id)
        .collect();
    let domestic_persons: u64 = economy
        .recurring
        .as_ref()
        .expect("recurring households")
        .households
        .iter()
        .filter(|cohort| !outside.contains(&cohort.principal_id))
        .map(|cohort| cohort.persons)
        .sum();
    assert_eq!(nation.households.persons, domestic_persons);
    let opening = admission.view().opening;
    let domestic_sites: BTreeSet<_> = opening
        .sites
        .iter()
        .filter(|seed| Jurisdiction::located(seed.location).level().is_some())
        .map(|seed| seed.site_id)
        .collect();
    let seeded_employed: u64 = opening
        .staffing
        .iter()
        .filter(|pool| domestic_sites.contains(&pool.pool.site_id()))
        .flat_map(|pool| pool.members.iter().map(|member| member.employed))
        .sum();
    assert_eq!(
        nation.employed.total(),
        Ok(seeded_employed),
        "the owners and the unattributed sum to the opening's employed persons"
    );
    let located = |account| {
        economy
            .financial
            .locations
            .iter()
            .find(|row| row.account == AccountId::Public(account))
            .map(|row| Jurisdiction::located(row.location))
    };
    let domestic_cash = economy
        .book
        .cash_accounts()
        .filter_map(|(account, cash)| match account {
            AccountId::Public(public) if *public != national_economy::fund_account() => {
                Some((*public, *cash))
            }
            _ => None,
        })
        .filter(|(public, _)| located(*public).is_some_and(|j| j.level().is_some()))
        .fold(Currency::from_micro_units(0), |total, (_, cash)| {
            add(total, cash)
        });
    assert_eq!(nation.public_cash, domestic_cash);
    located(national_economy::fund_account()).expect("the fund is located")
}

#[test]
fn the_real_opening_sums_place_to_state_to_nation_and_reopens_the_same() {
    let admission = admission();
    let register = admission.initial_register();
    let ledger = ledger_of(&admission, register);
    let nation = assert_each_tier_sums_the_one_below(&ledger);
    let fund_place = assert_the_nation_holds_every_domestic_row(&admission, &nation);
    assert_eq!(fund_place, place("11001"), "the fund stands at 11001");
    let TierAccount::NationalFund(Some(fund_cash)) = nation.account else {
        panic!("the national game holds its fund");
    };
    let page = |jurisdiction| ledger.page(jurisdiction).expect("a page in the tree");

    // Wayne's local payroll holds City PD's, which is paid at one of Wayne's local sites.
    let wayne = page(place("26163"));
    let city_pd = register.city_pd().expect("the game captures City PD");
    assert!(wayne.public_payroll.local.micro_units() >= city_pd.config.payroll_micros);

    // A reopen decodes the stored register and reads the same pages.
    let reopened = MaterialWorldRegister::decode_external_with_resolver(
        admission.material_catalog(),
        register.canonical_bytes().to_vec(),
        admission.stable_resolver(),
    )
    .expect("the opening register decodes");
    assert_eq!(ledger_of(&admission, &reopened), ledger);
    assert_eq!(
        tiers::tier_page(
            admission.tier_index().expect("indexed"),
            reopened.state(),
            place("26163")
        ),
        Ok(wayne)
    );

    let shown = [place("26163"), Jurisdiction::State(*b"26"), place("11001")];
    for page in shown.into_iter().map(page).chain([nation]) {
        eprintln!("{page:?}");
    }
    eprintln!("national fund: {fund_cash:?}");
}

#[test]
fn the_real_opening_shows_each_tiers_force_with_its_payroll() {
    use super::{TierForce, TierForceSources};
    use babylon_practice_contract::{ForceKind, FUSION_CENTER};
    let admission = admission();
    let register = admission.initial_register();
    let pd = register.city_pd().expect("the game captures City PD");
    let sources = TierForceSources::of_city_pd(pd, admission.forces(), register.completed_tick());
    let shown = |jurisdiction| match tiers::tier_force(jurisdiction, &sources) {
        TierForce::Force(line) => *line,
        other => panic!("{jurisdiction:?} has a force, got {other:?}"),
    };
    let wayne = shown(place("26163"));
    assert_eq!(wayne.force.kind, ForceKind::CityPd);
    assert_eq!(wayne.force.payroll_micros, pd.config.payroll_micros);
    let michigan = shown(Jurisdiction::State(*b"26"));
    assert_eq!(michigan.force.kind, ForceKind::StatePolice);
    assert_eq!(michigan.force.positions, 3856);
    let nation = shown(Jurisdiction::Nation);
    assert_eq!(nation.force.kind, ForceKind::Federal);
    assert!(michigan.holds.is_empty() && nation.holds.is_empty());
    assert_ne!(
        wayne.next.as_ref().map(|(node, _)| node.as_str()),
        Some(FUSION_CENTER),
        "the opening holds only the root"
    );
    // The state and federal payrolls are within the scheduled payroll of their owners' sites.
    let ledger = ledger_of(&admission, register);
    let michigan_page = ledger
        .page(Jurisdiction::State(*b"26"))
        .expect("Michigan's page");
    assert!(michigan_page.public_payroll.state.micro_units() >= michigan.force.payroll_micros);
    assert!(michigan_page.public_payroll.federal.micro_units() >= nation.force.payroll_micros);
    assert_eq!(
        tiers::tier_force(place("17031"), &sources),
        TierForce::NoForce,
        "no force acts from Cook"
    );
}
