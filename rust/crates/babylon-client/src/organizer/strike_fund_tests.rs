//! The strike fund's reading (PER-403): the board opens it, it states its question and the
//! fund's figures, and a figure the view does not carry is named as not known.
use super::super::{tests, ActionButton, OrganizerAction, TextPart};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::{
    fund_cards, presentation, strike_fund, OrganizerClient, OrganizerInspector,
};
use babylon_persistence::runtime_session::{
    OrganizerChoice, OrganizerStrikeNotice, OrganizerStrikePay,
};
use babylon_practice_contract::{
    OrganizationMemberId, OrganizerAgitationNotice, OrganizerMeetingNotice, OrganizerSliceNotice,
    OrganizerStrikeFund, OrganizerStrikeFundClosed, OrganizerStrikeFundFlows,
};
use bevy::prelude::*;

const FUND: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::StrikeFund);

/// The game's opening pay: $25.149973 an hour and 640 hours a period, so a period out costs our
/// households $16,095.98.
const PAY: OrganizerStrikePay = OrganizerStrikePay {
    rate_micros_per_hour: 25_149_973,
    member_hours: 640,
};

fn flows(cash_micros: i128) -> OrganizerStrikeFundFlows {
    OrganizerStrikeFundFlows {
        period: 3,
        cash_micros,
        dues_households: 4,
        strike_pay_households: 2,
        strike_pay_micros: 3_100_000_000,
    }
}

/// What the fund took and paid in period 3, the period the fixture's view is of.
fn closed(
    dues_micros: i128,
    dues_households: u32,
    strike_pay_micros: i128,
    strike_pay_households: u32,
) -> OrganizerStrikeFundClosed {
    OrganizerStrikeFundClosed {
        period: 3,
        dues_households,
        dues_micros,
        strike_pay_households,
        strike_pay_micros,
    }
}

fn notice(
    pay: Option<OrganizerStrikePay>,
    fund: Option<OrganizerStrikeFund>,
) -> OrganizerStrikeNotice {
    OrganizerStrikeNotice {
        call: None,
        pay,
        fund,
    }
}

/// The admitted fixture at its live period 3, with `strike` on its view.
fn fixture(strike: Option<OrganizerStrikeNotice>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike = strike;
    app.update();
    app.update();
    app
}

fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

fn reading(app: &App) -> String {
    strike_fund::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
}

/// Every word of the page's cards, or what the page says where it has none.
fn told(app: &App) -> String {
    fund_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .map_or_else(|| reading(app), |shown| shown.words())
}

fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

fn button_display(app: &mut App) -> Display {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| (button.0 == FUND).then_some(node.display))
        .expect("the board has the strike fund's button")
}

fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            text.lines().any(|found| found == *line),
            "{line:?} is missing: {text}"
        );
    }
}

#[test]
fn the_board_opens_the_strike_fund_with_its_question_and_every_figure() {
    let mut app = fixture(Some(notice(
        Some(PAY),
        Some(OrganizerStrikeFund {
            dues_share_bps: Some(150),
            flows: Some(flows(40_000_000_000)),
            closed: Some(closed(12_500_000, 4, 3_100_000_000, 2)),
        }),
    )));
    assert_eq!(button_display(&mut app), Display::Flex);
    act(&mut app, FUND);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeFund
    );
    assert!(OrganizerInspector::StrikeFund.is_reading());
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Strike fund"
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorBody)),
        "",
        "the cards tell all of it"
    );
    assert_eq!(
        told(&app).lines().collect::<Vec<_>>(),
        [
            "Our fund can pay all our households for 2 full periods on strike.",
            "We have $40,000: That's as period 3 opens. Dues are 1.5% of the pay each member household takes home, every period.",
            "Dues in: $12.50: From 4 member households in period 3. 4 member households pay dues in period 3.",
            "Strike pay out: $3,100: To 2 member households in period 3. $3,100 is ordered for period 3, to 2 member households.",
            "All out costs us $16,096: That's a period's pay for our households: 640 hours at $25.15 an hour.",
            "What else it pays for: Filing for a seat in a party's primary: $100 each. Freeing a member City PD holds, one period sooner. A cadre who leaves the job to work for us full time. Help for our partners, and a line that costs money to take up.",
        ]
    );
}

/// The fixture with `strike` and a meeting notice whose roster holds the organizer's group whole
/// and two slices of a workplace's groups, of 3 and 34 households.
fn fixture_with_slices(strike: Option<OrganizerStrikeNotice>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    let slice = |byte: u8, households| OrganizerSliceNotice {
        member: OrganizationMemberId::from_bytes([byte; 32]),
        household: [0xa1; 32],
        site_id: [21; 32],
        unit_id: [22; 32],
        households,
        joined_period: 2,
    };
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.strike = strike;
        view.meeting = Some(OrganizerMeetingNotice {
            items: Vec::new(),
            struggle_hours_per_item: 2,
            hours_available: 16,
            slides: Vec::new(),
            split_threshold: 3,
            member_count: 3,
            detentions: Vec::new(),
            cold: Vec::new(),
            slices: vec![slice(1, 3), slice(2, 34)],
            left: Vec::new(),
            cadre: Vec::new(),
            learners: Vec::new(),
            can_learn: Vec::new(),
            full_time: Vec::new(),
            can_go_full_time: Vec::new(),
        });
    }
    app.update();
    app.update();
    app
}

#[test]
fn the_fund_counts_our_members_by_the_households_our_slices_hold() {
    let app = fixture_with_slices(Some(notice(
        Some(PAY),
        Some(OrganizerStrikeFund {
            dues_share_bps: Some(200),
            flows: Some(flows(40_000_000_000)),
            closed: None,
        }),
    )));
    let told_of_two = told(&app);
    assert!(
        told_of_two.contains(
            "640 hours at $25.15 an hour. It leaves out 37 households who joined at work: we don't know their hours.\n"
        ),
        "{told_of_two}"
    );
    let own = "Our fund can pay all our own households at ";
    assert!(
        told_of_two.starts_with(own),
        "it names whom it counts: {told_of_two}"
    );
}

/// What the board says of an organization with members who joined at work, who paid 2% of their pay as dues: so many
/// households, so much in dues, and so much in our account.
fn told_of_payers(households: u32, dues_micros: i128, cash_micros: i128) -> String {
    told(&fixture_with_slices(Some(notice(
        Some(PAY),
        Some(OrganizerStrikeFund {
            dues_share_bps: Some(200),
            flows: Some(flows(cash_micros)),
            closed: Some(closed(dues_micros, households, 0, 0)),
        }),
    ))))
}

#[test]
fn the_fund_of_a_mass_organization_is_held_against_the_pay_of_everyone_who_pays_dues() {
    // The race game's own figures at period 55: 471,203 households, $39.5 million in dues, $532.5 million.
    let said = told_of_payers(471_203, 39_525_961_591_994, 532_494_009_800_206);
    assert!(
        said.starts_with("If all 471,203 households who paid us dues stopped, our $532.5 million wouldn't last one period.\n"),
        "{said}"
    );
    assert!(
        said.contains("Everyone's take-home pay: $2 billion a period: That's what the 471,203 households who paid dues took home in period 3. Strike pay is counted before tax, so it comes to more. Our money pays 126,960 of them for one period, at most. Our own households at "),
        "{said}"
    );
    assert!(
        said.contains(" would give up $16,096: 640 hours at $25.15 an hour."),
        "{said}"
    );
    // 40 households that take home $50,000 between them, and $1,000 in dues.
    let lead = |cash| {
        told_of_payers(40, 1_000_000_000, cash)
            .lines()
            .next()
            .expect("a lead")
            .to_owned()
    };
    assert!(lead(49_999_999_999).ends_with("wouldn't last one period."));
    assert!(lead(50_000_000_000).ends_with("our $50,000 would last one period at most."));
    assert!(lead(150_000_000_000).ends_with("our $150,000 would last 3 periods at most."));
    assert!(told_of_payers(40, 1_000_000_000, 150_000_000_000)
        .contains("Our money pays 40 of them for one period, at most."));
}

#[test]
fn a_campaign_that_offers_no_call_has_no_strike_fund_reading() {
    let mut app = fixture(None);
    assert_eq!(button_display(&mut app), Display::None);
    act(&mut app, FUND);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "the board refuses the reading where the campaign offers no call"
    );
    assert_eq!(
        reading(&app),
        "This campaign offers no call of a stoppage, so it keeps no strike fund."
    );
}

#[test]
fn a_figure_the_view_does_not_carry_is_not_known_and_never_zero() {
    let app = fixture(Some(notice(None, None)));
    let words = told(&app);
    assert_eq!(
        words.lines().collect::<Vec<_>>(),
        [
            "We can't tell how long our fund lasts. We don't know the fund's money or the pay our members would give up.",
            "What we have: Not known: the fund's money for this period. This campaign takes no dues from its members.",
            "Dues in: We don't know yet: it's counted when a period closes. We don't know yet who is due to pay or be paid this period.",
            "Strike pay out: We don't know yet: it's counted when a period closes. We don't know yet who is due to pay or be paid this period.",
            "What a strike costs us: Not known: our members' rate and hours at Fixture workplace.",
            "What else it pays for: Filing for a seat in a party's primary: $100 each. Freeing a member City PD holds, one period sooner. A cadre who leaves the job to work for us full time. Help for our partners, and a line that costs money to take up.",
        ]
    );
    assert!(!words.contains("$0") && !words.contains(" 0 "), "{words}");

    // The money without the pay, and the pay without the money: each names what is missing.
    let app = fixture(Some(notice(
        None,
        Some(OrganizerStrikeFund {
            dues_share_bps: None,
            flows: Some(flows(40_000_000_000)),
            closed: None,
        }),
    )));
    assert!(told(&app).contains("We don't know the pay our members would give up."));
    let app = fixture(Some(notice(Some(PAY), None)));
    assert!(told(&app).contains("We don't know the fund's money."));
}

#[test]
fn a_fund_that_cannot_carry_one_period_says_how_much_of_it_it_pays() {
    let fund = |cash| {
        Some(OrganizerStrikeFund {
            dues_share_bps: Some(150),
            flows: Some(OrganizerStrikeFundFlows {
                dues_households: 0,
                strike_pay_households: 0,
                strike_pay_micros: 0,
                ..flows(cash)
            }),
            closed: Some(closed(0, 0, 0, 0)),
        })
    };
    let app = fixture(Some(notice(Some(PAY), fund(9_420_000_000))));
    assert_lines(
        &told(&app),
        &[
            "Our fund can't carry one period. If all our households stop, it covers $9,420 of the $16,096 they give up.",
            "Dues in: We took no dues in period 3. No household is ordered to pay in period 3.",
            "Strike pay out: We paid nobody in period 3. None is ordered for period 3.",
        ],
    );
    let app = fixture(Some(notice(Some(PAY), fund(16_095_982_720))));
    assert_lines(
        &told(&app),
        &["Our fund can pay all our households for one full period on strike."],
    );

    // Members with no hours at the workplace give up no pay, so no length is counted.
    let idle = OrganizerStrikePay {
        member_hours: 0,
        ..PAY
    };
    let app = fixture(Some(notice(Some(idle), fund(9_420_000_000))));
    assert_lines(
        &told(&app),
        &["A stoppage costs our households no pay: they have no hours at Fixture workplace this period."],
    );
}

#[test]
fn one_household_that_paid_dues_or_drew_strike_pay_is_counted_as_one() {
    let app = fixture(Some(notice(
        None,
        Some(OrganizerStrikeFund {
            dues_share_bps: Some(150),
            flows: None,
            closed: Some(closed(310_000, 1, 16_095_980_000, 1)),
        }),
    )));
    let words = told(&app);
    assert!(
        words.contains("Dues in: $0.31: From 1 member household in period 3.")
            && words.contains("Strike pay out: $16,096: To 1 member household in period 3."),
        "{words}"
    );
}

#[test]
fn a_historical_view_does_not_read_the_fund() {
    let mut app = fixture(Some(notice(Some(PAY), None)));
    tests::inspect_period(&mut app, 2);
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(!strike_fund::has_entry(client, session));
    assert!(reading(&app).starts_with("The strike fund is read at the live period."));
}

#[test]
fn each_ask_states_the_readiness_it_needs_against_the_site_after_the_fade() {
    let mut app = fixture(Some(notice(None, None)));
    let card = |app: &App, steps| {
        let client = app.world().resource::<OrganizerClient>();
        let view = client.view.as_ref().expect("fixture status");
        presentation::client_approach(
            client,
            view,
            OrganizerChoice::CallStrike {
                asked_steps: steps,
                workplace: None,
            },
        )
    };
    for steps in [1, 4, 8] {
        assert!(
            !card(&app, steps).contains("readiness"),
            "a campaign without agitation asks no readiness of a call"
        );
    }
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .agitation = Some(OrganizerAgitationNotice {
        workplace_cell: 11,
        neighbourhood_cell: 12,
        agitation_hours: 6,
        workplace_readiness: 8,
        workplace_readiness_after_fade: 6,
        neighbourhood_readiness: 0,
    });
    for (steps, line) in [
        (
            1,
            "Needs 1 readiness at the site · the site holds 6 after the next fade",
        ),
        (
            4,
            "Needs 4 readiness at the site · the site holds 6 after the next fade",
        ),
        (
            8,
            "Needs 8 readiness at the site · the site holds 6 after the next fade · short by 2. Agitate here first, or ask for less.",
        ),
    ] {
        assert_lines(&card(&app, steps), &[line]);
    }
}

/// The doctrine reading's tests, here for the reason this module sits where it does.
#[path = "doctrine_tests.rs"]
mod doctrine_tests;

#[path = "strike_sites_tests.rs"]
pub(crate) mod strike_sites_tests;

#[path = "contact_tests.rs"]
mod contact_tests;

#[path = "organize_sites_tests.rs"]
mod organize_sites_tests;

#[path = "campaign_tests.rs"]
pub(crate) mod campaign_tests;

#[path = "government_tests.rs"]
mod government_tests;

#[path = "election_notice_tests.rs"]
mod election_notice_tests;

/// A strike took our account from $4,745 to $244.50 in one period, and the news never said why.
#[test]
fn the_news_says_what_our_fund_paid_the_members_who_stopped() {
    let told = |closed: OrganizerStrikeFundClosed| {
        let mut app = fixture(Some(notice(
            None,
            Some(OrganizerStrikeFund {
                dues_share_bps: Some(200),
                flows: None,
                closed: Some(closed),
            }),
        )));
        painted(&mut app, |part| matches!(part, TextPart::Aftermath))
    };
    assert!(told(closed(0, 0, 4_745_000_000, 2))
        .contains("Our strike fund paid $4,745 to 2 member households on strike."));
    assert!(!told(closed(244_500_000, 1, 0, 0)).contains("strike fund paid"));
}

#[path = "ending_tests.rs"]
pub(crate) mod ending_tests;
