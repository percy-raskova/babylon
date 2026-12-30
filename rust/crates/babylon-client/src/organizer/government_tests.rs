//! The Government reading (ADR364; elections and government design G.3, D): who holds the county,
//! each row of law with its status and the row that preempts it, the election law with its sources,
//! the roll call seat by seat, and the county's ledger, which a seat opens. Its controls move a bill
//! of our programme, refused by name without a seat.
use super::super::super::{OrganizerAction, TextPart};
use super::campaign_tests::{self, OURS};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::county_line::{self, Leads};
use crate::organizer::government_read::GovernmentRead;
use crate::organizer::workspace::{self, BillVotes, PossibleBenefit};
use crate::organizer::{government, government_words, OrganizerClient, OrganizerInspector};
use babylon_persistence::national_economy::government::GovernmentReader;
use babylon_practice_contract::{
    CountyDebtOrder, CountyGovernment, CountyLaw, CountyMotion, CountyRollCall, EnactingAct,
    EventId, FloorStep, LawEffective, LawJurisdiction, LawRow, LawValue, Lever, Nominee,
    OrganizerBill, OrganizerChoice, OrganizerElectionBook, PartyLine, RollCall, SeatRollCall,
    SeatVote,
};
use bevy::prelude::App;

const GOVERNMENT: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Government);

fn private_floor() -> LawRow {
    LawRow {
        jurisdiction: LawJurisdiction::Place(*b"26163"),
        lever: Lever::PrivatePayFloor,
        scope: Lever::PrivatePayFloor.scope(),
        value: LawValue::Floor(vec![FloorStep {
            from_period: 2,
            hourly_micros: 30_000_000,
        }]),
        band: None,
        effective: LawEffective {
            from: 2,
            until: None,
        },
        enacting_act: EnactingAct::Event(EventId([7; 32])),
    }
}

/// The government with the private floor enacted and its roll call, and seat 1 held by us where
/// `seated`.
fn governed(seated: bool) -> CountyGovernment {
    let mut body = super::campaign_tests::terms()
        .opening_body()
        .expect("the Commission opens");
    if seated {
        body.seats[0].organization = OURS;
    }
    let roll_call = CountyRollCall {
        voted_period: 1,
        motion: CountyMotion {
            moved_period: 0,
            mover: OURS,
            receipt_id: [3; 32],
            bill: private_floor(),
        },
        roll_call: RollCall {
            mover: OURS,
            bill: private_floor(),
            seats: body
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
                .collect(),
            ayes: u16::from(seated),
            nays: 15 - u16::from(seated),
            passed: false,
            vetoed: false,
            overridden: false,
        },
    };
    CountyGovernment {
        law: CountyLaw {
            roll_call: Some(roll_call),
            enacted: vec![private_floor()],
            ..CountyLaw::default()
        },
        ..CountyGovernment::standing(body)
    }
}

fn book(seats: Vec<u16>) -> OrganizerElectionBook {
    OrganizerElectionBook {
        campaign: Some(campaign_tests::our_campaign(&[], 0)),
        seats,
    }
}

fn reading(app: &App) -> String {
    government::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        Perspective::PlayerKnowledge,
        GodMode::Off,
    )
}

#[test]
fn the_board_opens_the_government_with_the_law_its_status_and_the_row_that_preempts() {
    let government = governed(false);
    let mut app = campaign_tests::as_player(campaign_tests::fixture(Some(campaign_tests::page(
        Some(&government),
        book(vec![]),
        &campaign_tests::known(),
    ))));
    campaign_tests::act(&mut app, GOVERNMENT);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Government
    );
    let body = campaign_tests::painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(body, reading(&app));
    assert!(!body.contains("Wayne General · asked"), "{body}");
    assert!(body.starts_with(government::QUESTION), "{body}");
    assert!(
        body.contains("the county (26163) · a pay floor for the employers in the county · $30.00 an hour from period 2 · PREEMPTED: void, by Michigan's row on no local labour rule for private employers (from period "),
        "a preempted row names the row above that voids it: {body}"
    );
    assert!(
        body.contains("nothing in the game follows it yet"),
        "{body}"
    );
    assert!(body.contains("ELECTION LAW · Observed"), "{body}");
    assert!(
        body.contains("\nMichigan · one party's ticket in a primary · MCL 168.576"),
        "each rule is named in words with its source: {body}"
    );
    assert!(
        body.contains("MCL 168.576"),
        "each rule with its source: {body}"
    );
    campaign_tests::assert_lines(
        &body,
        &[
            "Statewide ballot initiative · CLOSED · The campaign counts votes only in Wayne County. An initiative needs a count across Michigan.",
            "0 ayes · 15 nays · FAILED",
            "  Seat 1 · the incumbents · nay",
            "Win a seat to see each request, payment and cut. Open County ledger for public totals.",
        ],
    );
}

#[test]
fn a_seat_opens_the_county_s_ledger_and_our_seat_s_vote() {
    let government = governed(true);
    let app = campaign_tests::as_player(campaign_tests::fixture(Some(campaign_tests::page(
        Some(&government),
        book(vec![1]),
        &campaign_tests::known(),
    ))));
    let body = reading(&app);
    campaign_tests::assert_lines(
        &body,
        &[
            "Cash · $5,000 · spending limit $9,000",
            "Turn 3 · payments",
            "Wayne General · asked $1,800 · paid $1,200 · cut $600.00",
            "Next turn · standing amounts",
            "Wayne General · $2,000 · priority spending",
            "Municipal offices · $1,000 · priority spending",
            "    The office can spend $600.00. The county can refill it for next turn. It has $400.00 less than its operating budget.",
            "  Seat 1 · us · aye",
            "1 aye · 14 nays · FAILED",
            "It needed 8 ayes to pass, and 10 to beat the Executive's veto. The incumbents vote for a bill only when it pays owners, and this one doesn't.",
        ],
    );
    assert!(!body.contains("ledger is not held"), "{body}");
}

#[test]
fn the_full_ledger_says_why_we_can_read_it_without_a_seat() {
    let county = governed(false);
    let mut app = campaign_tests::fixture(Some(campaign_tests::page(
        Some(&county),
        book(vec![]),
        &campaign_tests::known(),
    )));
    let full = campaign_tests::page(Some(&county), book(vec![]), &GovernmentReader::Full);
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .government_read = GovernmentRead::answered(context, Ok(Some(full)));
    let body = government::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        Perspective::FullObserver,
        GodMode::On,
    );
    campaign_tests::assert_lines(
        &body,
        &[
            "OUR SEATS · none. Moving a bill needs a seat.",
            "THE COUNTY'S LEDGER · FULL VIEW",
            "Wayne General · asked $1,800 · paid $1,200 · cut $600.00",
        ],
    );
    assert!(!body.contains("only by its public records"), "{body}");
    let known = reading(&app);
    assert!(!known.contains("Wayne General · asked"), "{known}");
    assert!(known.contains("Win a seat"), "{known}");
}

#[test]
fn moving_a_bill_is_refused_by_name_without_a_seat_and_admitted_with_one() {
    let bill = OrganizerChoice::MoveBill {
        bill: OrganizerBill::OrderWhenShort(CountyDebtOrder::Creditors),
    };
    // The fixture's own perspective: a change of it leaves a status request in flight, and a
    // control drafts nothing while one is.
    let mut app = campaign_tests::fixture(Some(campaign_tests::page(
        Some(&governed(false)),
        book(vec![]),
        &campaign_tests::known(),
    )));
    campaign_tests::act(&mut app, GOVERNMENT);
    assert_eq!(government::shown_acts(app.world_mut()), vec![bill]);
    let controls = government::controls(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    assert_eq!(
        controls[0].label,
        "Move a bill · when the county is short, it pays its creditors first · 8 hours\nREFUSED: We hold no seat to move a bill from."
    );
    let seated = campaign_tests::page(
        Some(&governed(true)),
        book(vec![1]),
        &campaign_tests::known(),
    );
    app.world_mut().resource_mut::<OrganizerClient>().government = Some(seated);
    let controls = government::controls(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    assert_eq!(
        controls[0].label,
        "Move a bill · when the county is short, it pays its creditors first · 8 hours"
    );
    let body = reading(&app);
    assert!(
        body.contains(
            "Our bill would get 1 aye. It needs 8 to pass, and 10 to beat the Executive's veto."
        ),
        "{body}"
    );
    campaign_tests::act(&mut app, OrganizerAction::Choose(bill));
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(client.choice(), bill, "{}", client.message);
    let compared = workspace::comparison(client, app.world().resource::<ObserverSession>())
        .expect("the plan on the table");
    let votes = BillVotes {
        ours: 1,
        to_pass: 8,
        to_override: 10,
    };
    assert_eq!(
        compared.alternatives[0].benefit,
        PossibleBenefit::Bill(Some(votes))
    );
}

#[test]
fn the_card_of_a_bill_says_before_the_hours_are_spent_whether_it_can_pass() {
    let card = |ours| {
        government_words::our_bill_on_the_card(BillVotes {
            ours,
            to_pass: 8,
            to_override: 10,
        })
    };
    assert!(card(1).contains("We hold 1 of the 8 votes it needs, so it fails"));
    assert!(card(7).contains("so it fails"));
    assert!(card(8).contains("so it passes, but beating the Executive's veto takes 10"));
    assert!(card(9).contains("so it passes, but"));
    assert!(card(10).contains("enough to beat the Executive's veto too"));
}

/// The home panel follows our campaign: file by a period, reach households before the count, and then the seat.
#[test]
fn the_home_panel_says_what_our_campaign_needs_and_what_our_seat_is_good_for() {
    let said = |government: &CountyGovernment, filed: Option<&[u16]>, seats: Vec<u16>, period| {
        let book = OrganizerElectionBook {
            campaign: filed.map(|filed| campaign_tests::our_campaign(filed, 0)),
            seats,
        };
        let mut page = campaign_tests::page(Some(government), book, &campaign_tests::known());
        page.period = period;
        county_line::of(&page, OURS)
    };
    let standing = governed(false);
    let live = campaign_tests::LIVE;
    let page = campaign_tests::page(Some(&standing), book(vec![]), &campaign_tests::known());
    let cycle = page.cycle.expect("the cycle of 2028");

    assert_eq!(said(&standing, None, vec![], live), None, "no campaign");
    let (words, leads) = said(&standing, Some(&[]), vec![], live).expect("declared");
    assert_eq!(leads, Leads::Campaign);
    assert_eq!(
        words,
        format!(
            "Our campaign for the county stands for no seat yet. File in a party's primary by period {}, or without a party by period {}.",
            cycle.filing_closes, cycle.qualifying_closes
        )
    );
    // The last period an act can still file in is the one that closes with the filing.
    let (words, _) =
        said(&standing, Some(&[]), vec![], cycle.filing_closes - 1).expect("still open");
    assert!(words.contains("File in a party's primary by"), "{words}");
    let (words, _) = said(&standing, Some(&[]), vec![], cycle.filing_closes).expect("petitions");
    assert!(
        words.ends_with(&format!("File by period {}.", cycle.qualifying_closes)),
        "{words}"
    );
    let (words, _) = said(&standing, Some(&[]), vec![], cycle.qualifying_closes).expect("closed");
    assert!(
        words.ends_with("Filing is closed for this election."),
        "{words}"
    );

    let (words, _) = said(&standing, Some(&[1]), vec![], live).expect("filed");
    assert!(
        words.starts_with(&format!(
            "We stand for seat 1: the primary is counted in period {}, and the county votes in period {}.",
            cycle.primary, cycle.count
        )),
        "{words}"
    );
    let (words, _) = said(&standing, Some(&[1]), vec![], cycle.primary).expect("on the ballot");
    assert!(
        words.starts_with(&format!(
            "We stand for seat 1: the county votes in period {}.",
            cycle.count
        )),
        "{words}"
    );
    let mut lost = governed(false);
    lost.nominees = vec![Nominee {
        seat: 1,
        line: PartyLine::LargerParty,
        organization: OURS + 1,
    }];
    let (words, _) = said(&lost, Some(&[1]), vec![], cycle.primary).expect("lost");
    assert!(words.starts_with("We lost the primary"), "{words}");

    assert_eq!(
        said(&governed(true), Some(&[1]), vec![], cycle.count),
        None,
        "counted, and no seat"
    );
    let (words, leads) = said(&governed(true), None, vec![1], live).expect("seated");
    assert_eq!(leads, Leads::Government);
    assert_eq!(
        words,
        "We hold seat 1 on the county commission, and the county's books are open to us. A bill of ours has 1 of the 8 votes it needs."
    );
    let (words, _) = said(&governed(true), None, vec![1, 4, 9], live).expect("seated");
    assert!(words.starts_with("We hold seats 1, 4 and 9 on"), "{words}");
}

/// The dispatch of the period in which the body votes on our bill says how it went, and no other period's does.
#[test]
fn the_dispatch_says_how_the_commission_voted_on_our_bill() {
    let voted = |change: &dyn Fn(&mut CountyRollCall)| {
        let mut government = governed(true);
        let record = government.law.roll_call.as_mut().expect("a roll call");
        record.voted_period = campaign_tests::LIVE;
        change(record);
        campaign_tests::page(Some(&government), book(vec![1]), &campaign_tests::known())
    };
    let news = |change: &dyn Fn(&mut CountyRollCall)| government_words::vote_news(&voted(change));
    let down = "THE COMMISSION VOTED DOWN OUR BILL, 1 to 14. It needed 8 ayes to pass, and 10 to beat the Executive's veto. The incumbents vote for a bill only when it pays owners, and this one doesn't.";
    assert_eq!(news(&|_| {}).as_deref(), Some(down));
    let passed = |ayes: u16, vetoed, overridden| {
        news(&move |record| {
            record.roll_call = RollCall {
                ayes,
                nays: 15 - ayes,
                passed: true,
                vetoed,
                overridden,
                ..record.roll_call.clone()
            };
        })
        .expect("our bill")
    };
    assert_eq!(
        passed(8, false, false),
        "OUR BILL PASSED, 8 to 7. It is law from period 2."
    );
    assert!(passed(9, true, false).starts_with(
        "THE EXECUTIVE VETOED OUR BILL. It passed 9 to 6, and beating the veto takes 10 votes."
    ));
    assert!(
        passed(11, true, true).starts_with("OUR BILL PASSED OVER THE EXECUTIVE'S VETO, 11 to 4.")
    );
    assert_eq!(news(&|record| record.voted_period -= 1), None, "old news");
    assert_eq!(
        news(&|record| record.roll_call.mover = OURS + 1),
        None,
        "another's bill"
    );

    let mut app = campaign_tests::as_player(campaign_tests::fixture(Some(voted(&|_| {}))));
    let dispatch = campaign_tests::painted(&mut app, |part| matches!(part, TextPart::Aftermath));
    assert!(dispatch.contains(down), "{dispatch}");
}
