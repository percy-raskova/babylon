//! How a strike ended (ADR410 L11): the page opens by itself and says what we won, for whom, for how long and at what
//! cost; the board and the next advice start from the result; and what a call or a contact uses up is said before.
use super::super::super::super::{OrganizerAction, TextPart};
use super::super::strike_sites_tests as sites;
use super::ELSEWHERE;
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::{
    act_costs, ending, meeting_news, strike_cards, strike_over, OrganizerClient, OrganizerInspector,
};
use babylon_persistence::runtime_session::{
    InvitedThere, MeetingDone, OrganizerChoice, PaidStriker, PeopleThere, StrikeEnd, Walkout,
    WorkplaceWalkout,
};
use babylon_practice_contract::{
    OrganizationContract, OrganizationMemberId, OrganizerAgitationNotice,
    OrganizerInvestigatedWorkplace, OrganizerOutcome, OrganizerPartnerResponse, OrganizerReceipt,
    OrganizerStrikeFund, OrganizerStrikeFundClosed, OrganizerStrikeFundFlows,
};
use bevy::prelude::{App, Display, ImageNode, Vec2};

const OVER: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::StrikeOver);

/// The fund of the live period 3: it paid one household $3,040 and has $244.50 left.
fn paid_out() -> OrganizerStrikeFund {
    OrganizerStrikeFund {
        dues_share_bps: None,
        flows: Some(OrganizerStrikeFundFlows {
            period: 4,
            cash_micros: 244_500_000,
            dues_households: 0,
            strike_pay_households: 0,
            strike_pay_micros: 0,
        }),
        closed: Some(OrganizerStrikeFundClosed {
            period: 3,
            strike_pay_micros: 3_040_000_000,
            strike_pay_households: 1,
            dues_households: 0,
            dues_micros: 0,
        }),
    }
}

fn readiness(units: u32) -> OrganizerAgitationNotice {
    OrganizerAgitationNotice {
        workplace_cell: 11,
        neighbourhood_cell: 12,
        agitation_hours: 2,
        workplace_readiness: units,
        workplace_readiness_after_fade: units.saturating_sub(1),
        neighbourhood_readiness: 0,
    }
}

fn striker(member: u8) -> OrganizationMemberId {
    OrganizationMemberId::derive(1, [member; 32])
}

/// The line of names under the picture, for a strike that began in period 1 or later.
fn walked_out() -> String {
    format!(
        "Among those who walked out: {} with 2 more and {}.",
        striker(0x21).party_name(),
        striker(0x22).party_name()
    )
}

/// Sets the walkout elsewhere to `end`, two periods long from `began`, and the money and people behind the page.
fn with_walkout(app: &mut App, began: u64, end: StrikeEnd) {
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.walkouts = vec![WorkplaceWalkout {
        workplace: Some(ELSEWHERE),
        walkout: Walkout {
            began,
            turns: 2,
            hours: 1_600,
            end,
        },
    }];
    // The last was paid in an earlier strike.
    client.paid_strikers = [
        (0x21, 3, 2, 1_000),
        (0x21, 3, 3, 1_500),
        (0x22, 1, 2, 540),
        (0x23, 1, 0, 700),
    ]
    .map(|(member, households, period, dollars)| PaidStriker {
        member: striker(member),
        households,
        period,
        money_micros: dollars * 1_000_000,
    })
    .to_vec();
    client.people_there = vec![PeopleThere {
        workplace: ELSEWHERE,
        at_work: 1_234,
        left_out: 0,
        met: 0,
        came_over: 0,
    }];
    let view = client.view.as_mut().expect("fixture status");
    view.strike.as_mut().expect("a notice").fund = Some(paid_out());
    view.agitation = Some(readiness(3));
}

fn win(app: &mut App, from_period: u64) -> OrganizationContract {
    let contract =
        OrganizationContract::won(ELSEWHERE.site_id, ELSEWHERE.unit_id, from_period, 1_250_000)
            .expect("a term");
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .won_contracts = vec![contract];
    contract
}

/// What stoppages elsewhere have cost the employer within the year, as the rule counts it.
fn with_loss(app: &mut App, lost: i128) {
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let view = client.view.as_mut().expect("fixture status");
    for row in &mut view.strike_forecast {
        row.employer_count_micros = lost;
    }
}

fn page(app: &App) -> Option<String> {
    strike_over::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .map(|shown| shown.words())
}

/// Where on the sheet the picture over the page is cut from: a win's lies above a loss's.
fn picture(app: &mut App) -> Option<f32> {
    app.world_mut()
        .query::<&ImageNode>()
        .iter(app.world())
        .filter_map(|image| image.rect)
        .find(|cut| cut.size() == Vec2::new(1410.0, 300.0))
        .map(|cut| cut.min.y)
}

#[test]
fn a_win_opens_its_own_page_once_and_says_what_it_brought_and_cost() {
    let mut app = sites::both();
    with_walkout(&mut app, 2, StrikeEnd::Standing);
    let contract = win(&mut app, 4);
    // A win starts the employer's count again.
    with_loss(&mut app, 0);
    app.update();
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeOver,
        "the win opens by itself"
    );
    assert_eq!(
        sites::painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "How the strike ended"
    );
    let words = page(&app).expect("the page of the win");
    let last = contract.last_period;
    for told in [
        "We won the strike at Another workplace of our members (site 15151515): $1.25 more an hour.",
        &walked_out(),
        "It goes to everyone paid there: 1,234 people now.",
        &format!("It holds from period 4 through period {last}."),
        "1,600 hours of work stopped, over 2 periods from period 2.",
        "Our strike fund paid $3,040 to 4 member households on strike.",
        "We have $244.50 left.",
        "We have 3 of 16 now.",
        &format!("The contract bars another strike there through period {last}."),
    ] {
        assert!(words.contains(told), "{told:?} is missing: {words}");
    }
    let figures = strike_over::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    for text in [&words, &figures] {
        assert!(
            !text.contains("cost the employer"),
            "a loss of nothing: {text}"
        );
    }
    assert_eq!(picture(&mut app), Some(0.0), "the win's own picture");
    sites::act(&mut app, OrganizerAction::CloseInspector);
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "a closed page stays closed"
    );
    sites::act(&mut app, OVER);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeOver
    );
}

#[test]
fn a_lost_strike_says_so_and_what_it_cost() {
    let mut app = sites::both();
    // Out in periods 1 and 2, and back at work in the live period 3.
    with_walkout(&mut app, 1, StrikeEnd::WentBack);
    with_loss(&mut app, 125_000_000);
    let words = page(&app).expect("the page of the loss");
    for told in [
        "The strike at Another workplace of our members (site 15151515) ended without a raise.",
        &walked_out(),
        "No raise: People went back to work before the employer gave in.",
        "so they held out",
        "Our strike fund paid $3,040 to 4 member households on strike.",
        "Strikes there have cost the employer $125 within the year.",
        "We can call there again once people are ready.",
    ] {
        assert!(words.contains(told), "{told:?} is missing: {words}");
    }
    assert!(!words.contains("We won"), "{words}");
    app.update();
    app.update();
    assert_eq!(picture(&mut app), Some(300.0), "the loss's own picture");

    with_walkout(&mut app, 1, StrikeEnd::CalledOff);
    assert!(page(&app)
        .expect("the page of the call we withdrew")
        .contains("We called off the strike at Another workplace"));
}

#[test]
fn an_end_of_an_earlier_period_is_no_news() {
    let mut app = sites::both();
    assert_eq!(page(&app), None, "no strike, no page");
    with_walkout(&mut app, 1, StrikeEnd::Standing);
    assert_eq!(page(&app), None, "people are still out");
    win(&mut app, 3);
    with_walkout(&mut app, 1, StrikeEnd::Won);
    assert_eq!(page(&app), None, "won a period ago");
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed
    );
    assert_eq!(sites::button_display(&mut app, OVER), Some(Display::None));
}

/// The tie of a walkout still stands in the period of the win, so the board said "Workers were out last period".
#[test]
fn the_strike_board_says_the_employer_gave_way_in_the_period_of_the_win() {
    let mut app = sites::both();
    with_walkout(&mut app, 2, StrikeEnd::Standing);
    let last = |app: &App| {
        sites::known(app)
            .lines()
            .find(|line| line.starts_with("Last walkout at Another workplace"))
            .map(str::to_owned)
            .expect("the last walkout")
    };
    assert!(last(&app).ends_with("Workers were out last period"));
    win(&mut app, 4);
    assert!(
        last(&app).ends_with("The employer gave way"),
        "{}",
        last(&app)
    );
}

#[test]
fn the_result_and_the_message_line_name_the_place_and_the_raise() {
    let mut app = sites::both();
    with_walkout(&mut app, 2, StrikeEnd::Standing);
    win(&mut app, 4);
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    let result =
        "We won the strike at Another workplace of our members (site 15151515): $1.25 more an hour.";
    assert_eq!(ending::news(client, session).as_deref(), Some(result));
    assert_eq!(
        strike_over::pause_message(client.view.as_ref().expect("the view"), &client.walkouts),
        Some(format!("Play paused: {result}"))
    );
}

/// The news of organizing: it said the same whether it reached nine households or nobody.
#[test]
fn the_news_of_organizing_says_how_many_were_invited() {
    let mut app = sites::both();
    let news = |app: &mut App, invited: Vec<InvitedThere>| {
        {
            let mut client = app.world_mut().resource_mut::<OrganizerClient>();
            client.meeting_done = Some(MeetingDone {
                period: 3,
                asked_at_home: 0,
                asked_for_care: 0,
                invited,
                declined: 2,
                held: Vec::new(),
            });
            let view = client.view.as_mut().expect("fixture status");
            view.receipts = vec![OrganizerReceipt {
                receipt_id: [3; 32],
                commitment_id: Some([4; 32]),
                actor_id: view.actor_id,
                period: 3,
                choice: OrganizerChoice::OrganizeAt {
                    workplace: ELSEWHERE,
                },
                standing_work: false,
                outcome: OrganizerOutcome::WorkplaceContactMade,
                hours_spent: 4,
                partner_actor_id: None,
                partner_response: OrganizerPartnerResponse::NotRequested,
                observation_ids: vec![],
                contact_product_id: None,
                time_use: vec![],
            }];
        }
        app.update();
        app.update();
        sites::painted(app, |part| matches!(part, TextPart::Aftermath))
    };
    let told = news(&mut app, Vec::new());
    assert!(
        told.contains("Nobody was ready to join us, so we invited no one. Agitate first"),
        "{told}"
    );
    let told = news(
        &mut app,
        vec![InvitedThere {
            workplace: ELSEWHERE,
            by_contact: 9,
            by_members: 3,
        }],
    );
    for line in [
        "We invited 9 households, as many as were ready. They answer next period.",
        "Our members invited 3 households at A workplace of the county",
        "2 households we invited said no.",
    ] {
        assert!(told.contains(line), "{line:?} is missing: {told}");
    }
    assert!(!told.contains("invited no one"), "{told}");
    assert!(meeting_news::organized(1).contains("1 household,"));
}

/// A call took all our cash, and its card named two hours.
#[test]
fn the_strike_board_says_the_most_a_call_could_cost_us() {
    let mut app = sites::both();
    with_walkout(&mut app, 2, StrikeEnd::Standing);
    let cost = |app: &App| {
        strike_cards::shown(
            app.world().resource::<OrganizerClient>(),
            app.world().resource::<ObserverSession>(),
        )
        .expect("the board")
        .cost
    };
    let told = cost(&app);
    for part in [
        "organizer-hours.",
        "Each 2.5% we ask for uses up 1 readiness, and we have 2.",
        "so a strike could use up all the cash we have by then: $244.50 now, plus any dues that come in.",
    ] {
        assert!(told.contains(part), "{part:?} is missing: {told}");
    }
    let view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .clone()
        .expect("the view");
    assert_eq!(
        act_costs::beside_hours(&view, sites::call(8, None)).as_deref(),
        Some("It uses up 8 readiness, and we have 2. Our strike fund pays members who walk out for the pay they lose, so a strike could use up all the cash we have by then: $244.50 now, plus any dues that come in.")
    );
    let mut broke = view.clone();
    broke
        .strike
        .as_mut()
        .and_then(|notice| notice.fund.as_mut())
        .and_then(|fund| fund.flows.as_mut())
        .expect("the fund")
        .cash_micros = 0;
    assert!(act_costs::call(&broke, None).ends_with(
        "We have no money now to pay members who walk out. Dues that come in could pay them."
    ));
}

#[test]
fn organizing_says_whom_it_would_invite_before_the_act() {
    let app = sites::both();
    let mut view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .clone()
        .expect("the view");
    let organize = OrganizerChoice::OrganizeAt {
        workplace: ELSEWHERE,
    };
    view.agitation = None;
    assert_eq!(act_costs::beside_hours(&view, organize), None);
    view.agitation = Some(readiness(1));
    assert_eq!(
        act_costs::beside_hours(&view, organize).as_deref(),
        Some("Nobody is ready to join us now, so organizing would invite no one. Agitate first: it makes people ready.")
    );
    view.agitation = Some(readiness(10));
    assert_eq!(
        act_costs::beside_hours(&view, organize).as_deref(),
        Some("People are ready now, so organizing invites up to 9 households. Each one uses up 1 readiness of our 9.")
    );
}

/// A contact puts our demand for a raise only at a place we looked into before it (ADR363 R1), so organizing there
/// first gives people less reason to join.
#[test]
fn organizing_where_we_have_not_looked_says_what_it_leaves_out() {
    let app = sites::both();
    let mut view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .clone()
        .expect("the view");
    let organize = OrganizerChoice::OrganizeAt {
        workplace: ELSEWHERE,
    };
    view.investigated_workplaces.clear();
    assert_eq!(
        act_costs::without_a_demand(&view, organize),
        Some("We haven't looked into it, so we'd ask for no raise there, and people have less reason to join. Investigate it first.")
    );
    assert_eq!(
        act_costs::without_a_demand(&view, OrganizerChoice::Hold),
        None
    );
    view.investigated_workplaces = vec![OrganizerInvestigatedWorkplace {
        workplace: ELSEWHERE,
        period: 2,
    }];
    assert_eq!(act_costs::without_a_demand(&view, organize), None);
}
