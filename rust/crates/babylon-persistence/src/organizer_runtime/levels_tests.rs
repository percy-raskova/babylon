use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::organizer_runtime::contradictions::PoliceAgainstOrganization;
use crate::organizer_runtime::levels::{self, AskLevel, Buyers, Standing};
use crate::organizer_runtime::strike_fund::ClosedFundReceipts;
use crate::organizer_runtime::{RegionHolder, RegionStanding};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::level::Level;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MoneyLocation, MoneyTransferPurpose, OutboundOrderId,
};
use babylon_practice_contract::{
    ForceKind, OrganizerStrikeAskForecast, OrganizerStrikeForecast, OrganizerStrikeTerms,
};
use babylon_tick::material_world::{self, PreparedMaterialWorld};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeSet;
use uuid::Uuid;

fn ask(asked_steps: u16, year_of_ask_micros: i128) -> OrganizerStrikeAskForecast {
    OrganizerStrikeAskForecast {
        asked_steps,
        year_of_ask_micros,
        periods_needed: None,
        struck_without_fund: 0,
        struck_with_fund: 0,
        deciders: Vec::new(),
        periods: Vec::new(),
        wins_after: None,
    }
}

fn forecast(lost_profit_micros: i128, employer_count_micros: i128) -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace: OrganizerStrikeTerms {
            site_id: [1; 32],
            unit_id: [2; 32],
        },
        rate_micros_per_hour: 1,
        hours: 1,
        strikers_pay_micros: 1,
        lost_profit_micros,
        lost_usual_profit_micros: lost_profit_micros,
        finished_goods_bps: None,
        unstruck_periods: 13,
        employer_count_micros,
        asks: Vec::new(),
    }
}

const fn buyers(near: i128, state: i128, home: i128, world: i128) -> Buyers {
    Buyers {
        county: near,
        state,
        country: home,
        world,
    }
}

fn level(buyers: Buyers, asked: i128) -> Option<AskLevel> {
    levels::ask_level(&forecast(100, 0), &ask(2, asked), &buyers)
}

#[test]
fn a_place_is_as_far_as_the_smallest_one_that_holds_it_and_the_county() {
    let place = |text: &str| text.parse::<EconomicLocation>().expect("a level");
    let EconomicLocation::County(wayne) = place("county:26163") else {
        panic!("a county");
    };
    for (text, level) in [
        ("county:26163", Level::County),
        ("county:26125", Level::State),
        ("county:39095", Level::Country),
        ("foreign:canada", Level::World),
        ("dependency:630", Level::World),
    ] {
        assert_eq!(levels::reach(wayne, place(text)), level, "{text}");
    }
}

#[test]
fn a_strike_is_decided_where_its_buyers_give_everybodys_answer() {
    // Two turns out win 150 with every buyer, for they cost 200.
    let near = level(buyers(9, 1, 0, 0), 150).expect("a level");
    assert_eq!(near.turns_out, [Some(2); 4]);
    assert_eq!(near.decided, Some(Level::County));
    let far = level(buyers(1, 0, 8, 1), 150).expect("a level");
    assert_eq!(far.turns_out, [None, None, Some(2), Some(2)]);
    assert_eq!(far.decided, Some(Level::Country));
    let abroad = level(buyers(1, 0, 6, 3), 150).expect("a level");
    assert_eq!(abroad.turns_out, [None, None, Some(3), Some(2)]);
    assert_eq!(abroad.decided, Some(Level::World));
}

#[test]
fn asking_for_less_brings_a_strike_nearer_and_what_it_cost_already_counts() {
    let sales = buyers(5, 0, 5, 0);
    assert_eq!(
        level(sales, 150).expect("a level").decided,
        Some(Level::Country)
    );
    assert_eq!(
        level(sales, 40).expect("a level").decided,
        Some(Level::County)
    );
    let begun = levels::ask_level(&forecast(100, 500), &ask(2, 150), &sales).expect("a level");
    assert_eq!(begun.decided, Some(Level::County));
}

#[test]
fn a_strike_that_no_year_wins_has_no_level_and_neither_has_a_shop_with_no_sales() {
    let lost = level(buyers(1, 1, 1, 1), 1_300).expect("a level");
    assert_eq!(lost.turns_out, [None; 4]);
    assert_eq!(lost.decided, None);
    assert_eq!(level(buyers(0, 0, 0, 0), 1), None);
}

#[test]
fn a_strike_that_stopped_every_sale_still_shows_how_near_it_is() {
    // What the books refunded in the turn can outweigh what was ordered in it.
    for sales in [buyers(0, 0, 0, 0), buyers(-4, 0, 0, 1)] {
        let struck = levels::ask_level(&forecast(100, 500), &ask(2, 650), &sales)
            .expect("the walkout has cost its owner something");
        assert_eq!(struck.turns_out, [None, None, None, Some(2)]);
        assert_eq!(struck.decided, None, "no buyer is left to say who decides");
    }
}

const POLICE: PoliceAgainstOrganization = PoliceAgainstOrganization {
    police_hours: 100,
    member_hours: 60,
    state_police_hours: 0,
    federal_hours: 0,
    widest: Some(ForceKind::CityPd),
};

#[test]
fn a_wider_force_lifts_the_fight_and_decides_it_only_where_it_changes_who_leads() {
    let county = Some(Standing {
        stands: Level::County,
        decided: Level::County,
    });
    assert_eq!(POLICE.level(), county);
    let state = PoliceAgainstOrganization {
        state_police_hours: 10,
        widest: Some(ForceKind::StatePolice),
        ..POLICE
    };
    assert_eq!(
        state.level(),
        Some(Standing {
            stands: Level::State,
            decided: Level::County,
        })
    );
    let federal = PoliceAgainstOrganization {
        federal_hours: 50,
        widest: Some(ForceKind::Federal),
        ..POLICE
    };
    assert_eq!(
        federal.level(),
        Some(Standing {
            stands: Level::Country,
            decided: Level::Country,
        })
    );
}

#[test]
fn the_fight_stands_through_a_turn_in_which_either_side_gave_no_hours() {
    for (police_hours, member_hours) in [(9, 0), (0, 9), (0, 0)] {
        let quiet = PoliceAgainstOrganization {
            police_hours,
            member_hours,
            ..POLICE
        };
        assert_eq!(
            quiet.level().map(|standing| standing.stands),
            Some(Level::County),
            "police {police_hours}, members {member_hours}"
        );
    }
    let farther = PoliceAgainstOrganization {
        widest: Some(ForceKind::StatePolice),
        ..POLICE
    };
    assert_eq!(
        farther.level(),
        Some(Standing {
            stands: Level::State,
            decided: Level::County,
        }),
        "the State Police acted within the year and spent nothing in the last turn"
    );
    let nobody = PoliceAgainstOrganization {
        widest: None,
        ..POLICE
    };
    assert_eq!(nobody.level(), None, "no force acted within the year");
}

#[test]
fn a_region_is_decided_at_the_world_only_where_help_from_other_movements_changes_who_leads() {
    let region = RegionStanding {
        holder: RegionHolder::RulersOnACut,
        hours_given: 10,
        hours_back: 5,
        hours_beyond: 0,
        needs_unmet_bps: 0,
        movement_hours: 60,
        helped_hours: 0,
        aid_hours: 0,
        police_hours: 100,
    };
    let level = |stands, decided| Some(Standing { stands, decided });
    assert_eq!(region.level(), level(Level::Country, Level::Country));
    let sent = RegionStanding {
        aid_hours: 500,
        ..region
    };
    assert_eq!(
        sent.level(),
        level(Level::World, Level::Country),
        "hours sent this turn face no police"
    );
    let helped = RegionStanding {
        helped_hours: 5,
        ..region
    };
    assert_eq!(helped.level(), level(Level::World, Level::Country));
    let carried = RegionStanding {
        helped_hours: 20,
        ..region
    };
    assert_eq!(carried.level(), level(Level::World, Level::World));
    let own = RegionStanding {
        holder: RegionHolder::WorkingPeople,
        ..region
    };
    assert_eq!(own.level(), None);
}

/// What buyers set aside for the goods of the county's workplaces in the period, refunds taken off, whoever they are.
fn set_aside(prepared: &PreparedMaterialWorld) -> i128 {
    let register = prepared.register();
    let receipts = material_world::decode_material_receipts(prepared.receipt_bytes())
        .expect("the close's receipts decode");
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        panic!("the country holds money");
    };
    let config = register.organizer_config().expect("organizer");
    let here: BTreeSet<AccountId> = levels::workplaces(config).map(AccountId::Site).collect();
    let open: BTreeSet<OutboundOrderId> = economy
        .book
        .purchases()
        .filter(|row| here.contains(&row.seller))
        .map(|row| row.order)
        .collect();
    let paid: BTreeSet<OutboundOrderId> = receipts
        .money_transfers
        .iter()
        .filter_map(|row| match (row.purpose, row.credit.location) {
            (MoneyTransferPurpose::DeliverySettlement(order), MoneyLocation::Cash(seller))
                if here.contains(&seller) =>
            {
                Some(order)
            }
            _ => None,
        })
        .collect();
    receipts
        .money_transfers
        .iter()
        .map(|row| match row.purpose {
            MoneyTransferPurpose::PurchaseReservation(order)
                if open.contains(&order) || paid.contains(&order) =>
            {
                row.credit.delta.micro_units()
            }
            MoneyTransferPurpose::PurchaseRefund(order)
                if open.contains(&order) || paid.contains(&order) =>
            {
                -row.credit.delta.micro_units()
            }
            _ => 0,
        })
        .sum()
}

/// The game's country, closed twice with nobody acting. The buyers of Wayne's workplaces add up to what was set aside
/// for their goods, its strikes are not all decided in one place, and none stands anywhere before anybody walks out.
#[test]
#[ignore = "PER-425: builds the national foundation and closes two periods, about two minutes"]
fn the_national_games_strikes_are_decided_at_different_levels() {
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign captures");
    let mut live = catalog
        .create_foundation(
            ReplaySessionId::try_from("levels/national").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    let mut last = None;
    for _ in 0..2 {
        let opening = live.material();
        let actions = babylon_practice_contract::organizer_action_batch(
            opening.organizer_config().expect("organizer"),
            opening.organizer_state().expect("state"),
            None,
            live.graph_session().session_identity().clone(),
        )
        .expect("no action");
        let candidate = live
            .prepare_advance_with_organizer(&actions, None)
            .expect("the period closes");
        let closed = ClosedFundReceipts::of_close(candidate.material())
            .expect("the close's receipts decode")
            .expect("the game's campaign offers a call");
        last = Some((closed, set_aside(candidate.material())));
        live.commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
            Ok::<_, &'static str>(ReplayCommitDisposition::Committed)
        })
        .expect("the close is kept");
    }
    let (closed, set_aside) = last.expect("two periods closed");
    let rows = closed.strike_levels(live.material());
    let mut levels = BTreeSet::new();
    for row in &rows {
        let decided = row
            .asks
            .iter()
            .find(|ask| ask.asked_steps == 2)
            .and_then(|ask| ask.decided);
        eprintln!(
            "LEVEL {:02x?} {:?} {decided:?}",
            &row.workplace.site_id[..4],
            row.buyers
        );
        levels.extend(decided);
        assert_eq!(row.stands, None);
        for ask in &row.asks {
            let turns: Vec<_> = ask.turns_out.iter().map(|out| out.unwrap_or(99)).collect();
            assert!(turns.is_sorted_by(|near, far| near >= far), "{turns:?}");
        }
    }
    assert!(levels.len() > 2, "{levels:?}");
    let kept = closed.buyers().expect("the campaign names its county");
    let bought: i128 = kept
        .values()
        .map(|row| row.within().expect("a sum")[3])
        .sum();
    assert_eq!(bought, set_aside);
    assert!(bought > 0);
}
