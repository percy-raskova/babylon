//! The Government reading (ADR364; elections and government design G.3, D): who holds the county,
//! each row of law with its status and the row that preempts it, the election law with its sources,
//! the roll call seat by seat, and the county's ledger, which a seat opens. Its controls move a bill
//! of our programme, refused by name without a seat.
use super::super::super::{OrganizerAction, TextPart};
use super::campaign_tests::{self, OURS};
use super::ending_tests;
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::county_line::{self, Leads};
use crate::organizer::government_cards::{self, Shown};
use crate::organizer::government_read::GovernmentRead;
use crate::organizer::sheets::Sheet;
use crate::organizer::workspace::{self, BillVotes, PossibleBenefit};
use crate::organizer::{government, government_words, OrganizerClient, OrganizerInspector};
use babylon_persistence::national_economy::government::{CountyGovernmentPage, GovernmentReader};
use babylon_practice_contract::{
    CountyDebtOrder, CountyGovernment, CountyLaw, CountyMotion, CountyRollCall, EnactingAct,
    EventId, FloorStep, LawEffective, LawJurisdiction, LawRow, LawStatus, LawValue, Lever, Nominee,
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

/// The board above the record, as the player sees it.
fn board(app: &App) -> Shown {
    government_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        Perspective::PlayerKnowledge,
        GodMode::Off,
    )
    .expect("a page of the government")
}

/// The card of this name on the board.
fn card(shown: &Shown, name: &str) -> Sheet {
    shown
        .cards
        .iter()
        .chain(&shown.law)
        .find(|card| card.name == name)
        .unwrap_or_else(|| panic!("a card named {name}: {}", shown.words()))
        .clone()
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
    let shown = board(&app);
    let floor = card(
        &shown,
        "The county's law: a pay floor for the employers in the county",
    )
    .words();
    assert!(
        floor.contains("$30.00 an hour from period 2. PREEMPTED: void, by Michigan's row on no local labour rule for private employers (from period "),
        "a preempted row names the row above that voids it: {floor}"
    );
    assert!(
        floor.ends_with("The commission voted it in. Nothing in the game follows this law yet."),
        "{floor}"
    );
    let ban = card(
        &shown,
        "Michigan's law: no local labour rule for private employers",
    );
    assert_eq!(
        ban.lines[0].1,
        "The county can't make a law on a pay floor for the employers in the county."
    );
    let headings: Vec<_> = shown.folded.iter().map(|fold| &fold.heading).collect();
    assert_eq!(
        headings,
        [
            "Laws nothing in the game follows yet",
            "Michigan's election law",
            "Roads that are closed to us"
        ]
    );
    let unread = &shown.folded[0].lines;
    assert_eq!(
        unread.len(),
        4,
        "the sentence over them and three laws: {unread:?}"
    );
    assert!(
        unread[1].starts_with(
            "The nation's law: the minimum wage. $7.25 an hour from period 1. In force. Observed: "
        ),
        "{unread:?}"
    );
    assert!(
        shown
            .law
            .iter()
            .all(|card| !card.name.contains("the minimum wage")),
        "a folded law stands on no card: {}",
        shown.words()
    );
    assert!(
        shown.folded[1].lines.iter().any(
            |line| line.starts_with("Michigan · one party's ticket in a primary · MCL 168.576")
        ),
        "each rule is named in words with its source: {}",
        shown.words()
    );
    assert!(shown.folded[2].lines.contains(
        &"Statewide ballot initiative · CLOSED · The campaign counts votes only in Wayne County. An initiative needs a count across Michigan.".to_owned()
    ));
    assert_eq!(
        shown.lead,
        "We hold none of the commission's 15 seats, and moving a bill takes one."
    );
    assert_eq!(shown.cards[0].name, "Our seats", "what is ours comes first");
    for reading in [
        OrganizerInspector::Campaign,
        OrganizerInspector::CountyLedger,
    ] {
        assert!(
            ending_tests::leads_to(&mut app, reading),
            "{reading:?} opens from here"
        );
    }
    campaign_tests::assert_lines(
        &body,
        &[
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
            "THE COUNTY'S LEDGER · FULL VIEW",
            "Wayne General · asked $1,800 · paid $1,200 · cut $600.00",
        ],
    );
    assert!(!body.contains("only by its public records"), "{body}");
    let whole = government_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        Perspective::FullObserver,
        GodMode::On,
    )
    .expect("the full page");
    assert!(whole.lead.starts_with("We hold none"), "{}", whole.lead);
    assert_eq!(
        card(&whole, "The county's money").words(),
        "The county's money: The county holds $5,000. Its spending limit is $9,000. In period 3 it cut 1 of 1 request, by $600.00 in all."
    );
    assert_eq!(
        card(&board(&app), "The county's money").words(),
        "The county's money: It takes a seat to see each request, payment and cut. The totals are public."
    );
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
    let unseated = campaign_tests::page(
        Some(&governed(false)),
        book(vec![]),
        &campaign_tests::known(),
    );
    let mut app = campaign_tests::fixture(Some(unseated.clone()));
    show(&mut app, unseated);
    campaign_tests::act(&mut app, GOVERNMENT);
    assert_eq!(
        government_cards::shown_acts(app.world_mut()),
        vec![],
        "a bill that would be refused has no button"
    );
    let refused = card(&board(&app), "A bill we pledged");
    assert_eq!(
        refused.words(),
        "A bill we pledged: When the county is short, it pays its creditors first. We hold no seat to move a bill from."
    );
    assert_eq!(refused.acts, vec![]);
    let seated = campaign_tests::page(
        Some(&governed(true)),
        book(vec![1]),
        &campaign_tests::known(),
    );
    show(&mut app, seated);
    let shown = board(&app);
    assert_eq!(
        card(&shown, "A bill we can move").acts,
        vec![(
            "Move this bill · 8 hours".to_owned(),
            OrganizerAction::Choose(bill)
        )]
    );
    assert_eq!(
        card(&shown, "What a bill needs").words(),
        "What a bill needs: 8 of the 15 votes to pass. 10 to beat the Executive's veto. Our bill would get 1, so it fails, 7 votes short. The incumbents vote for a bill only when it pays owners, and none of ours does."
    );
    assert_eq!(government_cards::shown_acts(app.world_mut()), vec![bill]);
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

/// Puts `page` on show in the fixture's own perspective, which is the full view: as what we know, and as the full
/// view's answer.
fn show(app: &mut App, page: CountyGovernmentPage) {
    let context = app.world().resource::<ObserverSession>().context();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    client.government_read = GovernmentRead::answered(context, Ok(Some(page.clone())));
    client.government = Some(page);
    app.update();
    app.update();
}

/// The board with the first `ours` seats held by us, and what else `change` does to the page.
fn seated(ours: u16, change: impl FnOnce(&mut CountyGovernmentPage)) -> Shown {
    let mut county = governed(false);
    for seat in &mut county.body.seats {
        if seat.number <= ours {
            seat.organization = OURS;
        }
    }
    let mut page = campaign_tests::page(
        Some(&county),
        book((1..=ours).collect()),
        &campaign_tests::known(),
    );
    change(&mut page);
    board(&campaign_tests::fixture(Some(page)))
}

#[test]
fn the_government_s_board_says_what_our_seats_carry_and_whose_the_others_are() {
    let lead = |ours| seated(ours, |_| {}).lead;
    assert_eq!(
        lead(7),
        "We hold 7 of the commission's 15 seats, and a bill needs 8 votes."
    );
    assert_eq!(
        lead(8),
        "We hold 8 of the commission's 15 seats: enough to pass a bill, but not to beat the Executive's veto."
    );
    assert_eq!(
        lead(10),
        "We hold 10 of the commission's 15 seats: enough to pass a bill, and to beat the Executive's veto."
    );
    let gets = |ours| {
        card(&seated(ours, |_| {}), "What a bill needs").lines[2]
            .1
            .clone()
    };
    assert_eq!(gets(7), "Our bill would get 7, so it fails, 1 vote short.");
    assert_eq!(
        gets(9),
        "Our bill would get 9. It passes, and a veto stops it."
    );
    assert_eq!(gets(10), "Our bill would get 10, enough for both.");
    assert_eq!(
        card(&seated(7, |_| {}), "Our seats").words(),
        "Our seats: We hold seats 1 to 7. The incumbents hold seats 8 to 15. Every term ends in period 53."
    );
}

#[test]
fn a_bill_that_waits_for_its_vote_and_one_that_is_law_say_so_and_take_no_order() {
    let ours = |from, value: LawValue| LawRow {
        lever: Lever::OrderWhenShort,
        scope: Lever::OrderWhenShort.scope(),
        value,
        effective: LawEffective { from, until: None },
        ..private_floor()
    };
    let creditors = LawValue::DebtOrder(CountyDebtOrder::Creditors);
    let waiting = seated(11, |page| {
        page.motion = Some(CountyMotion {
            moved_period: 3,
            mover: OURS,
            receipt_id: [3; 32],
            bill: ours(5, creditors.clone()),
        });
    });
    assert_eq!(
        waiting.lead,
        "The commission votes in period 4 on the claim the county pays first when short."
    );
    assert_eq!(
        card(&waiting, "Up for a vote").words(),
        "Up for a vote: The claim the county pays first when short: when short, it pays its creditors first. Moved by us in period 3. The commission votes in period 4. If it passes, it's law from period 5."
    );
    let law = |from, value: LawValue| {
        seated(11, |page| {
            let line = page.law.last_mut().expect("the county's own law");
            line.row = ours(from, value);
            line.status = Some(if from > campaign_tests::LIVE {
                LawStatus::Pending
            } else {
                LawStatus::InForce
            });
            line.read_by_economy = true;
        })
    };
    let made = card(&law(4, creditors.clone()), "A bill we made law");
    assert_eq!(
        made.words(),
        "A bill we made law: When the county is short, it pays its creditors first. It passed, and it's law from period 4."
    );
    assert_eq!(made.acts, vec![]);
    assert!(card(&law(2, creditors), "A bill we made law")
        .words()
        .ends_with("It has been law since period 2."));
    let other = law(2, LawValue::DebtOrder(CountyDebtOrder::Force));
    assert_eq!(card(&other, "A bill we can move").acts.len(), 1);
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
    assert!(card(1).contains("It needs 8 and we hold 1, so it fails"));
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
        "We hold seat 1 on the county commission, and the county's books are open to us. A bill needs 8 votes, and ours has 1."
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
