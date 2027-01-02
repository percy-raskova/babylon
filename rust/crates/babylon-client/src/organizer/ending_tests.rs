//! The pages of a count and of a vote on our bill (ADR364, ADR410 L11): each opens by itself in its period, one after
//! the other and before the police's notice, and says what changed and for how many people, who voted which way, what it
//! took and what comes next, won or lost.
use super::super::super::{ActionButton, OrganizerAction, TextPart};
use super::campaign_tests::{self, INCUMBENTS, LIVE, OURS};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverFocusTarget;
use crate::organizer::ui::county_tests;
use crate::organizer::{county_vote, election_page, ending, OrganizerClient, OrganizerInspector};
use babylon_persistence::national_economy::government::{
    ContestPage, ContestTotals, CountyGovernmentPage, GeneralPage, Known,
};
use babylon_persistence::runtime_session::CountyReviewProjection;
use babylon_practice_contract::{
    Body, CountyGovernment, CountyLapsedMotion, CountyLaw, CountyMotion, CountyRollCall, Elected,
    EnactingAct, EventId, LawEffective, LawJurisdiction, LawRow, LawValue, Lever,
    OrganizerCampaign, OrganizerElectionBook, OrganizerProgramme, OrganizerReliefUnit,
    OrganizerStrikeTerms, OrganizerWorkplaceReach, PartyLine, ReliefStep, RollCall, SeatRollCall,
    SeatVote, SlateVotes,
};
use bevy::prelude::{App, Display, ImageNode, Node, Vec2};

/// The commission with the first `ours` seats held by us.
fn commission(ours: u16) -> Body {
    let mut body = campaign_tests::terms()
        .opening_body()
        .expect("the Commission opens");
    for seat in &mut body.seats {
        if seat.number <= ours {
            seat.organization = OURS;
        }
    }
    body
}

/// Our campaign for relief: `filed` seats filed for, and two workplaces reached.
fn campaign(filed: &[u16]) -> OrganizerCampaign {
    OrganizerCampaign {
        programme: OrganizerProgramme {
            order_when_short: None,
            county_relief: Some(OrganizerReliefUnit {
                unit_micros: 97_090_000,
            }),
            ..campaign_tests::our_campaign(&[], 0).programme
        },
        workplaces: [(1, 300_000), (2, 160_000)]
            .map(|(site, households)| OrganizerWorkplaceReach {
                workplace: OrganizerStrikeTerms {
                    site_id: [site; 32],
                    unit_id: [9; 32],
                },
                households,
            })
            .to_vec(),
        ..campaign_tests::our_campaign(filed, 1_250)
    }
}

fn page(government: &CountyGovernment, filed: &[u16], seats: Vec<u16>) -> CountyGovernmentPage {
    campaign_tests::page(
        Some(government),
        OrganizerElectionBook {
            campaign: Some(campaign(filed)),
            seats,
        },
        &campaign_tests::known(),
    )
}

/// A race of ours, by its seat and the votes for us and for the incumbents.
fn race((seat, us, them): (u16, u64, u64)) -> ContestPage {
    let slate = |organization, votes| SlateVotes {
        organization,
        line: Some(PartyLine::LargerParty),
        votes,
    };
    ContestPage {
        seat,
        primary: None,
        holder: INCUMBENTS,
        standing: Some(INCUMBENTS),
        totals: Known::Held(ContestTotals {
            slates: vec![slate(OURS, us), slate(INCUMBENTS, them)],
            winner: if us > them { OURS } else { INCUMBENTS },
        }),
        rows: Vec::new(),
    }
}

/// The page of a general count that is news in the live period, with these races of ours.
fn counted(races: &[(u16, u64, u64)]) -> CountyGovernmentPage {
    let filed: Vec<_> = races.iter().map(|race| race.0).collect();
    let mut page = page(&CountyGovernment::standing(commission(0)), &filed, vec![]);
    page.general = Some(GeneralPage {
        election_year: 2028,
        counted_period: LIVE - 1,
        news_period: LIVE,
        seated_period: LIVE + 1,
        contests: races.iter().copied().map(race).collect(),
        unopposed: Known::Held(Vec::new()),
    });
    page
}

fn relief() -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever: Lever::CountyRelief,
        scope: Lever::CountyRelief.scope(),
        value: LawValue::ReliefUnit(vec![ReliefStep {
            from_period: LIVE + 1,
            unit_micros: 97_090_000,
        }]),
        band: None,
        effective: LawEffective {
            from: LIVE + 1,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

/// The page of the live period in which the commission, with our first `ours` seats, voted on `bill`.
fn voted(ours: u16, bill: &LawRow) -> CountyGovernmentPage {
    let body = commission(ours);
    let passed = ours >= 8;
    let overridden = ours >= 10;
    let seats = body
        .seats
        .iter()
        .map(|seat| SeatRollCall {
            seat: seat.number,
            organization: seat.organization,
            vote: if seat.organization == OURS {
                SeatVote::Aye
            } else {
                SeatVote::Nay
            },
        })
        .collect();
    let record = CountyRollCall {
        voted_period: LIVE,
        motion: motion(bill),
        roll_call: RollCall {
            mover: OURS,
            bill: bill.clone(),
            seats,
            ayes: ours,
            nays: 15 - ours,
            passed,
            vetoed: passed,
            overridden,
        },
    };
    let government = CountyGovernment {
        law: CountyLaw {
            roll_call: Some(record),
            enacted: if overridden {
                vec![bill.clone()]
            } else {
                vec![]
            },
            ..CountyLaw::default()
        },
        ..CountyGovernment::standing(body)
    };
    page(&government, &[], (1..=ours).collect())
}

fn motion(bill: &LawRow) -> CountyMotion {
    CountyMotion {
        moved_period: LIVE - 1,
        mover: OURS,
        receipt_id: [3; 32],
        bill: bill.clone(),
    }
}

/// The county with a relief roll of 71,765 people at $48.55 each.
fn county() -> CountyReviewProjection {
    CountyReviewProjection {
        unit_price_micros: 48_550_000,
        roll: vec![("One".into(), 71_000), ("Two".into(), 765)],
        ..county_tests::fixture()
    }
}

/// The page that opens for the end named `end`, and what it is laid from, for a picture of it.
pub(crate) fn ended(
    end: &str,
) -> (
    OrganizerInspector,
    CountyGovernmentPage,
    CountyReviewProjection,
) {
    let (inspector, page) = match end {
        "seats-won" => {
            let races: Vec<_> = (1..=11)
                .map(|seat| (seat, 3_140 + u64::from(seat), 2_350 + 37 * u64::from(seat)))
                .collect();
            (OrganizerInspector::Election, counted(&races))
        }
        "seats-lost" => (
            OrganizerInspector::Election,
            counted(&[(1, 2_063, 4_764), (2, 2_062, 4_359), (3, 2_062, 5_505)]),
        ),
        "bill-won" => (OrganizerInspector::CountyVote, voted(11, &relief())),
        "bill-lost" => (OrganizerInspector::CountyVote, voted(1, &relief())),
        other => panic!("no end is named {other}"),
    };
    (inspector, page, county())
}

/// The live fixture on `page` and the county's roll.
fn app(page: CountyGovernmentPage) -> App {
    let mut app = campaign_tests::fixture(None);
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.county_review = Some(county());
    client.government = Some(page);
    for _ in 0..3 {
        app.update();
    }
    app
}

fn open(app: &App) -> OrganizerInspector {
    support::inspector_in(app.world())
}

fn words(app: &App, page: OrganizerInspector) -> String {
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    let shown = if page == OrganizerInspector::Election {
        election_page::shown(client, session)
    } else {
        county_vote::shown(client, session)
    };
    shown.expect("the page").words()
}

fn told(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(text.contains(line), "{line:?} is missing: {text}");
    }
}

/// Whether a control for `reading` shows on the open page and works.
pub(crate) fn leads_to(app: &mut App, reading: OrganizerInspector) -> bool {
    let action = OrganizerAction::Inspect(reading);
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node, &ObserverFocusTarget)>()
        .iter(world)
        .any(|(button, node, target)| {
            button.0 == action && node.display != Display::None && target.available
        })
}

/// Where on its sheet the picture across the page is cut from.
fn picture(app: &mut App) -> Vec<f32> {
    app.world_mut()
        .query::<&ImageNode>()
        .iter(app.world())
        .filter_map(|image| image.rect)
        .filter(|cut| cut.size() == Vec2::new(1410.0, 220.0))
        .map(|cut| cut.min.y)
        .collect()
}

#[test]
fn a_count_that_we_won_opens_its_page_with_the_seats_the_votes_and_what_they_let_us_do() {
    let races: Vec<_> = (1..=11)
        .map(|seat| (seat, 3_100 + u64::from(seat), 2_400))
        .collect();
    let mut app = app(counted(&races));
    assert_eq!(
        open(&app),
        OrganizerInspector::Election,
        "it opens by itself"
    );
    assert_eq!(
        campaign_tests::painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "How the county voted"
    );
    told(
        &words(&app, OrganizerInspector::Election),
        &[
            "We won all 11 seats we ran for.",
            "From period 4 we hold 11 of the 15 seats. A bill needs 8 votes, and 10 to beat the Executive's veto. We have enough for both.",
            "1 Ours 3,101\nto 2,400",
            "12 Theirs no race",
            "11 seats for us: Our people sit from period 4. A seat opens the county's books to us",
            "34,166 households voted for us, and 26,400 against.",
            "Seat 1 was the closest: 3,101 to 2,400.",
            "Our members took our programme to coworkers 460,000 times, at 2 kinds of workplace across the county.",
            "We reached 1,250 households at their doors.",
            "We filed for 11 races, in period 2, and each cost $100.",
            "We pledged county relief of $97.09 a period for each person on it.",
            "Move our bill in period 5 at the earliest.",
        ],
    );
    assert_eq!(picture(&mut app), [0.0], "the picture of a win");
    assert!(leads_to(&mut app, OrganizerInspector::Government));
}

#[test]
fn a_count_that_we_lost_says_so_and_who_keeps_the_county() {
    let mut lost = app(counted(&[(1, 2_063, 4_764), (2, 2_062, 4_359)]));
    told(
        &words(&lost, OrganizerInspector::Election),
        &[
            "We lost both seats we ran for.",
            "The incumbents hold all 15 seats from period 4.",
            "No seat for us",
            "4,125 households voted for us, and 9,123 against.",
            "Seat 2 was the closest: 2,062 to 4,359.",
        ],
    );
    assert_eq!(picture(&mut lost), [220.0], "the picture of a loss");
    assert!(leads_to(&mut lost, OrganizerInspector::Campaign));
    let won = app(counted(&[(1, 3_161, 2_445), (3, 3_154, 2_378)]));
    told(
        &words(&won, OrganizerInspector::Election),
        &["We won both seats we ran for."],
    );
}

#[test]
fn a_count_that_we_won_in_part_says_how_many_votes_a_bill_still_lacks() {
    let mut page = counted(&[(1, 4_757, 0), (2, 100, 200)]);
    page.general.as_mut().expect("the count").unopposed = Known::Held(vec![Elected {
        seat: 5,
        organization: OURS,
        line: None,
    }]);
    told(
        &words(&app(page), OrganizerInspector::Election),
        &[
            "We won 2 of the 3 seats we ran for.",
            "From period 4 we hold 2 of the 15 seats. A bill needs 8 votes to pass, so we need 6 more.",
            "5 Ours no race",
            "Nobody ran against us for 1 seat.",
        ],
    );
    told(
        &words(&app(counted(&[(7, 9, 1)])), OrganizerInspector::Election),
        &["We won seat 7 on the county commission."],
    );
}

#[test]
fn a_bill_that_is_law_says_for_how_many_people_and_who_voted_which_way() {
    let mut app = app(voted(11, &relief()));
    assert_eq!(
        open(&app),
        OrganizerInspector::CountyVote,
        "it opens by itself"
    );
    told(
        &words(&app, OrganizerInspector::CountyVote),
        &[
            "Our bill is law, 11 to 4, over the Executive's veto.",
            "11 aye and 4 nay. A bill needs 8 to pass, and 10 to beat the Executive's veto.",
            "11 Ours Aye",
            "12 Theirs Nay",
            "$97.09 a period each: It goes to everyone on county relief: 71,765 people now. Each of them gets $48.55 a period today. It's law from period 4. The county pays the new amount from period 5.",
            "11 seats of ours voted aye. 4 seats of the incumbents voted nay. The Executive vetoed it, and our 11 votes beat the veto.",
            "Our members took our programme to coworkers 460,000 times, at 2 kinds of workplace across the county.",
            "We moved the bill in period 2.",
        ],
    );
    assert_eq!(picture(&mut app), [440.0], "the picture of a law of ours");
    for board in [
        OrganizerInspector::Government,
        OrganizerInspector::CountyLedger,
    ] {
        assert!(leads_to(&mut app, board), "{board:?}");
    }
}

#[test]
fn a_bill_voted_down_or_vetoed_changes_nothing_and_says_what_it_lacked() {
    let mut down = app(voted(1, &relief()));
    told(
        &words(&down, OrganizerInspector::CountyVote),
        &[
            "The commission voted our bill down, 1 to 14.",
            "Nothing changes: County relief stays at $48.55 a period for each person. 71,765 people are on it now.",
            "1 seat of ours voted aye. 14 seats of the incumbents voted nay.",
            "It was 7 votes short.",
        ],
    );
    assert_eq!(
        picture(&mut down),
        [660.0],
        "the picture of a bill that failed"
    );
    told(
        &words(&app(voted(9, &relief())), OrganizerInspector::CountyVote),
        &[
            "Our bill passed, 9 to 6, and the Executive's veto killed it.",
            "The Executive vetoed it. Beating that takes 10 votes, and it had 9.",
            "It was 1 vote short.",
        ],
    );
}

/// Michigan forbids a county's pay floor on private employers, so the commission's vote for one changes nothing.
#[test]
fn a_bill_that_michigan_voids_is_no_win() {
    let floor = LawRow {
        lever: Lever::PrivatePayFloor,
        scope: Lever::PrivatePayFloor.scope(),
        value: LawValue::Floor(vec![babylon_practice_contract::FloorStep {
            from_period: LIVE + 1,
            hourly_micros: 30_000_000,
        }]),
        ..relief()
    };
    let mut app = app(voted(11, &floor));
    told(
        &words(&app, OrganizerInspector::CountyVote),
        &[
            "Our bill passed, 11 to 4, but a law above the county voids it.",
            "Nothing changes",
        ],
    );
    assert_eq!(picture(&mut app), [660.0]);
}

#[test]
fn a_bill_that_lapsed_says_that_it_had_no_vote() {
    let government = CountyGovernment {
        law: CountyLaw {
            lapsed: vec![CountyLapsedMotion {
                lapsed_period: LIVE,
                motion: motion(&relief()),
                reason: babylon_practice_contract::LapseReason::MoverHoldsNoSeat,
            }],
            ..CountyLaw::default()
        },
        ..CountyGovernment::standing(commission(0))
    };
    let app = app(page(&government, &[], vec![]));
    told(
        &words(&app, OrganizerInspector::CountyVote),
        &["Our bill died without a vote: we hold no seat.", "No vote"],
    );
}

/// A vote and a count can be news in one period: the vote opens first, then the count, and each opens once.
#[test]
fn the_vote_opens_before_the_count_and_each_opens_once() {
    let mut page = voted(11, &relief());
    page.general = counted(&[(1, 5, 1)]).general;
    let mut app = app(page);
    let close = |app: &mut App| {
        campaign_tests::act(app, OrganizerAction::CloseInspector);
        app.update();
        app.update();
        open(app)
    };
    assert_eq!(open(&app), OrganizerInspector::CountyVote);
    let news = ending::news(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    assert_eq!(
        news.as_deref(),
        Some("Our bill is law, 11 to 4, over the Executive's veto."),
        "the next advice starts from it"
    );
    assert_eq!(close(&mut app), OrganizerInspector::Election);
    assert_eq!(close(&mut app), OrganizerInspector::Closed);
}

#[test]
fn another_organization_s_bill_and_an_old_vote_open_no_page() {
    let mut old = voted(11, &relief());
    old.roll_call.as_mut().expect("the vote").voted_period = LIVE - 1;
    let mut theirs = voted(11, &relief());
    theirs.roll_call.as_mut().expect("the vote").roll_call.mover = INCUMBENTS;
    for page in [old, theirs] {
        assert_eq!(county_vote::pause_message(Some(&page)), None);
        assert_eq!(open(&app(page)), OrganizerInspector::Closed);
    }
}
