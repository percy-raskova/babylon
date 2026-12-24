//! The strike fund's reading (PER-403): the board opens it, it states its question and the
//! fund's figures, and a figure the view does not carry is named as not known.
use super::super::{tests, ActionButton, OrganizerAction, TextPart};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::{presentation, strike_fund, OrganizerClient, OrganizerInspector};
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
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(body, reading(&app));
    assert!(
        body.starts_with("How long can we pay the members who stop?\n"),
        "the reading opens with its question: {body}"
    );
    assert_lines(
        &body,
        &[
            "Our account · $40,000 as period 3 opens",
            "Dues · 1.5% of each member household's pay, every period",
            "Dues ordered for period 3 · 4 member households pay. The amount is not known until their wages are paid.",
            "Strike pay ordered for period 3 · $3,100 to 2 member households",
            "Dues collected last period · $12.50 from 4 member households in period 3",
            "Strike pay paid last period · $3,100 to 2 member households in period 3",
            "Members' lost pay · $16,096 a period if every one of our households stops ($25.15 an hour × 640 hours)",
            "The fund lasts · 2 full periods if every one of our households stops and no dues or collections come in",
        ],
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
    assert_lines(
        &reading(&app),
        &[
            "Our members · 3 on the roster: 1 whole household group, and 2 members who joined at work with 37 households, one worker each",
            "Members' lost pay · $16,096 a period if every one of our households stops ($25.15 an hour × 640 hours)",
            "Our slices' lost pay · not known. The world discloses the hours of the groups we hold whole, not the 37 households we hold in slices.",
        ],
    );
    let app = fixture(Some(notice(Some(PAY), None)));
    assert_lines(
        &reading(&app),
        &["Our members · not known. This campaign keeps no organization book, so the view carries no member count."],
    );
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
    let body = reading(&app);
    assert_lines(
        &body,
        &[
            "Our account · not known. The world did not disclose the fund's money for this period.",
            "Dues · none. This campaign takes no dues from its members.",
            "Dues ordered · not known. The world did not disclose the orders on the fund for this period.",
            "Strike pay ordered · not known. The world did not disclose the orders on the fund for this period.",
            "Dues collected last period · not known. The world did not disclose the receipts of the period that closed.",
            "Strike pay paid last period · not known. The world did not disclose the receipts of the period that closed.",
            "Members' lost pay · not known. The world did not disclose our members' rate and hours at Fixture workplace.",
            "The fund lasts · not known. It needs the fund's money and our members' lost pay, and the view carries neither.",
        ],
    );
    assert!(!body.contains("$0"), "{body}");
    assert!(!body.contains(" 0 "), "{body}");

    // The money without the pay, and the pay without the money: each names what is missing.
    let app = fixture(Some(notice(
        None,
        Some(OrganizerStrikeFund {
            dues_share_bps: None,
            flows: Some(flows(40_000_000_000)),
            closed: None,
        }),
    )));
    assert_lines(
        &reading(&app),
        &["The fund lasts · not known. It needs our members' lost pay, and the world did not disclose their rate and hours."],
    );
    let app = fixture(Some(notice(Some(PAY), None)));
    assert_lines(
        &reading(&app),
        &["The fund lasts · not known. It needs the fund's money, and the world did not disclose it for this period."],
    );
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
        &reading(&app),
        &[
            "Dues ordered for period 3 · no member household is ordered to pay dues.",
            "Strike pay ordered for period 3 · none. No member household is ordered strike pay.",
            "Dues collected last period · none. No member household's dues took money in period 3.",
            "Strike pay paid last period · none. No member household was paid strike pay in period 3.",
            "The fund lasts · less than one period. If every one of our households stops, it pays $9,420 of the $16,096 they give up in the first period out.",
        ],
    );
    let app = fixture(Some(notice(Some(PAY), fund(16_095_982_720))));
    assert_lines(
        &reading(&app),
        &["The fund lasts · 1 full period if every one of our households stops and no dues or collections come in"],
    );

    // Members with no hours at the workplace give up no pay, so no length is counted.
    let idle = OrganizerStrikePay {
        member_hours: 0,
        ..PAY
    };
    let app = fixture(Some(notice(Some(idle), fund(9_420_000_000))));
    assert_lines(
        &reading(&app),
        &["The fund lasts · not counted. Our member households have no hours at Fixture workplace in this period, so a stoppage costs them no pay."],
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
    assert_lines(
        &reading(&app),
        &[
            "Dues collected last period · $0.31 from 1 member household in period 3",
            "Strike pay paid last period · $16,096 to 1 member household in period 3",
        ],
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
mod strike_sites_tests;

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
