//! The standing electorate on Wayne's opening (elections and government design, F.3 step 2 and
//! K.7): the households that vote to keep the holder of the County Commission when a challenger
//! files for every seat and reaches nobody.
//!
//! The game's own opening is read in memory; no database takes part. The engine's rows give what
//! the County Review's types do not hold: which workplaces the county's account funds, each
//! crew's rate, and the crew's hours, which the count shares among its people.
//!
//! The figures are printed and not pinned: they move with the opening, which has pins of its own.
//! The test holds what must stay true of any opening: every workplace the county funds is a
//! workplace of the roster's crews (assumption K.3 of the design), and a household votes for the
//! holder exactly when the county pays it.
//!
//! On the same opening, a campaign of county relief for the home district (the Director's ruling
//! of 19 December 2026, "Yes, winnable") takes the seat once its doors have reached enough of the
//! district, and loses with fewer: the test finds the least reach that wins and prints the count on
//! each side of it.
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
    Body, BodyCount, CountyCrewPay, CountyReviewConfig, Electorate, EventId, LawJurisdiction,
    LawRegister, OrganizerProgramme, OrganizerReliefUnit, PayMode, PositionKey, Programme, Reach,
    ReachRow, Roster, RowCount, SeatCount, Slate, VOTE_HOURS, WAYNE_COUNTY,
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
/// from its employment terms, and its wages, the crew's hours of the first period at that rate,
/// which the count shares among its people.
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
        pay.push(CountyCrewPay {
            crew: index,
            hourly_micros: rate.micro_units(),
            wages_micros: rate.micro_units() * i128::from(hours),
        });
    }
    pay
}

/// The Commission as it opens, and Michigan's rows above it.
fn opening_body() -> (Body, LawRegister) {
    let wayne = LawJurisdiction::Place(WAYNE_COUNTY);
    let terms = practice_contract::wayne_county_commission_terms();
    let body = Body::opening(wayne, terms, INCUMBENTS, 1, 53).expect("the body opens");
    let register = LawRegister::new(vec![
        practice_contract::michigan_minimum_wage_row(),
        practice_contract::michigan_local_labour_preemption_row(),
        practice_contract::michigan_public_strike_ban_row(),
    ])
    .expect("Michigan's rows form a register");
    (body, register)
}

/// The count of `challenger`. Every group has an hour for each of its households: the opening has
/// no close, and so no free hours to read, and the figure is the electorate before any limit of
/// hours.
fn count_of(
    config: &CountyReviewConfig,
    roster: &Roster,
    pay: &[CountyCrewPay],
    challenger: Slate,
) -> BodyCount {
    let (body, register) = opening_body();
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

/// The count when a challenger with no programme files for every seat and reaches nobody: the
/// standing electorate before any limit of hours.
fn standing_count(
    config: &CountyReviewConfig,
    roster: &Roster,
    pay: &[CountyCrewPay],
) -> BodyCount {
    let terms = practice_contract::wayne_county_commission_terms();
    let challenger = Slate::new(
        CHALLENGER,
        Programme::new(Vec::new()).expect("a programme of no bill"),
        (1..=terms.seats).collect(),
        Reach::new(Vec::new()).expect("a reach of nobody"),
    )
    .expect("the slate is well formed");
    count_of(config, roster, pay, challenger)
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
            row.wages_micros / row.hourly_micros,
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

/// `doors` households of district 1 reached at their doors, spread over the district's part of
/// each roster row by cumulative floors, as the county's period spreads a campaign's doors
/// (`babylon-tick` `county_government::campaign_slate`).
fn doors_of_district_1(roster: &Roster, doors: u64) -> Reach {
    let seats = practice_contract::wayne_county_commission_terms().seats;
    let parts: Vec<u64> = roster
        .rows
        .iter()
        .map(|row| practice_contract::district_share(row.households, seats, 1).expect("seat 1"))
        .collect();
    let total: u64 = parts.iter().sum();
    let split = babylon_kernel::shares::cumulative_floor_shares(
        u128::from(doors.min(total)),
        &parts,
        total,
    )
    .expect("the doors are shared");
    Reach::new(
        roster
            .rows
            .iter()
            .zip(split.parts)
            .map(|(row, households)| ReachRow {
                seat: 1,
                key: row.key,
                households: u64::try_from(households).expect("a district's households"),
            })
            .collect(),
    )
    .expect("a canvass of district 1")
}

/// The general count of seat 1 for a campaign of county relief at twice what a unit pays, whose
/// doors reached `doors` households of the district, pledged in force at 55 as a seating at 53
/// would put it.
fn relief_race(
    config: &CountyReviewConfig,
    roster: &Roster,
    pay: &[CountyCrewPay],
    doors: u64,
) -> SeatCount {
    let programme = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        street_policing: None,
        county_relief: Some(OrganizerReliefUnit {
            unit_micros: config.unit_price_micros * 2,
        }),
    }
    .programme(WAYNE_COUNTY, 55, EventId([7; 32]))
    .expect("a programme of county relief");
    let challenger = Slate::new(
        CHALLENGER,
        programme,
        vec![1],
        doors_of_district_1(roster, doors),
    )
    .expect("the slate is well formed");
    count_of(config, roster, pay, challenger)
        .seats
        .first()
        .cloned()
        .expect("seat 1 is counted")
}

fn print_race(label: &str, doors: u64, seat: &SeatCount) {
    let sum = |field: fn(&RowCount) -> u64| -> u64 { seat.rows.iter().map(field).sum() };
    println!(
        "{label}: doors {doors} | households {} reached {} | organization {} incumbents {} | \
         kept {} switched {} | winner {}",
        sum(|row| row.households),
        sum(|row| row.reached),
        seat.votes_for(CHALLENGER),
        seat.votes_for(INCUMBENTS),
        sum(|row| row.kept),
        sum(|row| row.switched),
        if seat.winner == CHALLENGER {
            "the organization"
        } else {
            "the incumbents"
        },
    );
}

/// The Director's ruling of 19 December 2026 ("Yes, winnable"), on Wayne's opening: a campaign of
/// county relief that reached the whole home district takes the seat, one that reached nobody
/// loses it to the county's payroll and relief roll, and the least reach that wins is found and
/// printed with the count on each side of it. The households on relief it reached vote for it on
/// their own books; the payroll it reached gains nothing from relief and stays home.
#[test]
fn county_relief_wins_the_home_seat_on_waynes_opening_once_its_doors_reach_enough() {
    let (county, economy) = opening();
    let (config, roster) = (county.config(), &county.state().roster);
    let funded = funded_sites(config, &economy);
    let pay = county_pay(config, roster, &economy, &funded);
    let seats = practice_contract::wayne_county_commission_terms().seats;
    let district: u64 = roster
        .rows
        .iter()
        .map(|row| practice_contract::district_share(row.households, seats, 1).expect("seat 1"))
        .sum();

    let none = relief_race(config, roster, &pay, 0);
    print_race("county relief, nobody reached", 0, &none);
    assert_eq!(none.votes_for(CHALLENGER), 0);
    assert_eq!(none.winner, INCUMBENTS);

    let all = relief_race(config, roster, &pay, district);
    print_race("county relief, the whole district reached", district, &all);
    assert_eq!(all.winner, CHALLENGER);
    assert!(all.votes_for(CHALLENGER) > all.votes_for(INCUMBENTS));

    // The least doors that win: the count rises with reach, so a search halves the gap.
    let (mut lost, mut won) = (0_u64, district);
    while won - lost > 1 {
        let middle = lost + (won - lost) / 2;
        if relief_race(config, roster, &pay, middle).winner == CHALLENGER {
            won = middle;
        } else {
            lost = middle;
        }
    }
    let at_won = relief_race(config, roster, &pay, won);
    let at_lost = relief_race(config, roster, &pay, lost);
    print_race("county relief, the least reach that wins", won, &at_won);
    print_race("county relief, one door fewer", lost, &at_lost);
    println!(
        "the least reach that wins is {won} of the district's {district} households ({}.{}%)",
        won * 100 / district,
        won * 1000 / district % 10
    );
    assert_eq!(at_won.winner, CHALLENGER);
    assert_eq!(at_lost.winner, INCUMBENTS);
}

/// `bps` in 10,000 of the households of every workplace's crew, in each district: how the count spreads the members'
/// contacts at work (`babylon-tick` `county_government::campaign_slate`). Our doors land in the home district alone.
fn reached_at_work(roster: &Roster, bps: u64) -> (Reach, u64) {
    let seats = practice_contract::wayne_county_commission_terms().seats;
    let wide: Vec<(PositionKey, u64)> = roster
        .rows
        .iter()
        .filter(|row| row.key.crew.is_some())
        .map(|row| (row.key, row.households * bps / 10_000))
        .collect();
    let households = wide.iter().map(|row| row.1).sum();
    let reach = Reach::county_wide(seats, &wide).expect("a reach over the county");
    (reach, households)
}

/// A bill needs 8 of the 15 seats, and 10 against the Executive's veto, because no owners' seat votes for any bill of
/// the game (`Lever::pays_ownership_income`). A campaign wins a seat away from home only with whom it reaches at work.
/// This finds the least such reach that wins the seats a relief bill needs on Wayne's opening, and prints it.
#[test]
fn a_relief_bill_needs_ten_seats_and_the_reach_at_work_that_wins_them_is_found() {
    let (county, economy) = opening();
    let (config, roster) = (county.config(), &county.state().roster);
    let funded = funded_sites(config, &economy);
    let pay = county_pay(config, roster, &economy, &funded);
    let terms = practice_contract::wayne_county_commission_terms();
    let needed = usize::from(terms.votes_to_override().expect("two thirds"));
    let programme = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        county_relief: Some(OrganizerReliefUnit {
            unit_micros: config.unit_price_micros * 2,
        }),
        street_policing: None,
    };
    let race = |bps: u64| {
        let (reach, households) = reached_at_work(roster, bps);
        let programme = programme
            .programme(WAYNE_COUNTY, 55, EventId([7; 32]))
            .expect("a programme of county relief");
        let challenger = Slate::new(CHALLENGER, programme, (1..=terms.seats).collect(), reach)
            .expect("the slate is well formed");
        let count = count_of(config, roster, &pay, challenger);
        let won = count
            .seats
            .iter()
            .filter(|seat| seat.winner == CHALLENGER)
            .count();
        (won, households)
    };
    let (everybody, at_work) = race(10_000);
    assert!(
        everybody >= needed,
        "a relief bill can pass where everybody at work is reached"
    );
    let (mut lost, mut won) = (0_u64, 10_000_u64);
    while won - lost > 1 {
        let middle = lost + (won - lost) / 2;
        if race(middle).0 >= needed {
            won = middle;
        } else {
            lost = middle;
        }
    }
    let (seats, households) = race(won);
    println!(
        "a relief bill needs {needed} seats: the least reach at work that wins them is {households} of the county's \
         {at_work} households at work ({}.{}%), and it wins {seats}",
        won / 100,
        won % 100 / 10
    );
    assert!(race(lost).0 < needed);
}
