//! The Campaign reading (ADR364; elections and government design G.3): the board opens it with each
//! seat's holder and line, the periods left to each date of the cycle, our reach, our petition and
//! the counts as they stand. The known view names what it does not hold; god mode's full view holds
//! every row and the rule. Its controls draft the campaign's acts, each admitted or refused by name.
use super::super::super::{tests, OrganizerAction, TextPart};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::government_read::GovernmentRead;
use crate::organizer::{campaign, campaign_cards, workspace, OrganizerClient, OrganizerInspector};
use babylon_persistence::national_economy::government::{
    self, CountyGovernmentPage, CountyLedgerPage, CountyPaymentLine, CountySpending,
    GovernmentReader, GovernmentSources, OrganizationKnowledge,
};
use babylon_practice_contract::{
    Band, BodyCount, Candidacy, CountyDebtOrder, CountyElectionCalendar, CountyGovernment,
    CountyGovernmentTerms, CountyPrimary, CountyReviewCrew, Filing, LawJurisdiction, LedgerLine,
    LedgerLineKind, Nominee, OrganizationMemberId, OrganizerAgitationNotice, OrganizerCampaign,
    OrganizerCandidacy, OrganizerChoice, OrganizerElectionBook, OrganizerMeetingNotice,
    OrganizerMemberHours, OrganizerProgramme, OrganizerRefusal, OrganizerReliefUnit,
    OrganizerSliceNotice, PartyLine, PartyTerms, PayMode, PositionKey, PrimaryCount, Road,
    RowCount, SeatCount, SlateVotes, GOVERNMENT_OPENING,
};
use bevy::prelude::*;

/// Our organization: the fixture view's actor.
pub(crate) const OURS: u64 = 90;
/// The holder of every seat as the game opens.
pub(crate) const INCUMBENTS: u64 = 900_900;
/// The live period of the admitted fixture.
pub(crate) const LIVE: u64 = 3;
/// The district our neighbourhood votes in.
pub(crate) const HOME: u16 = 1;
/// The neighbourhood's hex, where a canvass knocks.
pub(crate) const NEIGHBOURHOOD: u64 = 0x0872_a100_1fff_ffff;

pub(crate) fn terms() -> CountyGovernmentTerms {
    CountyGovernmentTerms {
        county: *b"26163",
        terms: babylon_practice_contract::wayne_county_commission_terms(),
        calendar: CountyElectionCalendar::new(GOVERNMENT_OPENING, 2024, 4)
            .expect("the Commission's calendar"),
        incumbents: INCUMBENTS,
        filing_fee_micros: babylon_practice_contract::MICHIGAN_COUNTY_FILING_FEE_MICROS,
        parties: Some(
            PartyTerms::new(
                babylon_practice_contract::michigan_parties(),
                babylon_practice_contract::wayne_county_commission_opening_lines(),
                babylon_practice_contract::MICHIGAN_QUALIFYING_PETITION_MINIMUM,
            )
            .expect("Wayne's party terms"),
        ),
    }
}

/// A position we contacted, and one we know nothing of.
pub(crate) fn key(group: u32) -> PositionKey {
    PositionKey {
        group,
        band: Band::Bottom50,
        crew: None,
        at_work: 1,
        seeking: 0,
        units: 0,
    }
}

pub(crate) const CONTACTED: u32 = 0;
pub(crate) const UNKNOWN: u32 = 1;

/// Seat 1's primary on the larger party's line: us against the incumbents.
pub(crate) fn contest() -> SeatCount {
    let line = Some(PartyLine::LargerParty);
    SeatCount {
        seat: 1,
        primary: line,
        holder: INCUMBENTS,
        standing: Some(INCUMBENTS),
        slates: vec![
            SlateVotes {
                organization: INCUMBENTS,
                line,
                votes: 70,
            },
            SlateVotes {
                organization: OURS,
                line,
                votes: 40,
            },
        ],
        rows: vec![
            RowCount {
                key: key(CONTACTED),
                households: 100,
                reached: 35,
                kept: 10,
                switched: 30,
                without_hours: 5,
            },
            RowCount {
                key: key(UNKNOWN),
                households: 80,
                reached: 10,
                kept: 60,
                switched: 10,
                without_hours: 0,
            },
        ],
        winner: INCUMBENTS,
    }
}

/// The government with our filing for seat 1 in the larger party's primary, and that primary
/// counted in the period before `news`, news in `news`.
pub(crate) fn at_the_primary(news: u64) -> CountyGovernment {
    let terms = terms();
    CountyGovernment {
        candidacies: vec![Candidacy {
            organization: OURS,
            seat: 1,
            road: Road::Primary(PartyLine::LargerParty),
            filing: Filing::Filed { period: 2 },
        }],
        primary: Some(CountyPrimary {
            election_year: 2028,
            counted_period: news - 1,
            news_period: news,
            count: PrimaryCount {
                count: BodyCount {
                    body: LawJurisdiction::Place(*b"26163"),
                    seats: vec![contest()],
                    hour_charges: Vec::new(),
                },
                nominees: vec![Nominee {
                    seat: 1,
                    line: PartyLine::LargerParty,
                    organization: INCUMBENTS,
                }],
            },
        }),
        ..CountyGovernment::standing(terms.opening_body().expect("the Commission opens"))
    }
}

/// Our campaign for 2028, declared in period 1: the order when short pledged, `filed` seats on
/// the larger party's line, and `doors` households reached at doors.
pub(crate) fn our_campaign(filed: &[u16], doors: u64) -> OrganizerCampaign {
    OrganizerCampaign {
        declared_period: 1,
        declared_by: [9; 32],
        election_year: 2028,
        programme: OrganizerProgramme {
            county_pay_floor: None,
            order_when_short: Some(CountyDebtOrder::Creditors),
            private_pay_floor: None,
            street_policing: None,
            county_relief: None,
        },
        candidacies: filed
            .iter()
            .map(|seat| OrganizerCandidacy {
                seat: *seat,
                member: member(),
                road: Road::Primary(PartyLine::LargerParty),
                filed_period: 2,
                receipt_id: [8; 32],
            })
            .collect(),
        members_to: OrganizerMemberHours::Workplaces,
        doors,
        workplaces: Vec::new(),
    }
}

pub(crate) fn member() -> OrganizationMemberId {
    OrganizationMemberId::from_bytes([0x4d; 32])
}

/// The page of `government` at the live period, for `reader`, with our `book`.
pub(crate) fn page(
    government: Option<&CountyGovernment>,
    book: OrganizerElectionBook,
    reader: &GovernmentReader,
) -> CountyGovernmentPage {
    let terms = terms();
    let crews: Vec<CountyReviewCrew> = vec![CountyReviewCrew {
        crew_id: [1; 32],
        group: 0,
        site_id: [4; 32],
        unit_id: [5; 32],
        workplace_label: "Wayne General".to_owned(),
        pay_mode: PayMode::Wage,
    }];
    government::county_government_page(
        &GovernmentSources {
            terms: &terms,
            government,
            crews: &crews,
            period: LIVE,
            ledger: CountyLedgerPage {
                cash_micros: 5_000_000_000,
                spending_limit_micros: 9_000_000_000,
                spending: Some(CountySpending {
                    period: LIVE,
                    rows: vec![CountyPaymentLine {
                        label: "Wayne General".to_owned(),
                        asked_micros: 1_800_000_000,
                        paid_micros: 1_200_000_000,
                        cut_micros: 600_000_000,
                    }],
                }),
                lines: vec![
                    LedgerLine {
                        kind: LedgerLineKind::PublicWorkplace,
                        label: "Wayne General".to_owned(),
                        amount_micros: 2_000_000_000,
                        first_class: true,
                    },
                    LedgerLine {
                        kind: LedgerLineKind::CityOffice {
                            available_micros: 600_000_000,
                            limit_micros: 700_000_000,
                        },
                        label: "Municipal offices".to_owned(),
                        amount_micros: 1_000_000_000,
                        first_class: true,
                    },
                ],
                debt: None,
            },
            book: Some(book),
            home_seat: Some(HOME),
        },
        reader,
    )
    .expect("the page reads")
}

/// What we know: the one position we contacted.
pub(crate) fn known() -> GovernmentReader {
    GovernmentReader::Organization(OrganizationKnowledge {
        organization: OURS,
        contacted: vec![key(CONTACTED)],
        workplaces: Vec::new(),
    })
}

/// The admitted fixture at its live period with `page` beside the view, the neighbourhood's hex
/// and one member the meeting notice names.
pub(crate) fn fixture(page: Option<CountyGovernmentPage>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        client.government = page;
        let view = client.view.as_mut().expect("fixture status");
        view.agitation = Some(OrganizerAgitationNotice {
            workplace_cell: NEIGHBOURHOOD + 1,
            neighbourhood_cell: NEIGHBOURHOOD,
            agitation_hours: 2,
            workplace_readiness: 0,
            workplace_readiness_after_fade: 0,
            neighbourhood_readiness: 0,
        });
        view.meeting = Some(OrganizerMeetingNotice {
            items: Vec::new(),
            struggle_hours_per_item: 0,
            hours_available: 0,
            slides: Vec::new(),
            split_threshold: 0,
            member_count: 1,
            detentions: Vec::new(),
            cold: Vec::new(),
            slices: vec![OrganizerSliceNotice {
                member: member(),
                household: [6; 32],
                site_id: [4; 32],
                unit_id: [5; 32],
                households: 2,
                joined_period: 1,
            }],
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

/// The app showing only what the player knows.
pub(crate) fn as_player(mut app: App) -> App {
    app.world_mut()
        .resource_mut::<ObserverSession>()
        .set_perspective(Perspective::PlayerKnowledge);
    app.update();
    app.update();
    app
}

pub(crate) fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

pub(crate) fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

pub(crate) fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            text.lines().any(|found| found == *line),
            "{line:?} is missing: {text}"
        );
    }
}

fn reading(app: &App, view_shown: Perspective, god_mode: GodMode) -> String {
    campaign::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        view_shown,
        god_mode,
    )
}

/// Every word of the board's cards.
fn board(app: &App) -> String {
    campaign_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("the live view and a page")
    .words()
}

fn refusal(app: &App, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    let client = app.world().resource::<OrganizerClient>();
    campaign::refusal(client, client.view.as_ref().expect("the view"), choice)
}

fn book(campaign: Option<OrganizerCampaign>) -> OrganizerElectionBook {
    OrganizerElectionBook {
        campaign,
        seats: Vec::new(),
    }
}

fn file(seat: u16, road: Road) -> OrganizerChoice {
    OrganizerChoice::FileCandidacy {
        seat,
        member: member(),
        road,
    }
}

const CAMPAIGN: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Campaign);

#[test]
fn the_board_opens_the_campaign_with_each_seat_the_cycle_s_dates_and_the_periods_left() {
    let government = at_the_primary(LIVE + 1);
    let page = page(Some(&government), book(None), &known());
    let cycle = page.cycle.expect("the cycle of 2028");
    let mut app = as_player(fixture(Some(page)));
    act(&mut app, CAMPAIGN);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Campaign
    );
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Campaign"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(
        body,
        reading(&app, Perspective::PlayerKnowledge, GodMode::Off)
    );
    assert_lines(
        &board(&app),
        &[
            "We've declared no campaign for 2028. Pledge a programme, and we can file for a seat.",
            "Each act takes 8 hours, and our organizer has 16 free. We don't know yet what our account holds this period. We hold no seat.",
            "Filing opens once we've declared a campaign.",
            &format!(
                "Filing closes: Period {}: {} periods left.",
                cycle.filing_closes,
                cycle.filing_closes - LIVE
            ),
            &format!(
                "Petitions close: Period {}: {} periods left.",
                cycle.qualifying_closes,
                cycle.qualifying_closes - LIVE
            ),
            "Seat 1: Held by the incumbents on the larger party's line. Our home district: every door we knock on is here.",
            "Seat 9: Held by the incumbents on the smaller party's line.",
        ],
    );
    assert_lines(
        &body,
        &[
            "Seats 1 to 8, 10 to 15 · the incumbents · on the larger party's line · seated in period 1 · term ends in period 53",
            "Seat 9 · the incumbents · on the smaller party's line · seated in period 1 · term ends in period 53",
            "Seat 1 · us · in the larger party's primary · filed in period 2",
            "A new party of our own · CLOSED · MCL 168.685: a new party qualifies statewide only, by a petition of 1 per cent of the last vote for governor with 100 signers in each of half the congressional districts",
        ],
    );
}

#[test]
fn the_known_view_names_what_it_does_not_hold_and_the_full_view_holds_every_row() {
    let government = at_the_primary(LIVE + 1);
    let mut app = fixture(Some(page(Some(&government), book(None), &known())));
    let known_body = reading(&app, Perspective::PlayerKnowledge, GodMode::Off);
    assert_lines(
        &known_body,
        &[
            "Totals · not known: the count's totals is not held: news at period 4",
            "Nominees · not known: the primary's nominees is not held: news at period 4",
            "  1 row of the district not known: a row of the count is not held: the organization has not contacted this position, nor reached or investigated it at its workplace",
        ],
    );
    assert!(
        known_body.contains("100 households · 10 kept what they have · 30 switched"),
        "the row we contacted opens: {known_body}"
    );
    assert!(!known_body.contains("80 households"), "{known_body}");
    assert!(known_body.contains("KNOWN ONLY"), "{known_body}");
    assert!(!known_body.contains("THE RULE"), "{known_body}");

    let full = page(Some(&government), book(None), &GovernmentReader::Full);
    let context = app.world().resource::<ObserverSession>().context();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .government_read = GovernmentRead::answered(context, Ok(Some(full)));
    let full_body = reading(&app, Perspective::FullObserver, GodMode::On);
    assert!(full_body.contains("FULL VIEW"), "{full_body}");
    assert!(full_body.contains("THE RULE"), "{full_body}");
    assert_lines(
        &full_body,
        &[
            "Totals · the incumbents on the larger party's line · 70 votes · us on the larger party's line · 40 votes",
            "Nominees · seat 1 on the larger party's line: the incumbents",
        ],
    );
    assert!(
        full_body.contains("80 households · 60 kept what they have · 10 switched"),
        "every row opens in the full view: {full_body}"
    );
    assert!(!full_body.contains("not known: a row"), "{full_body}");
    assert_eq!(
        reading(&app, Perspective::FullObserver, GodMode::Off),
        known_body,
        "out of god mode the full view is not reachable, and the page stays known only"
    );
}

#[test]
fn without_a_campaign_the_controls_declare_and_refuse_the_acts_that_need_one() {
    let mut app = as_player(fixture(Some(page(None, book(None), &known()))));
    act(&mut app, CAMPAIGN);
    let acts = campaign_cards::shown_acts(app.world_mut());
    let unit_price = campaign::unit_price(app.world().resource::<OrganizerClient>());
    for programme in campaign::programmes(unit_price) {
        let declare = OrganizerChoice::DeclareCampaign { programme };
        assert!(acts.contains(&declare), "{acts:?}");
        assert_eq!(refusal(&app, declare), None, "a campaign may be declared");
    }
    let canvass = OrganizerChoice::Canvass {
        site: NEIGHBOURHOOD,
    };
    assert!(
        !acts.contains(&canvass),
        "a refused act has no button: {acts:?}"
    );
    assert_eq!(refusal(&app, canvass), Some(OrganizerRefusal::NoCampaign));
    assert_eq!(
        refusal(
            &app,
            OrganizerChoice::SendMembers {
                to: OrganizerMemberHours::Doors
            }
        ),
        Some(OrganizerRefusal::NoCampaign)
    );
    assert_eq!(
        refusal(&app, file(1, Road::WithoutAffiliation)),
        Some(OrganizerRefusal::NoCampaign)
    );
    assert!(
        !acts
            .iter()
            .any(|act| matches!(act, OrganizerChoice::FileCandidacy { .. })),
        "no filing is offered without a campaign: {acts:?}"
    );
    assert_lines(
        &board(&app),
        &[
            "Pledge a programme",
            "Knock on doors: We have declared no campaign that stands.",
            "Our members' hours: We have declared no campaign that stands.",
            "Creditors paid first: When the county is short, it pays its creditors first.",
        ],
    );
}

/// Whom a pledge of relief wins, on its card before we declare it and after. A game that reached 307,165 households at
/// Wayne's three largest workplaces lost nine seats, and no screen had said whose votes it had to win.
const WHOM_RELIEF_WINS: &str = "It wins the households on county relief that we reach. The county's own staff gain nothing by it, and those we reach stay home.";

#[test]
fn a_pledge_of_relief_and_the_voting_rule_say_whose_votes_to_win() {
    let mut campaign = our_campaign(&[1], 0);
    campaign.programme = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        county_relief: Some(OrganizerReliefUnit {
            unit_micros: 90_000_000,
        }),
        street_policing: None,
    };
    let app = as_player(fixture(Some(page(None, book(Some(campaign)), &known()))));
    let cards = board(&app);
    assert!(cards.contains(WHOM_RELIEF_WINS), "{cards}");
    let rules = campaign_cards::rule("How people vote").expect("the board has the rule");
    assert!(
        rules.contains(&"The county's own staff and the households on its relief vote for the incumbents when no campaign reaches them."),
        "{rules:?}"
    );
}

/// The Director's ruling of 19 December 2026 ("Yes, winnable"): a county race is won through
/// county relief, so where the county's unit of relief is known the reading offers a programme of
/// county relief at twice what a unit pays now, and the campaign may declare it.
#[test]
fn with_the_countys_relief_known_the_controls_offer_a_programme_of_county_relief() {
    let mut app = as_player(fixture(Some(page(None, book(None), &known()))));
    let county = crate::organizer::ui::county_tests::fixture();
    let unit = county.unit_price_micros;
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .county_review = Some(county);
    app.update();
    act(&mut app, CAMPAIGN);
    let relief = OrganizerChoice::DeclareCampaign {
        programme: OrganizerProgramme {
            county_pay_floor: None,
            order_when_short: None,
            private_pay_floor: None,
            street_policing: None,
            county_relief: Some(OrganizerReliefUnit {
                unit_micros: unit * campaign::RELIEF_PLEDGE_TIMES,
            }),
        },
    };
    let acts = campaign_cards::shown_acts(app.world_mut());
    assert!(acts.contains(&relief), "{acts:?}");
    assert_eq!(refusal(&app, relief), None, "a campaign may pledge relief");
    let cards = board(&app);
    assert!(
        cards.contains("\nCounty relief: County relief of ")
            && cards.contains(" a period for each person on it."),
        "{cards}"
    );
    assert!(cards.contains(WHOM_RELIEF_WINS), "{cards}");
    assert_eq!(
        campaign::programmes(None).len(),
        4,
        "without the county's relief the reading offers the two orders when short and two ways to police"
    );
}

#[test]
fn a_standing_campaign_offers_each_seat_on_each_road_and_refuses_by_name() {
    let mut app = as_player(fixture(Some(page(
        None,
        book(Some(our_campaign(&[1], 0))),
        &known(),
    ))));
    act(&mut app, CAMPAIGN);
    let acts = campaign_cards::shown_acts(app.world_mut());
    for seat in 2..=15 {
        for road in [
            Road::Primary(PartyLine::LargerParty),
            Road::Primary(PartyLine::SmallerParty),
        ] {
            assert!(acts.contains(&file(seat, road)), "seat {seat} {road:?}");
        }
        assert!(
            !acts.contains(&file(seat, Road::WithoutAffiliation)),
            "the petition for seat {seat} is short, so it has no button"
        );
    }
    assert!(
        !acts
            .iter()
            .any(|act| matches!(act, OrganizerChoice::FileCandidacy { seat: 1, .. })),
        "we have filed for seat 1: {acts:?}"
    );
    let declare = OrganizerChoice::DeclareCampaign {
        programme: campaign::programmes(None)[0],
    };
    assert_eq!(
        refusal(&app, declare),
        Some(OrganizerRefusal::CampaignStanding)
    );
    assert_eq!(
        refusal(&app, file(1, Road::Primary(PartyLine::SmallerParty))),
        Some(OrganizerRefusal::CandidacyStands),
        "we stand once for a seat in a cycle"
    );
    assert_eq!(
        refusal(&app, file(2, Road::Primary(PartyLine::LargerParty))),
        None,
        "a party's primary is open until the filing period"
    );
    assert_eq!(
        refusal(&app, file(2, Road::WithoutAffiliation)),
        Some(OrganizerRefusal::PetitionShort),
        "no door and no workplace reached: the petition is short"
    );
    assert_eq!(
        refusal(
            &app,
            OrganizerChoice::Canvass {
                site: NEIGHBOURHOOD
            }
        ),
        None
    );
    assert_eq!(
        refusal(&app, OrganizerChoice::Canvass { site: 7 }),
        Some(OrganizerRefusal::InvalidCommand),
        "a canvass knocks only at the neighborhood's hex"
    );
    assert_eq!(
        refusal(&app, file(16, Road::WithoutAffiliation)),
        Some(OrganizerRefusal::InvalidCommand),
        "the body has 15 seats"
    );
    let name = member().party_name();
    assert_lines(
        &board(&app),
        &[
            "We filed for seat 1 in 2028. The primary is counted in period 47.",
            &format!("To file for a seat, we name {name}. A party's primary costs $100.00. Without a party, it takes a petition of 900 names."),
            &format!("Seat 1: Held by the incumbents on the larger party's line. Our home district: every door we knock on is here. We filed {name}, in the larger party's primary."),
            "Seat 2: Held by the incumbents on the larger party's line. 0 of the 900 names for a petition, too few.",
        ],
    );
}

#[test]
fn a_petition_holds_its_signatures_against_the_minimum_and_filing_closes_by_its_period() {
    let mut page = page(None, book(Some(our_campaign(&[], 900))), &known());
    let mut app = as_player(fixture(Some(page.clone())));
    assert_eq!(
        refusal(&app, file(HOME, Road::WithoutAffiliation)),
        None,
        "our 900 doors are all in our home district"
    );
    assert_eq!(
        refusal(&app, file(2, Road::WithoutAffiliation)),
        Some(OrganizerRefusal::PetitionShort),
        "no door of ours is in seat 2's district"
    );
    assert_lines(
        &board(&app),
        &[
            "Seat 1: Held by the incumbents on the larger party's line. Our home district: every door we knock on is here. 900 of the 900 names for a petition, enough.",
            "Seat 2: Held by the incumbents on the larger party's line. 0 of the 900 names for a petition, too few.",
        ],
    );
    let cycle = page.cycle.as_mut().expect("the cycle");
    cycle.filing_closes = LIVE;
    app.world_mut().resource_mut::<OrganizerClient>().government = Some(page);
    assert_eq!(
        refusal(&app, file(2, Road::Primary(PartyLine::LargerParty))),
        Some(OrganizerRefusal::PastFilingPeriod),
        "an act drafted now resolves after the filing period"
    );
    assert_eq!(refusal(&app, file(HOME, Road::WithoutAffiliation)), None);
}

/// A number of doors says nothing alone: the card reads it against the district's homes, a public county total. The
/// members can knock more doors than the district has homes, and the count reaches no household twice.
#[test]
fn the_doors_are_read_against_the_homes_of_our_home_district() {
    let review = crate::organizer::ui::county_tests::fixture();
    let homes: u64 = review.bands.iter().map(|band| band.households).sum();
    let district = babylon_practice_contract::district_share(homes, 15, HOME).expect("seat 1");
    assert!(district > 12, "the fixture's county has homes");
    let grouped = crate::human_numbers::grouped(u128::from(district));
    let all = format!(
        "All {grouped} households in our home district reached at doors. More doors win no more votes."
    );
    for (doors, line) in [
        (
            12,
            format!("12 of the {grouped} households in our home district reached at doors."),
        ),
        (district, all.clone()),
        (district * 3, all),
    ] {
        let mut app = as_player(fixture(Some(page(
            None,
            book(Some(our_campaign(&[], doors))),
            &known(),
        ))));
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .county_review = Some(review.clone());
        let board = board(&app);
        assert!(board.contains(&line), "{line} is missing: {board}");
    }
}

/// A petition needs 900 names, and one door more is no more of a petition.
#[test]
fn a_full_petition_reads_as_full_however_many_doors_we_knock_on() {
    let app = as_player(fixture(Some(page(
        None,
        book(Some(our_campaign(&[], 148_563))),
        &known(),
    ))));
    let board = board(&app);
    assert!(
        board.contains("900 of the 900 names for a petition, enough."),
        "{board}"
    );
}

/// Our doors count in one district only, so a player has to know which seat it is before filing.
#[test]
fn the_campaign_names_our_home_district_before_we_file() {
    let app = as_player(fixture(Some(page(
        None,
        book(Some(our_campaign(&[], 0))),
        &known(),
    ))));
    let board = board(&app);
    assert!(
        board.contains("Our doors count only in our home district, seat 1."),
        "{board}"
    );
}

#[test]
fn a_control_drafts_its_act_and_a_refused_one_stays_refused_in_the_comparison() {
    // The fixture's own perspective: a change of it leaves a status request in flight, and a
    // control drafts nothing while one is.
    let mut app = fixture(Some(page(
        None,
        book(Some(our_campaign(&[1], 0))),
        &known(),
    )));
    act(&mut app, CAMPAIGN);
    let canvass = OrganizerChoice::Canvass {
        site: NEIGHBOURHOOD,
    };
    act(&mut app, OrganizerAction::Choose(canvass));
    let client = app.world().resource::<OrganizerClient>();
    assert_eq!(
        client.choice(),
        canvass,
        "the control drafts the canvass: {}",
        client.message
    );
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "drafting an act closes the reading"
    );
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(workspace::reviewable(client, session, canvass));
    assert!(!workspace::reviewable(
        client,
        session,
        file(1, Road::WithoutAffiliation)
    ));
}

#[test]
fn the_campaign_is_read_at_the_live_period_and_without_a_page_its_control_hides() {
    let app = as_player(fixture(None));
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(!campaign::has_entry(client, session));
    assert_eq!(
        campaign::refusal(
            client,
            client.view.as_ref().expect("the view"),
            OrganizerChoice::Canvass {
                site: NEIGHBOURHOOD
            }
        ),
        Some(OrganizerRefusal::CampaignUnavailable)
    );
}
