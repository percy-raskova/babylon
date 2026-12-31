//! Where to strike (ADR349): the board opens the forecast of a call at each workplace where our
//! members work, its rows draft a call at the workplace picked, a workplace with no member of
//! ours is refused, the full view adds the inputs and rules, and a forecast the view does not
//! carry is not known and never zero.
use super::super::super::{tests, ActionButton, OrganizerAction, TextPart};
use crate::class_graph::read;
use crate::glance::named::Names;
use crate::navigation::{
    support, GodMode, NavigationSnapshot as At, Perspective, Place as Screen, Workspace,
};
use crate::observer::ObserverSession;
use crate::organizer::call_there::{self, CallThere};
use crate::organizer::strike_cards::Prospect;
use crate::organizer::workspace::DispatchDestination;
use crate::organizer::{
    organize_cards, organize_sites, pay_cuts, presentation, strike_cards, strike_sites, tenants,
    workspace, OrganizerClient, OrganizerInspector,
};
use babylon_persistence::runtime_session::{
    OrganizerChoice, OrganizerStrikeNotice, RuntimeSessionRequest, StrikeEnd, StruckWorkplace,
    Walkout, WorkplaceWalkout,
};
use babylon_practice_contract::{
    OrganizationContract, OrganizerAgitationNotice, OrganizerCountyLandlord,
    OrganizerCountyWorkplace, OrganizerLandlord, OrganizerMemberHours, OrganizerOutcome,
    OrganizerPartnerResponse, OrganizerPayCut, OrganizerPayCuts, OrganizerReceipt,
    OrganizerRefusal, OrganizerRentStrikeEnd, OrganizerStrikeAskForecast, OrganizerStrikeCall,
    OrganizerStrikeDeciderForecast, OrganizerStrikeForecast, OrganizerStrikeHelp,
    OrganizerStrikePeriodForecast, OrganizerStrikeTerms, OrganizerView,
};
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;

const SITES: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::StrikeSites);

/// Our own workplace's terms, as the forecast names them.
const OWN: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [11; 32],
    unit_id: [12; 32],
};

/// Another workplace where the roster holds a slice.
const ELSEWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x15; 32],
    unit_id: [12; 32],
};

/// A workplace where no member of ours works.
const NOWHERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x77; 32],
    unit_id: [12; 32],
};

/// A workplace a fixture forecast is read at: its one household group deciding whole, the hours it has on the
/// rolls, L and the employer's count already.
#[derive(Clone, Copy)]
struct Place {
    household: [u8; 32],
    hours: u64,
    lost: i128,
    count: i128,
}

/// An ask at `place` where its one household group stops whole: periods out with no strike pay and with our fund
/// in `out`, every one a full stoppage costing the employer L.
fn ask(
    asked_steps: u16,
    periods_needed: Option<u32>,
    out: (u32, u32),
    wins_after: Option<u32>,
    place: Place,
) -> OrganizerStrikeAskForecast {
    let periods = (1..=13_u32)
        .map(|period| {
            let count = place.count + place.lost * i128::from(period.min(out.1));
            OrganizerStrikePeriodForecast {
                withheld_hours: if period <= out.1 { place.hours } else { 0 },
                count_micros: count,
            }
        })
        .collect();
    OrganizerStrikeAskForecast {
        asked_steps,
        year_of_ask_micros: i128::from(asked_steps) * 1_040_000_000,
        periods_needed,
        struck_without_fund: out.0,
        struck_with_fund: out.1,
        deciders: vec![OrganizerStrikeDeciderForecast {
            household: place.household,
            members: None,
            hours: place.hours,
            out_without_fund: out.0,
            out_with_fund: out.1,
        }],
        periods,
        wins_after,
    }
}

const FOOD_PLANT: Place = Place {
    household: [0x0a; 32],
    hours: 40,
    lost: 380_000_000,
    count: 0,
};

const OTHER_PLANT: Place = Place {
    household: [0x0b; 32],
    hours: 50,
    lost: 3_000_000_000,
    count: 125_000_000,
};

/// The food plant: the employer loses $380 a period of stoppage against $1,000 of strikers' pay,
/// so no ask wins.
fn losing() -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace: OWN,
        rate_micros_per_hour: 25_000_000,
        hours: 40,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: 380_000_000,
        lost_usual_profit_micros: 380_000_000,
        finished_goods_bps: None,
        unstruck_periods: 13,
        employer_count_micros: 0,
        asks: vec![
            ask(1, Some(3), (1, 2), None, FOOD_PLANT),
            ask(4, Some(11), (2, 4), None, FOOD_PLANT),
        ],
    }
}

/// Another workplace: the employer loses $3,000 a period against $1,000 of strikers' pay, so
/// four steps win after the second period out.
fn winning() -> OrganizerStrikeForecast {
    OrganizerStrikeForecast {
        workplace: ELSEWHERE,
        rate_micros_per_hour: 20_000_000,
        hours: 50,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: 3_000_000_000,
        lost_usual_profit_micros: 3_000_000_000,
        finished_goods_bps: None,
        unstruck_periods: 1,
        employer_count_micros: 125_000_000,
        asks: vec![
            ask(1, Some(1), (1, 2), Some(1), OTHER_PLANT),
            ask(4, Some(2), (2, 3), Some(2), OTHER_PLANT),
        ],
    }
}

fn notice(call: Option<OrganizerStrikeCall>) -> OrganizerStrikeNotice {
    OrganizerStrikeNotice {
        call,
        pay: None,
        fund: None,
    }
}

/// The admitted fixture at its live period 3, with `strike` on its view, `elsewhere` as the other
/// workplaces where we may call and `forecast` as the world's forecast.
fn fixture(
    strike: Option<OrganizerStrikeNotice>,
    elsewhere: Vec<OrganizerStrikeTerms>,
    forecast: Vec<OrganizerStrikeForecast>,
) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.strike = strike;
        view.other_strike_workplaces = elsewhere;
        view.strike_forecast = forecast;
    }
    app.update();
    app.update();
    app
}

/// Bargaining opens on the view's next order, at a county workplace whose raise we won and may ask for again.
pub(crate) fn bargaining(view: &mut OrganizerView) {
    view.strike = Some(notice(None));
    fund(view, Some(200));
    view.other_strike_workplaces = vec![ELSEWHERE];
    view.strike_forecast = vec![losing(), winning()];
    view.county_workplaces = vec![OrganizerCountyWorkplace {
        workplace: ELSEWHERE,
        label: "Wayne County Mills".into(),
    }];
    view.won_contracts = vec![OrganizationContract {
        from_period: 1,
        last_period: view.period + 2,
        ..OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, 1, 1_250_000)
            .expect("one term")
    }];
}

/// The scene that the native capture draws opens bargaining on the next order.
#[test]
fn the_bargaining_scene_opens_bargaining_now() {
    let mut app = both();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    bargaining(client.view.as_mut().expect("the campaign"));
    let news = dispatch_at(&mut app, 3);
    assert!(
        news.contains("BARGAINING OPENS at Wayne County Mills in period 4."),
        "{news}"
    );
}

fn both() -> App {
    fixture(
        Some(notice(None)),
        vec![ELSEWHERE],
        vec![losing(), winning()],
    )
}

#[test]
fn another_screen_reads_a_call_as_the_cards_do_and_drafts_the_same_one() {
    let mut app = both();
    let world = app.world();
    let calls = call_there::calls(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
    );
    let sites: Vec<_> = calls.iter().map(|call| call.site).collect();
    assert_eq!(sites, [OWN.site_id, ELSEWHERE.site_id]);
    assert_eq!((calls[0].hours, calls[1].hours), (Some(40), Some(50)));
    let asks = |call: &CallThere| {
        let asks = call.asks.iter();
        asks.map(|ask| (ask.steps, ask.turns_out, ask.wins_after))
            .collect::<Vec<_>>()
    };
    assert_eq!(asks(&calls[0]), [(1, 2, None), (4, 4, None)]);
    assert_eq!(asks(&calls[1]), [(1, 2, Some(1)), (4, 3, Some(2))]);
    let offers: Vec<_> = calls[1].offers.iter().map(|offer| offer.steps).collect();
    assert_eq!(offers, [1, 4, 8]);
    assert!(calls[1].offers.iter().all(|offer| offer.available));
    // From the market, a press lands on the desk with the call in the plan.
    support::put_at(
        &mut app,
        At::in_game_at(Screen::entering(Workspace::Market)),
    );
    let call = calls[1].clone();
    let draft = move |mut actions: MessageWriter<OrganizerAction>| call.draft(4, &mut actions);
    app.world_mut()
        .run_system_once(draft)
        .expect("the press is taken");
    app.update();
    app.update();
    assert_eq!(
        support::position(&app),
        At::in_game_at(Screen::entering(Workspace::Organizer))
    );
    assert_eq!(
        app.world().resource::<OrganizerClient>().choice(),
        OrganizerChoice::CallStrike {
            asked_steps: 4,
            workplace: Some(ELSEWHERE),
        }
    );
}

#[test]
fn every_name_on_the_strike_page_picks_its_workplace_ours_too() {
    let mut app = both();
    act(&mut app, SITES);
    let world = app.world_mut();
    let picked: Vec<Names> = world.query::<&Names>().iter(world).cloned().collect();
    assert_eq!(picked.len(), 2);
    for workplace in [OWN, ELSEWHERE] {
        assert!(picked.contains(&Names::workplace(workplace.site_id, read::wayne())));
    }
}

/// The app showing only what the player knows. The scene fixture leaves a request in flight
/// once its perspective changes, so only a test that drafts nothing reads it so.
fn as_player(mut app: App) -> App {
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    app.update();
    app
}

fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

fn reading(app: &App, view_shown: Perspective, god_mode: GodMode) -> String {
    strike_sites::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        view_shown,
        god_mode,
    )
}

fn known(app: &App) -> String {
    reading(app, Perspective::PlayerKnowledge, GodMode::Off)
}

fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

fn button_display(app: &mut App, action: OrganizerAction) -> Option<Display> {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| (button.0 == action).then_some(node.display))
}

fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            text.lines().any(|found| found == *line),
            "{line:?} is missing: {text}"
        );
    }
}

fn call(asked_steps: u16, workplace: Option<OrganizerStrikeTerms>) -> OrganizerChoice {
    OrganizerChoice::CallStrike {
        asked_steps,
        workplace,
    }
}

#[test]
fn the_board_opens_where_to_strike_with_the_forecast_at_each_workplace_of_our_members() {
    let mut app = as_player(both());
    assert_eq!(button_display(&mut app, SITES), Some(Display::Flex));
    act(&mut app, SITES);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeSites
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Where to strike"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(
        body,
        known(&app),
        "the player's view paints the known reading"
    );
    assert!(
        body.starts_with("The figures behind the cards, for a call put in period 3\n"),
        "the reading says what it holds: {body}"
    );
    assert_lines(
        &body,
        &[
            "Fixture workplace · our workplace",
            "No ask wins here now. Where to organize lists the county's other workplaces.",
            "The strikers' pay at today's rate · $1,000 a period: 40 hours on the rolls at $25.00 an hour",
            "The employer's loss · $380.00 a period with everyone paid there out; the employer loses $0.38 for each $1 of pay the strikers give up",
            "Ask 2.5% · the employer gives way past $1,040 of losses: 3 periods with everyone out · the strikers hold out 2 periods with our fund, 1 period without · LOSES",
            "Another workplace of our members (site 15151515)",
            "The most a call wins here · 10% after 2 periods",
            "Ask 10% · the employer gives way past $4,160 of losses: 2 periods with everyone out · the strikers hold out 3 periods with our fund, 2 periods without · WINS after 2 periods",
        ],
    );
    let at = |name: &str| body.find(name).expect("the reading lists the workplace");
    assert!(
        at("Another workplace") < at("Fixture workplace"),
        "the best chance leads: {body}"
    );
    assert!(
        !body.contains("RULES · FULL VIEW")
            && !body.contains("Read from ·")
            && !body.contains("premises")
            && !body.contains("Household group"),
        "the known view keeps to the figures behind the cards: {body}"
    );
}

#[test]
fn the_board_separates_the_last_walkout_from_the_forecast_and_keeps_to_our_workplaces() {
    let mut app = as_player(both());
    let row = |workplace, began, hours, end| WorkplaceWalkout {
        workplace,
        walkout: Walkout {
            began,
            turns: 2,
            hours,
            end,
        },
    };
    app.world_mut().resource_mut::<OrganizerClient>().walkouts = vec![
        row(None, 1, 412_160, StrikeEnd::WentBack),
        row(Some(ELSEWHERE), 2, 800, StrikeEnd::Standing),
        row(Some(NOWHERE), 1, 99_999, StrikeEnd::Won),
    ];
    act(&mut app, SITES);
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(body, known(&app));
    assert_lines(&body, &[
        "Last walkout at Fixture workplace · Workers returned to work",
        "412,160 hours withheld over 2 periods starting in period 1",
        "Last walkout at Another workplace of our members (site 15151515) · Workers were out last period",
        "800 hours withheld over 2 periods starting in period 2",
        "The figures behind the cards, for a call put in period 3",
    ]);
    assert!(!body.contains("Household group"));
    for text in [body, reading(&app, Perspective::FullObserver, GodMode::On)] {
        assert!(!text.contains("99,999"));
        assert_eq!(text.matches("Last walkout at").count(), 2);
    }
}

/// Each ending of a walkout has its own words: a call we withdrew must not read as one that won.
#[test]
fn the_last_walkout_says_how_it_ended() {
    for (end, words) in [
        (StrikeEnd::Standing, "Workers were out last period"),
        (StrikeEnd::Won, "The employer gave way"),
        (StrikeEnd::CalledOff, "We withdrew the call"),
        (StrikeEnd::WentBack, "Workers returned to work"),
    ] {
        let mut app = as_player(both());
        app.world_mut().resource_mut::<OrganizerClient>().walkouts = vec![WorkplaceWalkout {
            workplace: None,
            walkout: Walkout {
                began: 1,
                turns: 2,
                hours: 412_160,
                end,
            },
        }];
        let line = format!("Last walkout at Fixture workplace · {words}\n");
        let body = known(&app);
        assert!(body.contains(&line), "{line} is in:\n{body}");
    }
}

/// The words of the board's cards, a card to a string.
fn cards(app: &App) -> (String, Vec<String>) {
    let shown = strike_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("the live view offers a call");
    let cards = shown.prospects.iter().map(Prospect::words).collect();
    (shown.lead, cards)
}

#[test]
fn the_board_leads_with_the_best_chance_and_says_why() {
    let app = both();
    let (lead, told) = cards(&app);
    assert_eq!(
        lead,
        "Best chance: Another workplace of our members (site 15151515). The forecast has a strike there winning 10% more pay in 2 periods."
    );
    assert_eq!(
        told,
        [
            "Another workplace of our members (site 15151515)\nCan win 10% more pay\nAsk for 10%, and everyone paid there walks out.\nThey hold out 3 periods, 1 of them on our strike fund. Winning takes 2.\nIt costs the employer $9,125. They can take $4,160.\nfilled 100%",
            "Fixture workplace\nCan't win now\nAsk for 2.5%, and everyone paid there walks out.\nThey hold out 2 periods, 1 of them on our strike fund. With everyone out, winning takes 3.\nIt costs the employer $760. They can take $1,040.\nfilled 73%",
        ]
    );
}

/// Playing to a first strike, the board said "Can win 20%" while the one ask people were ready for would lose.
#[test]
fn a_win_people_are_not_ready_to_ask_for_sends_us_to_agitate() {
    let ready = |steps: u32| {
        let mut wins_at_ten = winning();
        wins_at_ten.asks[0].wins_after = None;
        let mut app = fixture(
            Some(notice(None)),
            vec![ELSEWHERE],
            vec![losing(), wins_at_ten],
        );
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("fixture status")
            .agitation = Some(OrganizerAgitationNotice {
            workplace_cell: 11,
            neighbourhood_cell: 12,
            agitation_hours: 2,
            workplace_readiness: steps + 1,
            workplace_readiness_after_fade: steps,
            neighbourhood_readiness: 0,
        });
        let (lead, told) = cards(&app);
        (lead, told[0].clone())
    };
    let (lead, card) = ready(3);
    assert_eq!(
        lead,
        "Best chance: Another workplace of our members (site 15151515). A strike there would win, but people aren't ready to ask for enough yet."
    );
    assert!(
        card.contains(
            "People there are ready to ask for 7.5%. Winning takes 10%, so agitate first."
        ),
        "{card}"
    );
    let (lead, card) = ready(4);
    assert!(lead.contains("winning 10% more pay"), "{lead}");
    assert!(!card.contains("ready to ask"), "{card}");
}

/// Read the dispatch with the next order still to be chosen.
fn dispatch_at(app: &mut App, period: u64) -> String {
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.durable_tick = period;
        session.viewed_tick = period;
    }
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the campaign")
        .period = period;
    app.update();
    app.update();
    painted(app, |part| matches!(part, TextPart::Aftermath))
}

fn fund(view: &mut OrganizerView, dues_share_bps: Option<u16>) {
    view.strike.as_mut().expect("strike").fund =
        Some(babylon_practice_contract::OrganizerStrikeFund {
            dues_share_bps,
            ..Default::default()
        });
}

fn dispatch_link(app: &App, inspector: OrganizerInspector) -> OrganizerAction {
    use crate::organizer::workspace_copy::{DatedLink, Destination};
    let session = app.world().resource::<ObserverSession>();
    OrganizerAction::Follow(DatedLink::new(
        session,
        session.viewed_tick,
        Destination::Detail(DispatchDestination::Inspector(inspector)),
    ))
}

/// PF11's example: the contract holds through 121. An order for 120 is chosen at 119.
#[test]
fn bargaining_opens_in_time_to_investigate_then_make_contact() {
    let mut app = both();
    let contract = OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, 64, 1_250_000)
        .expect("one term");
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("the campaign");
        view.county_workplaces = vec![OrganizerCountyWorkplace {
            workplace: ELSEWHERE,
            label: "Wayne County Mills".into(),
        }];
        view.won_contracts = vec![contract];
        fund(view, Some(200));
    }
    assert!(!dispatch_at(&mut app, 118).contains("BARGAINING"));
    let news = dispatch_at(&mut app, 119);
    assert_lines(
        &news,
        &[
            "BARGAINING OPENS at Wayne County Mills in period 120. We won $1.25 more an hour through period 121. Choose Investigate now, then Organize here. A successful contact puts our demand on record. Without a new demand or a strike call for period 122, the contract renews.",
        ],
    );
    assert_eq!(news.matches("BARGAINING OPENS").count(), 1);
    let link = dispatch_link(&app, OrganizerInspector::OrganizeSites);
    assert_eq!(button_display(&mut app, link), Some(Display::Flex));
    act(&mut app, link);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::OrganizeSites
    );
    let board = organize_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("the link leads to the county board");
    assert!(board.words().starts_with(
        "Bargaining at Wayne County Mills runs through period 121. Choose Investigate now"
    ));
    let words = board.words();
    for told in [
        "Unless we ask again, the raise we have renews.",
        "We won $1.25 more an hour there, through period 121.",
    ] {
        assert!(words.contains(told), "{words}");
    }
    assert!(!words.contains("Already won"), "{words}");
    let acts = organize_cards::shown_acts(app.world_mut());
    assert!(acts.contains(&OrganizerChoice::OrganizeAt {
        workplace: ELSEWHERE
    }));
    act(&mut app, OrganizerAction::CloseInspector);
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the campaign")
        .investigated_workplaces =
        vec![babylon_practice_contract::OrganizerInvestigatedWorkplace {
            workplace: ELSEWHERE,
            period: 120,
        }];
    assert!(!dispatch_at(&mut app, 120).contains("BARGAINING OPENS"));
    assert!(known(&app).contains("Bargaining through period 121. Choose Organize here"));
    assert!(!dispatch_at(&mut app, 121).contains("BARGAINING OPENS"));
    assert!(cards(&app)
        .1
        .iter()
        .any(|card| card.contains("Can win 10%")));
}

#[test]
fn bargaining_prioritizes_the_last_contact_and_only_counts_a_fresh_demand() {
    use babylon_practice_contract::{OrganizerInvestigatedWorkplace, OrganizerOrganizingDemand};
    let mut app = both();
    let foundry = county_place(0x31);
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("the campaign");
        fund(view, Some(200));
        view.county_workplaces = vec![
            OrganizerCountyWorkplace {
                workplace: ELSEWHERE,
                label: "Mills".into(),
            },
            OrganizerCountyWorkplace {
                workplace: foundry,
                label: "Foundry".into(),
            },
        ];
        view.won_contracts = vec![
            OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, 64, 1_250_000)
                .expect("later"),
            OrganizationContract::won(foundry.site_id, foundry.unit_id, 63, 750_000)
                .expect("sooner"),
        ];
        view.investigated_workplaces = vec![OrganizerInvestigatedWorkplace {
            workplace: foundry,
            period: 115,
        }];
        view.organizing_demands = vec![OrganizerOrganizingDemand {
            workplace: foundry,
            period: 118,
        }];
    }
    let board = |app: &App| {
        organize_cards::shown(
            app.world().resource::<OrganizerClient>(),
            app.world().resource::<ObserverSession>(),
        )
        .expect("county workplaces")
        .words()
    };
    dispatch_at(&mut app, 119);
    let earlier = board(&app);
    assert!(
        earlier.starts_with("Bargaining at Foundry runs through period 120."),
        "{earlier}"
    );
    assert!(earlier.contains("earlier demand"), "{earlier}");
    assert!(!earlier.contains("We're asking"));
    assert!(earlier.contains("There's no forecast for this period. A forecast needs wage records and hours from a period without a strike."), "{earlier}");
    assert!(!earlier.contains("Nobody there was paid"), "{earlier}");
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the campaign")
        .organizing_demands[0]
        .period = 119;
    let fresh = board(&app);
    assert!(
        fresh.starts_with("Bargaining at Mills runs through period 121."),
        "{fresh}"
    );
    assert!(fresh.contains("Our demand is on record."), "{fresh}");
}

#[test]
fn bargaining_without_dues_cannot_recommend_a_county_contact() {
    let mut app = both();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("the campaign");
        fund(view, None);
        view.county_workplaces = vec![OrganizerCountyWorkplace {
            workplace: ELSEWHERE,
            label: "Mills".into(),
        }];
        view.won_contracts =
            vec![
                OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, 64, 1_250_000)
                    .expect("term"),
            ];
    }
    let news = dispatch_at(&mut app, 119);
    assert!(news.contains("BARGAINING OPENS at Mills"));
    assert!(!news.contains("Organize here"), "{news}");
    let link = dispatch_link(&app, OrganizerInspector::OrganizeSites);
    assert_eq!(button_display(&mut app, link), None);
}

#[test]
fn bargaining_at_home_never_offers_a_county_contact_or_an_early_call() {
    let mut app = fixture(Some(notice(None)), Vec::new(), Vec::new());
    let contract = OrganizationContract::won(OWN.site_id, OWN.unit_id, 4, 1_250_000).expect("term");
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the campaign")
        .won_contracts = vec![contract];
    let news = dispatch_at(&mut app, contract.bargaining_opens() - 1);
    assert!(
        news.contains("BARGAINING OPENS at Fixture workplace"),
        "{news}"
    );
    assert!(!news.contains("Organize here"));
    let link = dispatch_link(&app, OrganizerInspector::StrikeSites);
    assert_eq!(button_display(&mut app, link), Some(Display::Flex));
    act(&mut app, link);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeSites
    );
    assert_eq!(strike_cards::shown_calls(app.world_mut()), Vec::new());
    assert!(cards(&app).1[0].contains(
        "A new strike call must wait until the contract ends. Unless we ask again, the raise we have renews."
    ));
}

#[test]
fn a_missing_forecast_does_not_cancel_the_contract() {
    let mut app = fixture(Some(notice(None)), vec![ELSEWHERE], vec![losing()]);
    let contract = OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, 4, 1_250_000)
        .expect("term");
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the campaign")
        .won_contracts = vec![contract];
    act(&mut app, SITES);
    let calls = strike_cards::shown_calls(app.world_mut());
    assert!(!calls.is_empty(), "our own workplace is still available");
    assert!(
        !calls.iter().any(|choice| matches!(choice,
            OrganizerChoice::CallStrike { workplace: Some(at), .. } if *at == ELSEWHERE
        )),
        "the covered workplace cannot be called even without a forecast"
    );
    assert!(known(&app).contains("Another workplace of our members (site 15151515): $1.25"));
}

#[test]
fn a_place_we_have_won_takes_no_call_until_its_contract_ends() {
    let mut app = both();
    let contract = OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, 4, 1_250_000)
        .expect("a term");
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        assert!(!strike_sites::none_wins(view));
        view.won_contracts = vec![contract];
        assert!(
            strike_sites::none_wins(view),
            "no call may go where one would win"
        );
    }
    let (_, told) = cards(&app);
    assert_eq!(
        told[1],
        format!(
            "Another workplace of our members (site 15151515)\nAlready won\nWe won $1.25 more an hour there. The contract holds through period {}, and we can't call again before it ends.",
            contract.last_period
        )
    );
    act(&mut app, SITES);
    assert!(
        !strike_cards::shown_calls(app.world_mut())
            .iter()
            .any(|choice| matches!(choice, OrganizerChoice::CallStrike { workplace: Some(at), .. } if *at == ELSEWHERE)),
        "no call is offered there"
    );
}

#[test]
fn a_board_with_no_win_says_so_and_promises_nothing() {
    let app = fixture(Some(notice(None)), Vec::new(), vec![losing()]);
    assert_eq!(
        cards(&app).0,
        "A strike now would lose: the employer can take more than it would cost them."
    );

    let mut idle = losing();
    for ask in &mut idle.asks {
        (ask.struck_with_fund, ask.struck_without_fund) = (0, 0);
        for period in &mut ask.periods {
            period.withheld_hours = 0;
            period.count_micros = 0;
        }
    }
    let app = fixture(Some(notice(None)), Vec::new(), vec![idle]);
    let (lead, told) = cards(&app);
    assert_eq!(lead, "Nobody would walk out for us yet.");
    assert_eq!(
        told,
        ["Fixture workplace\nCan't win now\nNobody there would walk out, whatever we ask.\nThe employer can take $1,040 of losses.\nfilled 0%"]
    );
}

#[test]
fn a_part_stoppage_is_told_by_what_its_hours_cost_the_employer() {
    let app = fixture(
        Some(notice(None)),
        vec![ELSEWHERE],
        vec![losing(), part_stoppage()],
    );
    let (lead, told) = cards(&app);
    assert_eq!(
        lead,
        "Best chance: Another workplace of our members (site 15151515). The forecast has a strike there winning 20% more pay in 11 periods."
    );
    assert_eq!(
        told[0],
        "Another workplace of our members (site 15151515)\nCan win 20% more pay\nAsk for 20%, and 25% of the work there stops.\nThey hold out 13 periods, all on our strike fund. Winning takes 11.\nIt costs the employer $3,250. They can take $2,600.\nfilled 100%"
    );
}

/// The forecast counts what the employer sells from stock (ADR406 R3); the card says how long that lasts, and of two
/// places that win the one with less leads.
#[test]
fn a_card_tells_the_stock_and_the_least_of_it_leads() {
    let line = |stock: Option<u64>| {
        let mut forecast = winning();
        forecast.finished_goods_bps = stock;
        let app = fixture(
            Some(notice(None)),
            vec![ELSEWHERE],
            vec![losing(), forecast],
        );
        cards(&app).1[0]
            .lines()
            .find(|line| line.contains("stock"))
            .map(str::to_owned)
    };
    assert_eq!(line(None), None, "it makes nothing it can hold");
    for (bps, told) in [
        (99, "It has no finished stock to sell from."),
        (300, "Its stock covers less than 0.1 periods of sales."),
        (10_000, "Its stock covers 1 period of sales."),
        (14_400, "Its stock covers 1.4 periods of sales."),
    ] {
        assert_eq!(line(Some(bps)).as_deref(), Some(told));
    }

    let mut ours = winning();
    ours.workplace = OWN;
    ours.finished_goods_bps = Some(9_000);
    let mut theirs = winning();
    theirs.finished_goods_bps = Some(1_000);
    let app = fixture(Some(notice(None)), vec![ELSEWHERE], vec![ours, theirs]);
    assert!(
        cards(&app).1[0].starts_with("Another workplace"),
        "the least stock leads"
    );
}

#[test]
fn a_workplace_with_no_forecast_comes_last_and_says_why() {
    let app = fixture(Some(notice(None)), vec![ELSEWHERE], vec![losing()]);
    let (_, told) = cards(&app);
    assert_eq!(
        told[1],
        "Another workplace of our members (site 15151515)\nNot known\nThere's no forecast for this period. A forecast needs wage records and hours from a period without a strike."
    );
    let app = fixture(Some(notice(None)), Vec::new(), Vec::new());
    assert_eq!(
        cards(&app).0,
        "There's no forecast of a strike this period."
    );
}

/// The period's news opens with a win, and says how a standing call goes; the board keeps what we have won.
#[test]
fn the_dispatch_says_we_won_and_how_a_standing_call_goes() {
    let mut app = both();
    let news = |app: &mut App| painted(app, |part| matches!(part, TextPart::Aftermath));
    assert!(!news(&mut app).contains("STRIKE") && !news(&mut app).contains("OUR CALL"));
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        // The rule keeps the hours the call was put on, so its price is not the forecast's $4,160 of a new call.
        client.standing_asks = vec![StruckWorkplace {
            workplace: ELSEWHERE,
            year_of_ask_micros: 3_900_000_000,
            stoppages_micros: 125_000_000,
        }];
        let view = client.view.as_mut().expect("fixture status");
        view.strike = Some(notice(Some(OrganizerStrikeCall {
            asked_steps: 4,
            called_period: 2,
            workplace: Some(ELSEWHERE),
            line: None,
        })));
        let place = view.strike_forecast[0].workplace;
        view.won_contracts = vec![OrganizationContract::won(
            place.site_id,
            place.unit_id,
            view.period + 1,
            1_250_000,
        )
        .expect("a contract of one term")];
    }
    app.update();
    app.update();
    let text = news(&mut app);
    assert!(
        text.starts_with("WE WON THE STRIKE. The employer gave way.\nFixture workplace: $1.25 more an hour, from period 4 through "),
        "{text}"
    );
    assert!(
        text.contains("OUR CALL STANDS at Another workplace of our members (site 15151515) since period 2: 10% more an hour. Stoppages there have cost the employer $125.00 within the year; it gives way past $3,900."),
        "{text}"
    );
    assert!(
        known(&app).contains(
            "What our calls have won:\nFixture workplace: $1.25 more an hour, from period 4"
        ),
        "the board keeps what we have won"
    );
}

/// A workplace of the county where we have no members, named by `id`.
fn county_place(id: u8) -> OrganizerStrikeTerms {
    OrganizerStrikeTerms {
        site_id: [id; 32],
        unit_id: [12; 32],
    }
}

/// A cut of pay from `old` to `new` cents an hour at a workplace that opened the campaign at `opening`.
fn pay_cut(
    workplace: OrganizerStrikeTerms,
    [old, new, opening]: [i128; 3],
    workers: u64,
) -> OrganizerPayCut {
    OrganizerPayCut {
        workplace,
        old_rate_micros_per_hour: old * 10_000,
        new_rate_micros_per_hour: new * 10_000,
        opening_rate_micros_per_hour: opening * 10_000,
        workers,
    }
}

fn with_pay_cuts(cuts: OrganizerPayCuts) -> App {
    let mut app = both();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.county_workplaces = [
            (0x30, "Banks"),
            (0x31, "Retail"),
            (0x32, "Transport"),
            (0x33, "Schools"),
        ]
        .into_iter()
        .chain([(0x34, "Hospitals"), (0x35, "Mills"), (0x36, "Offices")])
        .map(|(id, trade)| OrganizerCountyWorkplace {
            workplace: county_place(id),
            label: format!("Fixture County: {trade}"),
        })
        .collect();
        view.pay_cuts = Some(cuts);
    }
    app.update();
    app.update();
    app
}

/// The period's news tells a cut where our members work whole, with what a call there would win; counts the
/// county's first cuts and tells the biggest; counts the workplaces that cut again and tells the deepest; and gives
/// the rest of the country a line. It leads to the board that answers each.
#[test]
fn the_dispatch_tells_who_cut_pay_and_leads_to_the_board_that_answers_it() {
    let mut app = with_pay_cuts(OrganizerPayCuts {
        county: vec![
            pay_cut(OWN, [2_000, 1_950, 2_100], 14_000),
            pay_cut(ELSEWHERE, [2_000, 1_950, 2_000], 1),
            pay_cut(county_place(0x31), [1_600, 1_560, 1_600], 900),
            pay_cut(county_place(0x32), [3_604, 3_514, 3_604], 5_589),
            pay_cut(county_place(0x33), [1_900, 1_853, 2_000], 100),
            pay_cut(county_place(0x34), [1_800, 1_755, 2_000], 200),
            pay_cut(county_place(0x35), [1_700, 1_658, 2_000], 300),
            pay_cut(county_place(0x36), [1_950, 1_901, 2_000], 400),
        ],
        elsewhere_workplaces: 2_649,
        elsewhere_workers: 1_234_567,
    });
    let text = painted(&mut app, |part| matches!(part, TextPart::Aftermath));
    assert_lines(
        &text,
        &[
            "PAY CUT WHERE OUR MEMBERS WORK. Fixture workplace cut the pay of 14,000 people from $20.00 to $19.50 an hour, a cut of 2.5%. Pay there is 7.1% under what it was when the campaign opened. No call there is sure to win now.",
            "PAY CUT WHERE OUR MEMBERS WORK. Another workplace of our members (site 15151515) cut the pay of 1 person from $20.00 to $19.50 an hour, a cut of 2.5%. A call there now would win up to 10%.",
            "2 workplaces in the county cut pay for the first time, for 6,489 people. The biggest is Transport: 5,589 people there go from $36.04 to $35.14 an hour, a cut of 2.5%.",
            "4 workplaces in the county cut pay again, for 1,000 people. Pay has fallen furthest at Mills: 300 people there are down to $16.58 an hour, 17.1% less than when the campaign opened.",
            "In the rest of the country, 2,649 workplaces cut the pay of 1,234,567 people.",
        ],
    );
    let ours = text.find("PAY CUT WHERE OUR").expect("our cut");
    let county = text
        .find("cut pay for the first time")
        .expect("the county's");
    assert!(ours < county, "a cut where our members work leads: {text}");
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        pay_cuts::news(view).boards,
        vec![
            (
                "Where to strike",
                DispatchDestination::Inspector(OrganizerInspector::StrikeSites)
            ),
            (
                "Where to organize",
                DispatchDestination::Inspector(OrganizerInspector::OrganizeSites)
            )
        ]
    );
    assert_lines(
        &known(&app),
        &["Pay there · cut at the close from $20.00 to $19.50 an hour, a cut of 2.5%, for 14,000 people; 7.1% under what it was when the campaign opened"],
    );
    let board = organize_sites::reading(
        client,
        app.world().resource::<ObserverSession>(),
        Perspective::PlayerKnowledge,
        GodMode::Off,
    );
    assert_lines(
        &board,
        &["Pay there · cut at the close from $36.04 to $35.14 an hour, a cut of 2.5%, for 5,589 people"],
    );
    let cards = organize_cards::shown(client, app.world().resource::<ObserverSession>())
        .expect("the county has workplaces")
        .words();
    assert!(
        cards.contains("It cut pay to $35.14 an hour, for 5,589 people."),
        "{cards}"
    );
    let at = |trade: &str| {
        cards
            .find(&format!("\n{trade}: "))
            .expect("the board has a card for the workplace")
    };
    assert!(
        at("Transport") < at("Retail") && at("Schools") < at("Banks"),
        "a cut of the most people leads, and a workplace with no cut follows: {cards}"
    );
}

/// A lost strike says why the landlord could wait for the court.
fn a_lost_strike_says_why_the_landlord_could_wait(view: &mut OrganizerView) {
    view.landlords[0].strike_end = Some(OrganizerRentStrikeEnd::Lost);
    for (mortgage, why) in [
        (
            1,
            "Until it ruled, the landlord could still pay its lender.",
        ),
        (
            0,
            "The landlord owes no lender, so it could wait for the ruling.",
        ),
    ] {
        view.landlords[0].mortgage_due_micros = mortgage;
        let news = tenants::news(view);
        assert!(
            news.strikes.first().is_some_and(|line| line.ends_with(why)),
            "{news:?}"
        );
    }
}

/// The home screen says how a rent strike of ours ended before how another stands, and says one that was just called.
fn our_rent_strike_leads_the_home_screen(view: &OrganizerView) {
    let mut view = view.clone();
    let told = |view: &OrganizerView| tenants::our_strike(view).expect("a strike of ours");
    assert!(told(&view).starts_with("The rent strike at Linwood was lost"));
    assert!(tenants::pause_message(&view)
        .is_some_and(|text| text.starts_with("Play paused: The rent strike at Linwood was lost")));
    view.landlords[0].strike_end = None;
    assert!(told(&view).starts_with("RENT STRIKE at Dexter: 40 homes"));
    assert_eq!(
        tenants::pause_message(&view),
        None,
        "one that stands pauses nothing"
    );
    view.landlords[1].striking = 0;
    assert_eq!(tenants::our_strike(&view), None);
    view.receipts = vec![tenant_receipt(
        &view,
        OrganizerChoice::CallRentStrike { landlord: 8 },
    )];
    assert_eq!(
        told(&view),
        "We called a rent strike at Dexter. Its homes put their rent aside from this period on."
    );
}

/// What the live period's receipt says of an act with tenants.
pub(crate) fn tenant_receipt(view: &OrganizerView, choice: OrganizerChoice) -> OrganizerReceipt {
    OrganizerReceipt {
        receipt_id: [3; 32],
        commitment_id: Some([4; 32]),
        actor_id: view.actor_id,
        period: view.period,
        choice,
        standing_work: false,
        outcome: OrganizerOutcome::TenantsMet,
        hours_spent: 2,
        partner_actor_id: None,
        partner_response: OrganizerPartnerResponse::NotRequested,
        observation_ids: vec![],
        contact_product_id: None,
        time_use: vec![],
    }
}

/// How a rent strike went leads the period's news, and the county's evictions are told after our own work. Both
/// lead to the page of the landlords.
#[test]
fn the_dispatch_tells_how_a_rent_strike_went_and_whom_landlords_put_out() {
    let mut app = both();
    let landlord =
        |landlord, striking, strike_end: Option<OrganizerRentStrikeEnd>| OrganizerLandlord {
            landlord,
            homes: 48,
            let_homes: 45,
            behind: 3,
            filed: 700,
            ordered: 1,
            evicted: 600,
            stopped: 0,
            closed_to_a_record: if strike_end.is_some() { 0 } else { 23 },
            organized: 40,
            striking,
            strike_periods: u64::from(striking > 0),
            strike_end,
            sitting_rent_micros: 702_000_000,
            asking_rent_micros: 702_000_000,
            mortgage_due_micros: 0,
            homes_to_win: None,
            withheld_micros: i128::from(striking) * 702_000_000,
            receiver: false,
        };
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.county_landlords = [(7, "Linwood"), (8, "Dexter")]
            .map(|(landlord, label)| OrganizerCountyLandlord {
                landlord,
                label: label.into(),
                many: false,
            })
            .to_vec();
        view.landlords = vec![
            landlord(7, 0, Some(OrganizerRentStrikeEnd::Won)),
            landlord(8, 40, None),
        ];
    }
    app.update();
    app.update();
    let text = painted(&mut app, |part| matches!(part, TextPart::Aftermath));
    assert_lines(
        &text,
        &[
            "THE TENANTS WON at Linwood: the landlord gave way. The rent is now $702 a period, and people with an eviction on record can rent there.",
            "RENT STRIKE at Dexter: 40 homes are withholding their rent, $28,080 so far.",
            "EVICTIONS in the county: the court's officers put 1,200 households out, and landlords filed to evict from 1,400 homes.",
        ],
    );
    let at = |words: &str| text.find(words).expect("told");
    assert!(at("THE TENANTS WON") < at("EVICTIONS"), "{text}");
    let client = app.world().resource::<OrganizerClient>();
    let mut view = client.view.clone().expect("fixture status");
    for (choice, named) in [
        (
            OrganizerChoice::MeetTenants { landlord: 7 },
            "Meet the tenants of Linwood",
        ),
        (
            OrganizerChoice::CallRentStrike { landlord: 8 },
            "Call a rent strike at Dexter",
        ),
    ] {
        assert_eq!(super::presentation::choice_at(Some(&view), choice), named);
    }
    a_lost_strike_says_why_the_landlord_could_wait(&mut view);
    our_rent_strike_leads_the_home_screen(&view);
    // The period we met a landlord's tenants says how large their committee is and what makes the landlord give way.
    view.landlords.truncate(1);
    view.landlords[0].strike_end = None;
    view.landlords[0].homes_to_win = Some(22);
    view.receipts = vec![tenant_receipt(
        &view,
        OrganizerChoice::MeetTenants { landlord: 7 },
    )];
    assert_eq!(
        tenants::news(&view).strikes,
        ["THE TENANTS' COMMITTEE at Linwood: 40 of 45 homes are in it, and this meeting's homes join next period. As things stand, the landlord has to give way if 22 homes hold back rent."]
    );
    // In the first periods landlords file, and the court hasn't sent anyone yet.
    view.landlords[0].evicted = 0;
    assert_eq!(
        tenants::news(&view).evictions.as_deref(),
        Some("EVICTIONS in the county: the court's officers put nobody out, and landlords filed to evict from 700 homes.")
    );
    view.landlords.clear();
    assert_eq!(tenants::news(&view), tenants::HomesNews::default());
}

/// A close that cut nobody's pay is no news, and neither is one the view does not hold.
#[test]
fn a_close_with_no_pay_cut_is_no_news() {
    for mut app in [both(), with_pay_cuts(OrganizerPayCuts::default())] {
        let text = painted(&mut app, |part| matches!(part, TextPart::Aftermath));
        assert!(
            !text.contains("PAY CUT") && !text.contains("rest of the country"),
            "{text}"
        );
    }
}

#[test]
fn the_full_view_adds_what_each_figure_is_read_from_and_the_rules() {
    let app = both();
    let full = reading(&app, Perspective::FullObserver, GodMode::On);
    assert_lines(
        &full,
        &[
            "Read from · the mean profit of 13 unstruck periods; stoppages there have cost the employer $0.00 within the year",
            "Read from · the mean profit of 1 unstruck period; stoppages there have cost the employer $125.00 within the year",
            "Ask 10% (4 steps) · the employer gives way after 2 periods of full stoppage · hours are withheld there 2 periods with no strike pay, 3 periods with our fund · WINS after 2 periods · a year of the ask: $4,160",
            "3. A period with every waged hour there withheld costs the employer its usual profit and the wear of its machines, which age whether or not anyone runs them. Where owners or their unpaid family work there too they keep working, and the employer loses the part of that profit and wear that the waged hours make, by hours on the rolls. A maker with finished goods on hand sells from them until they run out, and keeps the profit on what it sells. A period with only some hours withheld is struck too, and it costs the employer the part of that profit and wear that those hours make. The close counts it the same way.",
            "  Household group 1, deciding as one · 40 hours a period · out 1 period with no strike pay, 2 periods with our fund",
            "  Hours withheld each period, with our fund · 50 · 50 · 50 · 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0 · 0",
            "RULES · FULL VIEW",
        ],
    );
    // The player's own view keeps to what the organization knows, whatever god mode allows.
    assert_eq!(
        reading(&app, Perspective::PlayerKnowledge, GodMode::On),
        known(&app)
    );
    assert_eq!(
        reading(&app, Perspective::FullObserver, GodMode::Off),
        known(&app)
    );
}

/// A part stoppage elsewhere: our member share of one household stops with our fund, ten of the forty hours there,
/// and the rest of its group never does. Each such period costs the employer a quarter of what a full stoppage does.
fn part_stoppage() -> OrganizerStrikeForecast {
    let household = [0x0c; 32];
    let lost: i128 = 1_000_000_000;
    OrganizerStrikeForecast {
        workplace: ELSEWHERE,
        rate_micros_per_hour: 25_000_000,
        hours: 40,
        strikers_pay_micros: 1_000_000_000,
        lost_profit_micros: lost,
        lost_usual_profit_micros: lost,
        finished_goods_bps: None,
        unstruck_periods: 13,
        employer_count_micros: 0,
        asks: vec![OrganizerStrikeAskForecast {
            asked_steps: 8,
            year_of_ask_micros: 2_600_000_000,
            periods_needed: Some(3),
            struck_without_fund: 0,
            struck_with_fund: 13,
            deciders: vec![
                OrganizerStrikeDeciderForecast {
                    household,
                    members: None,
                    hours: 30,
                    out_without_fund: 0,
                    out_with_fund: 0,
                },
                OrganizerStrikeDeciderForecast {
                    household,
                    members: Some(1),
                    hours: 10,
                    out_without_fund: 0,
                    out_with_fund: 13,
                },
            ],
            periods: (1..=13)
                .map(|period| OrganizerStrikePeriodForecast {
                    withheld_hours: 10,
                    count_micros: lost / 4 * period,
                })
                .collect(),
            wins_after: Some(11),
        }],
    }
}

#[test]
fn a_part_stoppage_shows_who_stops_and_what_their_hours_cost_the_employer() {
    let app = fixture(
        Some(notice(None)),
        vec![ELSEWHERE],
        vec![losing(), part_stoppage()],
    );
    assert_lines(
        &known(&app),
        &[
            "The most a call wins here · 20% after 11 periods",
            "Ask 20% · the employer gives way past $2,600 of losses: 3 periods with everyone out · the strikers hold out 13 periods with our fund, 0 periods without · WINS after 11 periods",
        ],
    );
    assert_lines(
        &reading(&app, Perspective::FullObserver, GodMode::On),
        &[
            "Ask 20% (8 steps) · the employer gives way after 3 periods of full stoppage · hours are withheld there 0 periods with no strike pay, 13 periods with our fund · WINS after 11 periods · a year of the ask: $2,600",
            "  Our members, 1 household of household group 1 · 10 hours a period · out 0 periods with no strike pay, 13 periods with our fund",
            "  The rest of household group 1 · 30 hours a period · out 0 periods with no strike pay, 0 periods with our fund",
            "  Hours withheld each period, with our fund · 10 · 10 · 10 · 10 · 10 · 10 · 10 · 10 · 10 · 10 · 10 · 10 · 10",
            "  The employer's count at each close · $250.00 · $500.00 · $750.00 · $1,000 · $1,250 · $1,500 · $1,750 · $2,000 · $2,250 · $2,500 · $2,750 · $3,000 · $3,250",
        ],
    );
}

#[test]
fn a_row_drafts_a_call_at_the_workplace_picked_and_the_card_names_it() {
    let mut app = both();
    act(&mut app, SITES);
    let shown = strike_cards::shown_calls(app.world_mut());
    for workplace in [None, Some(ELSEWHERE)] {
        for steps in [1, 4, babylon_practice_contract::ORGANIZER_MAX_ASKED_STEPS] {
            assert!(shown.contains(&call(steps, workplace)), "{shown:?}");
        }
    }
    let elsewhere = OrganizerAction::Choose(call(4, Some(ELSEWHERE)));
    assert_eq!(button_display(&mut app, elsewhere), Some(Display::Flex));
    act(&mut app, elsewhere);
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.choice(), call(4, Some(ELSEWHERE)));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "drafting the call returns to the board, where it is reviewed like any ruling"
    );
    let view = client.view.as_ref().expect("fixture status");
    let terms = presentation::approach(view, call(4, Some(ELSEWHERE)));
    assert!(
        terms.contains(
            "At Another workplace of our members (site 15151515) · everyone who works there"
        ),
        "{terms}"
    );
    assert!(
        !terms.contains("for your own households"),
        "a call elsewhere is not money to our own households: {terms}"
    );
}

/// The reading says what the most a call wins is, so its row drafts that ask too, where it is none of the three
/// every workplace has.
#[test]
fn a_row_drafts_the_most_that_a_call_wins_there() {
    let mut forecast = winning();
    forecast
        .asks
        .insert(1, ask(3, Some(2), (2, 3), Some(2), OTHER_PLANT));
    forecast.asks[2].wins_after = None;
    let mut app = fixture(
        Some(notice(None)),
        vec![ELSEWHERE],
        vec![losing(), forecast],
    );
    act(&mut app, SITES);
    assert_lines(
        &known(&app),
        &["The most a call wins here · 7.5% after 2 periods"],
    );
    let shown = strike_cards::shown_calls(app.world_mut());
    assert!(shown.contains(&call(3, Some(ELSEWHERE))), "{shown:?}");
    assert!(
        !shown.contains(&call(3, None)),
        "no ask wins at our own workplace: {shown:?}"
    );
}

#[test]
fn a_call_at_a_workplace_where_no_member_works_is_refused() {
    let app = both();
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        workspace::strike_refusal(view, call(1, Some(NOWHERE))),
        Some(OrganizerRefusal::StrikeWorkplaceWithoutMembers)
    );
    assert_eq!(
        workspace::strike_refusal(view, call(1, Some(ELSEWHERE))),
        None
    );
    assert_eq!(workspace::strike_refusal(view, call(1, None)), None);

    // Our strike takes no second call where it stands, a call anywhere else spreads it (ADR506), and the reading says
    // where it is.
    let app = fixture(
        Some(notice(Some(OrganizerStrikeCall {
            asked_steps: 4,
            called_period: 2,
            workplace: Some(ELSEWHERE),
            line: None,
        }))),
        vec![ELSEWHERE],
        vec![losing(), winning()],
    );
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        workspace::strike_refusal(view, call(1, Some(ELSEWHERE))),
        Some(OrganizerRefusal::StrikeAlreadyCalled)
    );
    assert_eq!(workspace::strike_refusal(view, call(1, None)), None);
    assert_lines(
        &known(&app),
        &[
            "Our strike stands:",
            "Another workplace of our members (site 15151515) since period 2",
            "A call at another workplace takes the same strike there. One fund pays everyone out, so each figure above for another workplace is what the fund would do for it alone.",
        ],
    );
}

#[test]
fn a_strike_at_two_workplaces_names_both_everywhere_it_is_told() {
    let first = OrganizerStrikeCall {
        asked_steps: 4,
        called_period: 2,
        workplace: Some(ELSEWHERE),
        line: None,
    };
    let mut app = fixture(
        Some(notice(Some(first))),
        vec![ELSEWHERE],
        vec![losing(), winning()],
    );
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike_spread = vec![OrganizerStrikeCall {
        asked_steps: 1,
        called_period: 3,
        workplace: None,
        line: None,
    }];
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    for workplace in [None, Some(ELSEWHERE)] {
        assert_eq!(
            workspace::strike_refusal(view, call(1, workplace)),
            Some(OrganizerRefusal::StrikeAlreadyCalled)
        );
    }
    let both = format!(
        "Another workplace of our members (site 15151515) and {}",
        view.workplace_label
    );
    let (lead, _) = cards(&app);
    assert_eq!(
        lead,
        format!("Our strike stands at {both} since period 2. Call people out anywhere else and it spreads there.")
    );
    let news = strike_sites::standing_news(view, &[]).expect("the strike is news");
    assert_eq!(news.lines().count(), 2, "{news}");
    assert!(news.contains("since period 2: ") && news.contains("since period 3: "));
    assert_lines(
        &known(&app),
        &[&format!("{} since period 3", view.workplace_label)],
    );
}

/// The two workplaces with our strike at `ELSEWHERE`, and what members who work elsewhere can do for it.
fn helped(sent_to: Option<OrganizerStrikeTerms>) -> App {
    let standing = OrganizerStrikeCall {
        asked_steps: 4,
        called_period: 2,
        workplace: Some(ELSEWHERE),
        line: None,
    };
    let mut app = fixture(
        Some(notice(Some(standing))),
        vec![ELSEWHERE],
        vec![losing(), winning()],
    );
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike_help = Some(OrganizerStrikeHelp {
        stands_at: vec![ELSEWHERE],
        someone_to_send: true,
        sent_to,
    });
    app.update();
    act(&mut app, SITES);
    app
}

const fn send(to: OrganizerMemberHours) -> OrganizerChoice {
    OrganizerChoice::SendMembers { to }
}

#[test]
fn members_who_work_elsewhere_are_sent_to_the_strike_from_its_card_and_brought_back_there() {
    let to_it = send(OrganizerMemberHours::Strike(ELSEWHERE));
    let back = send(OrganizerMemberHours::Workplaces);
    let orders = |app: &mut App| -> Vec<OrganizerChoice> {
        strike_cards::shown_calls(app.world_mut())
            .into_iter()
            .filter(|choice| matches!(choice, OrganizerChoice::SendMembers { .. }))
            .collect()
    };
    let mut app = helped(None);
    assert_eq!(orders(&mut app), [to_it], "one card, where the strike is");
    assert_eq!(
        button_display(&mut app, OrganizerAction::Choose(to_it)),
        Some(Display::Flex)
    );
    act(&mut app, OrganizerAction::Choose(to_it));
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.choice(), to_it);
    let view = client.view.as_ref().expect("fixture status");
    assert_lines(
        &presentation::approach(view, to_it),
        &[
            "A standing order; no organizer-hours",
            "At Another workplace of our members (site 15151515)",
            "It ends with the strike there",
        ],
    );

    let mut app = helped(Some(ELSEWHERE));
    assert_eq!(orders(&mut app), [back]);
    let (_, told) = cards(&app);
    let sent = "Members from our other workplaces give their hours to this strike.";
    assert_eq!(
        told.iter().filter(|card| card.contains(sent)).count(),
        1,
        "{told:?}"
    );
    let client = app.world().resource::<OrganizerClient>();
    let view = client.view.as_ref().expect("fixture status");
    assert_eq!(
        strike_sites::admits_help(view, OrganizerMemberHours::Workplaces),
        Some(Ok(()))
    );
    assert_lines(
        &presentation::approach(view, send(OrganizerMemberHours::Doors)),
        &["This order ends their work for the strike at Another workplace of our members (site 15151515)"],
    );
}

#[test]
fn a_forecast_the_view_does_not_carry_is_not_known_and_never_zero() {
    let app = fixture(Some(notice(None)), Vec::new(), Vec::new());
    let body = known(&app);
    assert!(!body.contains("$0"), "{body}");
    assert!(!body.contains("The figures behind the cards"), "{body}");
    // The card says there's no forecast.
    let (_, told) = cards(&app);
    assert!(
        told.iter()
            .any(|card| card.contains("There's no forecast for this period")),
        "{told:?}"
    );

    // A workplace the view lists with no forecast row of its own says so.
    let app = fixture(Some(notice(None)), vec![ELSEWHERE], vec![losing()]);
    assert_lines(
        &known(&app),
        &[
            "Another workplace of our members (site 15151515)",
            "There's no forecast for this period. A forecast needs wage records and hours from a period without a strike.",
        ],
    );
}

#[test]
fn a_campaign_that_offers_no_call_has_nowhere_to_strike() {
    let mut app = fixture(None, Vec::new(), Vec::new());
    assert_eq!(button_display(&mut app, SITES), Some(Display::None));
    act(&mut app, SITES);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed
    );
    assert_eq!(
        known(&app),
        "This campaign offers no call of a stoppage, so there is nowhere to strike."
    );
    assert_eq!(strike_cards::shown_calls(app.world_mut()), Vec::new());
}

#[test]
fn an_employer_s_finished_goods_are_told_in_periods_of_its_sales() {
    let told = |finished_goods_bps| {
        strike_sites::stock_words(&OrganizerStrikeForecast {
            finished_goods_bps,
            ..losing()
        })
    };
    assert!(told(None).starts_with("none. It makes nothing it can hold"));
    assert!(told(Some(12)).starts_with("none. A stoppage costs it"));
    assert!(told(Some(20_450)).starts_with("2.04 periods of its sales."));
}

#[test]
fn the_wear_of_idle_machines_is_told_as_a_part_of_the_loss() {
    let row = OrganizerStrikeForecast {
        lost_profit_micros: 380_000_000,
        lost_usual_profit_micros: 300_000_000,
        ..losing()
    };
    assert_eq!(
        strike_sites::wear_words(&row),
        ", $80.00 of it the wear of machines left idle"
    );
    assert_eq!(strike_sites::wear_words(&losing()), "");
}

#[test]
fn a_plan_to_call_leaves_when_our_call_stands() {
    for (call_stands, plan) in [
        (true, OrganizerChoice::Hold),
        (false, call(4, Some(ELSEWHERE))),
    ] {
        let (mut client, mut session, request, mut snapshot) =
            crate::organizer::tests::status_fixture();
        let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
            panic!("the fixture asks for the status");
        };
        client.draft.as_mut().expect("fixture draft").choice = call(4, Some(ELSEWHERE));
        snapshot.view.strike = Some(notice(call_stands.then_some(OrganizerStrikeCall {
            asked_steps: 4,
            called_period: 3,
            workplace: Some(ELSEWHERE),
            line: None,
        })));
        client
            .status(request_id, snapshot, &mut session)
            .expect("the status is admitted");
        assert_eq!(client.choice(), plan, "{call_stands}");
    }
}

#[path = "strike_over_tests.rs"]
mod strike_over_tests;
