//! The contradictions reading (ADR422): both sides of each, who leads and the gap, in the full view alone.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::glance::named::Names;
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{contradictions, OrganizerClient, OrganizerInspector};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::level::Level;
use babylon_persistence::runtime_session::{
    AbroadPage, AgentSheet, AskLevel, Barred, Buyers, ContradictionsPage, HomeMeasures,
    LocalAgainstPolice, PoliceAgainstOrganization, RegionAbroad, RegionHolder, RegionStanding,
    SheetAct, SheetActor, SheetOption, StrikeLevels, StruckWorkplace, WageWork,
};
use babylon_practice_contract::{EventCost, ForceKind, OrganizerStrikeTerms, RankedParticipant};
use bevy::prelude::*;

const CONTRADICTIONS: OrganizerAction =
    OrganizerAction::Inspect(OrganizerInspector::Contradictions);

fn documented(byte: u8, new_ties: u64, new_acts: u64) -> RankedParticipant {
    RankedParticipant {
        participant_id: [byte; 32],
        organization_id: 90,
        documented_ties: 9,
        recent_records: 1,
        new_ties,
        new_acts,
        former_member: false,
    }
}

const fn terms(byte: u8) -> OrganizerStrikeTerms {
    OrganizerStrikeTerms {
        site_id: [byte; 32],
        unit_id: [0x90; 32],
    }
}

fn option(
    act: SheetAct,
    price: Option<(u64, i128)>,
    barred: Option<Barred>,
    chosen: bool,
) -> SheetOption {
    SheetOption {
        act,
        price: price.map(|(hours, dollars)| EventCost {
            hours,
            money_micros: dollars * 1_000_000,
        }),
        barred,
        chosen,
    }
}

fn struck(byte: u8, asked: u64, cost: u64) -> StruckWorkplace {
    StruckWorkplace {
        workplace: terms(byte),
        year_of_ask_micros: asked * 1_000_000,
        stoppages_micros: cost * 1_000_000,
    }
}

fn region(region: ForeignCounterpart, holder: RegionHolder, movement_hours: u64) -> RegionAbroad {
    RegionAbroad {
        region: EconomicLocation::Foreign(region),
        shipped_grams: 1,
        loss: None,
        standing: RegionStanding {
            holder,
            hours_given: 100,
            hours_back: 50,
            hours_beyond: 0,
            needs_unmet_bps: 0,
            movement_hours,
            helped_hours: 0,
            aid_hours: 0,
            police_hours: 100,
        },
    }
}

fn abroad() -> AbroadPage {
    AbroadPage {
        period: 3,
        home: HomeMeasures {
            at_work: 1,
            needs_paid_micros: 1,
            went_without: 0,
            rent_hours: 1,
        },
        wage_work: WageWork::default(),
        regions: vec![
            region(ForeignCounterpart::Mexico, RegionHolder::RulersOnACut, 25),
            region(ForeignCounterpart::India, RegionHolder::RulersOnACut, 75),
            region(ForeignCounterpart::Canada, RegionHolder::OwnOwners, 99),
        ],
    }
}

fn strike(
    site: u8,
    stands: Option<Level>,
    turns_out: [Option<u16>; 4],
    decided: Option<Level>,
) -> StrikeLevels {
    StrikeLevels {
        workplace: terms(site),
        stands,
        buyers: Buyers::default(),
        asks: vec![AskLevel {
            asked_steps: 2,
            turns_out,
            decided,
        }],
    }
}

fn page() -> ContradictionsPage {
    ContradictionsPage {
        period: 3,
        documented: vec![documented(0xa1, 3, 1), documented(0xb2, 0, 4)],
        owners: vec![vec![struck(1, 100, 300), struck(2, 200, 0)]],
        police: Some(PoliceAgainstOrganization {
            police_hours: 40,
            member_hours: 120,
            state_police_hours: 10,
            federal_hours: 0,
            widest: Some(ForceKind::StatePolice),
        }),
        strikes: vec![
            strike(
                1,
                None,
                [Some(9), Some(5), Some(2), Some(2)],
                Some(Level::Country),
            ),
            strike(2, Some(Level::Crew), [None; 4], None),
        ],
        locals: vec![
            LocalAgainstPolice {
                workplace: terms(1),
                police_hours: 24,
                member_hours: 10,
            },
            LocalAgainstPolice {
                workplace: terms(2),
                police_hours: 0,
                member_hours: 30,
            },
        ],
        sheets: vec![
            AgentSheet {
                actor: SheetActor::Force(ForceKind::CityPd),
                options: vec![
                    option(SheetAct::Wait, None, None, false),
                    option(
                        SheetAct::Detain { member: [0xa1; 32] },
                        Some((24, 576)),
                        Some(Barred::StillLeadsToPeople),
                        false,
                    ),
                    option(
                        SheetAct::Detain { member: [0xb2; 32] },
                        Some((24, 576)),
                        None,
                        true,
                    ),
                ],
            },
            AgentSheet {
                actor: SheetActor::Owner(vec![terms(1), terms(2)]),
                options: vec![
                    option(SheetAct::Wait, None, None, true),
                    option(
                        SheetAct::OrderMachines(terms(1)),
                        None,
                        Some(Barred::EarnsTooLittle),
                        false,
                    ),
                ],
            },
        ],
    }
}

/// The admitted fixture at its live period 3, with both pages on its client.
fn fixture(page: Option<ContradictionsPage>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.contradictions = page;
    client.abroad = Some(abroad());
    app.update();
    app.update();
    app
}

fn offered(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == CONTRADICTIONS && node.display != Display::None)
}

fn read(app: &App, view: Perspective, god_mode: GodMode) -> String {
    let world = app.world();
    contradictions::reading(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
        view,
        god_mode,
    )
}

#[test]
fn the_board_opens_the_reading_where_the_full_view_holds_its_page() {
    assert_eq!(
        contradictions::held(Some(page()), Perspective::PlayerKnowledge),
        None,
        "the organization does not know this"
    );
    let full = contradictions::held(Some(page()), Perspective::FullObserver);
    assert_eq!(full, Some(page()));
    let mut app = fixture(None);
    assert!(!offered(&mut app), "there is nothing to read");
    let mut app = fixture(full);
    assert!(offered(&mut app));
    app.world_mut().write_message(CONTRADICTIONS);
    app.update();
    app.update();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Contradictions
    );
}

#[test]
fn the_regions_that_rulers_on_a_cut_hold_can_be_picked_over_the_reading() {
    let mut app = fixture(Some(page()));
    let held: Vec<Names> = abroad()
        .regions
        .iter()
        .filter(|row| row.standing.holder == RegionHolder::RulersOnACut)
        .filter_map(|row| match row.region {
            EconomicLocation::Foreign(region) => Some(Names::region(region)),
            _ => None,
        })
        .collect();
    assert_ne!(held, []);
    app.world_mut().write_message(CONTRADICTIONS);
    app.update();
    app.update();
    let world = app.world_mut();
    let names: Vec<Names> = world.query::<&Names>().iter(world).cloned().collect();
    assert_eq!(names, held);
}

#[test]
fn each_contradiction_shows_its_sides_who_leads_and_the_gap() {
    let app = fixture(Some(page()));
    let text = read(&app, Perspective::FullObserver, GodMode::On);
    assert!(text.starts_with(contradictions::QUESTION), "{text}");
    for line in [
        // 3 against 5: a lead of 2 in 8; member by member 2 + 4 of 8 stand apart.
        "Over everyone it weighs, the public acts lead, by 25 in 100 · the gap is 75 in 100",
        "1 · Leslie Anvil · new ties 3 · public acts 1 · the new ties lead",
        "2 · Rowan Kiln · new ties 0 · public acts 4 · the public acts lead",
        // 300 against 300 across the owner's two workplaces, which pull opposite ways.
        "One owner, 2 workplaces · the two sides are equal · the gap is 66 in 100",
        "a year of what is asked $100 · stoppages this year cost the owner $300 · the strikers' stoppages lead",
        "Paid police hours spent against us 40 · hours our members gave 120\nour members' hours lead, by 50 in 100 · the gap is 50 in 100",
        // The locals pull apart: 14 of 34, 30 of 30 and the rest's 64 of 96, over the same 160 hours.
        " · police hours 24 · our hours 10 · the police hours lead\n",
        "- No local\u{2019}s own · police hours 16 · our hours 80\nOver those parts, our members' hours lead, by 50 in 100 · the gap is 67 in 100",
        // 100 x 50 against 25 x 100, and against 75 x 100.
        "Mexico · the rulers lead, by 33 in 100 · the gap is 33 in 100",
        "India · the movement's people lead, by 20 in 100 · the gap is 20 in 100",
        "- Detain Leslie Anvil · 24 hours · $576 · no: watching them still leads to new people\n",
        "- Detain Rowan Kiln · 24 hours · $576 · CHOSEN\n",
        "- Wait · CHOSEN\n",
        " · no: it earns too little",
        "\nIt stands at the state, decided at the county",
        " · nobody out in a year · decided at the country · turns out to win, counting buyers in the county 9, the state 5, the country 2, the world 2",
        " · stands at one crew · a year out would not win it · turns out to win, counting buyers in the county no win,",
        "Mexico · the rulers lead, by 33 in 100 · the gap is 33 in 100 · stands at its own country, decided at its own country",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
    assert!(!text.contains("Canada"), "its own owners hold it:\n{text}");
}

#[test]
fn the_reading_says_what_is_missing_and_keeps_what_is_not_public() {
    let empty = ContradictionsPage {
        period: 3,
        documented: Vec::new(),
        owners: Vec::new(),
        police: None,
        locals: Vec::new(),
        strikes: Vec::new(),
        sheets: Vec::new(),
    };
    let app = fixture(Some(empty));
    let text = read(&app, Perspective::FullObserver, GodMode::On);
    for line in [
        "Its file documents nobody it may detain.",
        "No call stands anywhere.",
        "No movement is read yet.",
        "Nobody had anything to answer.",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
    for (view, god_mode) in [
        (Perspective::PlayerKnowledge, GodMode::On),
        (Perspective::FullObserver, GodMode::Off),
    ] {
        assert!(read(&app, view, god_mode).contains("are not public"));
    }
}
