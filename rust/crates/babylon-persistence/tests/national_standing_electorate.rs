//! The standing electorate on Wayne's opening (elections and government design, F.3 step 2 and
//! K.7): the households that vote to keep the holder of the County Commission when a challenger
//! files for every seat and reaches nobody.
//!
//! The game's own opening is read in memory; no database takes part. The engine's rows give what
//! the County Review's types do not hold: which workplaces the county's account funds, each
//! crew's rate, and the hours a person at work is paid for.
//!
//! The figures are printed and not pinned: they move with the opening, which has pins of its own.
//! The test holds what must stay true of any opening: every workplace the county funds is a
//! workplace of the roster's crews (assumption K.3 of the design), and a household votes for the
//! holder exactly when the county pays it.
//!
//! `cargo test -p babylon-persistence --test national_standing_electorate -- --nocapture`
use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, LaborCompensation, MonetaryCircuit, PublicAccountId,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    Body, BodyCount, CountyCrewPay, CountyReviewConfig, Electorate, LawJurisdiction, LawRegister,
    PayMode, PositionKey, Programme, Reach, Roster, Slate, VOTE_HOURS, WAYNE_COUNTY,
};
use babylon_tick::material_world::CountyReviewRegister;
use uuid::Uuid;

/// The holder of every seat as the game opens. A fixture: the game names no such actor yet.
const INCUMBENTS: u64 = 900;
/// A challenger that files for every seat and reaches nobody. A fixture.
const CHALLENGER: u64 = 7;

/// Wayne's county section and the engine's books as the game opens.
fn opening() -> (CountyReviewRegister, MonetaryCircuit) {
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1216_e1ec)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("national-standing-electorate").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the foundation");
    let register = foundation.initial_register();
    let county = register
        .county_review()
        .expect("the opening register carries the county section")
        .clone();
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the game keeps monetary books");
    };
    (county, MonetaryCircuit::clone(economy))
}

/// The sites the county's account pays: every row of the account whose recipient is a workplace.
fn funded_sites(config: &CountyReviewConfig, economy: &MonetaryCircuit) -> BTreeSet<[u8; 32]> {
    let account = PublicAccountId::from_bytes(config.public_account_id);
    economy
        .financial
        .public_allocations
        .iter()
        .filter(|row| row.public_account == account)
        .filter_map(|row| match row.recipient {
            AccountId::Site(site) => Some(site.as_bytes()),
            AccountId::Household(_)
            | AccountId::Organization(_)
            | AccountId::Public(_)
            | AccountId::Company(_) => None,
        })
        .collect()
}

/// One pay row for each wage crew with people at work at a workplace the county funds: its rate
/// from its employment terms, and the hours one person is paid for from the crew's hours of the
/// first period.
fn county_pay(
    config: &CountyReviewConfig,
    roster: &Roster,
    economy: &MonetaryCircuit,
    funded: &BTreeSet<[u8; 32]>,
) -> Vec<CountyCrewPay> {
    let mut pay = Vec::new();
    for (index, crew) in config.crews.iter().enumerate() {
        let index = u32::try_from(index).expect("a crew index");
        let at_work = roster.crew_at_work(index);
        if !funded.contains(&crew.site_id) || crew.pay_mode != PayMode::Wage || at_work == 0 {
            continue;
        }
        let terms = economy
            .employment
            .iter()
            .find(|terms| terms.member_id.as_bytes() == crew.crew_id)
            .expect("a crew has employment terms");
        let LaborCompensation::Wage(rate) = terms.compensation else {
            panic!("a wage crew is paid a wage");
        };
        let hours = economy
            .member_labor
            .iter()
            .find(|row| row.member_id.as_bytes() == crew.crew_id)
            .expect("a crew with people at work has hours")
            .available_hours;
        assert_eq!(
            hours % at_work,
            0,
            "{}: the crew's hours are a whole number for each person at work",
            crew.workplace_label
        );
        pay.push(CountyCrewPay {
            crew: index,
            hourly_micros: rate.micro_units(),
            hours_per_person: hours / at_work,
        });
    }
    pay
}

/// The count when a challenger with no programme files for every seat and reaches nobody. Every
/// group has an hour for each of its households: the opening has no close, and so no free hours
/// to read, and the figure is the standing electorate before any limit of hours.
fn standing_count(
    config: &CountyReviewConfig,
    roster: &Roster,
    pay: &[CountyCrewPay],
) -> BodyCount {
    let wayne = LawJurisdiction::Place(WAYNE_COUNTY);
    let terms = practice_contract::wayne_county_commission_terms();
    let body = Body::opening(wayne, terms, INCUMBENTS, 1, 53).expect("the body opens");
    let register = LawRegister::new(vec![
        practice_contract::michigan_minimum_wage_row(),
        practice_contract::michigan_local_labour_preemption_row(),
        practice_contract::michigan_public_strike_ban_row(),
    ])
    .expect("Michigan's rows form a register");
    let challenger = Slate::new(
        CHALLENGER,
        Programme::new(Vec::new()).expect("a programme of no bill"),
        (1..=terms.seats).collect(),
        Reach::new(Vec::new()).expect("a reach of nobody"),
    )
    .expect("the slate is well formed");
    let free_hours: Vec<u64> = roster
        .groups
        .iter()
        .map(|group| group.households * VOTE_HOURS)
        .collect();
    let electorate = Electorate {
        config,
        roster,
        county_pay: pay,
        free_hours: &free_hours,
    };
    practice_contract::count_body(&electorate, &body, &register, &[challenger])
        .expect("the count is held on Wayne's opening")
}

/// Each position's households and its votes to keep the holder, over the fifteen districts.
fn by_position(count: &BodyCount) -> BTreeMap<PositionKey, (u64, u64)> {
    let mut positions: BTreeMap<PositionKey, (u64, u64)> = BTreeMap::new();
    for row in count.seats.iter().flat_map(|seat| &seat.rows) {
        assert_eq!(
            (row.reached, row.switched, row.without_hours),
            (0, 0, 0),
            "nobody was reached, nobody switched and nobody lacked the hour"
        );
        let position = positions.entry(row.key).or_default();
        position.0 += row.households;
        position.1 += row.kept;
    }
    positions
}

fn dollars(micros: i128) -> String {
    format!("${}.{:02}", micros / 1_000_000, micros % 1_000_000 / 10_000)
}

fn print_terms(config: &CountyReviewConfig, pay: &[CountyCrewPay], funded: usize) {
    println!(
        "Wayne's opening: one relief unit {}, the going wage {} an hour, a vote {VOTE_HOURS} hour",
        dollars(config.unit_price_micros),
        dollars(config.going_wage_micros),
    );
    println!(
        "{funded} workplaces the county's account funds; {} of their wage crews have people at work:",
        pay.len()
    );
    for row in pay {
        let crew = &config.crews[row.crew as usize];
        println!(
            "  crew {:>3} {} | {} | {} an hour for {} hours",
            row.crew,
            crew.workplace_label,
            config.groups[crew.group as usize].label,
            dollars(row.hourly_micros),
            row.hours_per_person,
        );
    }
}

#[test]
fn the_households_the_county_pays_are_the_holders_standing_vote_on_waynes_opening() {
    let (county, economy) = opening();
    let (config, roster) = (county.config(), &county.state().roster);
    let funded = funded_sites(config, &economy);
    for site in &funded {
        assert!(
            config.crews.iter().any(|crew| crew.site_id == *site),
            "a workplace the county's account funds is a workplace of the roster's crews"
        );
    }
    let pay = county_pay(config, roster, &economy, &funded);
    let paid_crews: BTreeSet<u32> = pay.iter().map(|row| row.crew).collect();
    let count = standing_count(config, roster, &pay);
    assert_eq!(count.seats.len(), 15, "every seat was challenged");
    let positions = by_position(&count);
    print_terms(config, &pay, funded.len());
    println!("the standing electorate, by roster row (households, votes to keep the holder):");
    let (mut households, mut standing) = (0_u64, 0_u64);
    let (mut on_relief, mut on_the_payroll, mut on_both) = (0_u64, 0_u64, 0_u64);
    for row in &roster.rows {
        let key = row.key;
        let (counted, kept) = positions.get(&key).copied().unwrap_or((0, 0));
        assert_eq!(
            counted, row.households,
            "every household is in one district"
        );
        let waged = key.at_work > 0 && key.crew.is_some_and(|crew| paid_crews.contains(&crew));
        let relieved = key.units > 0;
        assert_eq!(
            kept,
            if waged || relieved { row.households } else { 0 },
            "a household votes to keep the holder exactly when the county pays it: {key:?}"
        );
        households += row.households;
        standing += kept;
        match (waged, relieved) {
            (true, true) => on_both += kept,
            (true, false) => on_the_payroll += kept,
            (false, true) => on_relief += kept,
            (false, false) => continue,
        }
        println!(
            "  {} | {:?} | {} | at work {} seeking {} units {} | {} | {kept}",
            config.groups[key.group as usize].label,
            key.band,
            key.crew
                .map_or("no crew", |crew| &config.crews[crew as usize]
                    .workplace_label),
            key.at_work,
            key.seeking,
            key.units,
            row.households,
        );
    }
    println!(
        "households {households}; standing electorate {standing}: on the county's payroll only \
         {on_the_payroll}, on relief only {on_relief}, on both {on_both}"
    );
    println!(
        "by seat: {:?}",
        count
            .seats
            .iter()
            .map(|seat| seat.votes_for(INCUMBENTS))
            .collect::<Vec<u64>>()
    );
    assert_eq!(standing, on_the_payroll + on_relief + on_both);
}
