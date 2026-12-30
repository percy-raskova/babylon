//! The Campaign reading (ADR364; elections and government design G.3, B.9, C.1, L.3): for each
//! seat, its holder and line and our road; the counts as they stand, each opened on its rows; our
//! reach; a petition's signatures against those it needs; our hours and our fund; and the periods
//! left to the filing period, the qualifying period, the primary and the general count.
//!
//! Its cards (`campaign_cards`) show most of this and draft the campaign's acts, as "Where to
//! organize" drafts a contact: declare a campaign with a programme, file for a seat in a party's
//! primary or without party affiliation, canvass the neighbourhood, and send the members' hours to
//! doors or back to their workplaces. An act the contract would refuse, as far as the page knows,
//! has no button, and its card says why; the review of a drafted act gives the contract's own
//! answer.
//!
//! The reading reads the committed organizer view of the live period and the government page
//! beside it (`government_read`). A value neither carries is stated as not known, with what is
//! missing, and is never shown as zero (UI-07).
use super::government_read::{self, Shown};
use super::government_words::{self as words, Names};
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::national_economy::government::{CountyGovernmentPage, CyclePage};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    CountyDebtOrder, OrganizationMemberId, OrganizerBill, OrganizerCampaign, OrganizerChoice,
    OrganizerProgramme, OrganizerRefusal, OrganizerReliefUnit, Road, StreetPolicing,
    MICHIGAN_QUALIFYING_PETITION_MINIMUM,
};
use std::cmp::Ordering;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Campaign";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str = "Which road do we take for each seat, whom must we reach before its count, and what does it cost us?";

/// The one rule the count applies, as the full view states it (design B.3).
const ONE_RULE: &str = "THE RULE · Each household of a district compares what its own books would hold under each slate it knows the programme of, and under the payroll's standing slate where the county pays it. It votes for the slate worth most to it when that lead exceeds a vote's cost and its group has the hour. A household no slate reached, and the county does not pay, stays home. The count has no dice: what is shown is exact.";

/// Whether the board offers the reading: the live view, and a government page beside it.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    super::strike_fund::live_view(client, session).is_some() && client.government.is_some()
}

/// Whether `choice` is one of the acts this reading drafts.
const fn drafts(choice: OrganizerChoice) -> bool {
    matches!(
        choice,
        OrganizerChoice::DeclareCampaign { .. }
            | OrganizerChoice::FileCandidacy { .. }
            | OrganizerChoice::Canvass { .. }
            | OrganizerChoice::SendMembers { .. }
    )
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the
/// board's control that opens it, and, while it is open, the acts it drafts.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Campaign) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(choice)
            if drafts(choice)
                && !super::land::drafts(choice)
                && open == OrganizerInspector::Campaign =>
        {
            Some(has_entry(client, session))
        }
        _ => None,
    }
}

/// Whether the county's body is elected on party lines: a seat holds a line.
pub(super) fn has_parties(page: &CountyGovernmentPage) -> bool {
    page.body.seats.iter().any(|seat| seat.line.is_some())
}

/// The campaign that stands when an act drafted now resolves, in `resolves`: declared, and its
/// count not yet taken.
pub(super) fn standing(page: &CountyGovernmentPage, resolves: u64) -> Option<&OrganizerCampaign> {
    let campaign = page.campaign.as_ref()?.campaign.as_ref()?;
    let cycle = page.cycle.as_ref()?;
    match campaign.election_year.cmp(&cycle.election_year) {
        Ordering::Equal => (resolves <= cycle.count).then_some(campaign),
        Ordering::Greater => Some(campaign),
        Ordering::Less => None,
    }
}

/// The last period a filing on `road` resolves in: the filing period for a party's primary, and
/// the qualifying period without affiliation where the body has parties.
pub(super) const fn closes(cycle: &CyclePage, road: Road, parties: bool) -> u64 {
    match (road, parties) {
        (Road::WithoutAffiliation, true) => cycle.qualifying_closes,
        _ => cycle.filing_closes,
    }
}

/// The signatures a petition for `seat` holds, as the contract counts them (design B.9.2): the seat's share of the
/// households the members reached at work, and, in our home district, every door.
pub(super) fn signatures(
    page: &CountyGovernmentPage,
    campaign: &OrganizerCampaign,
    seat: u16,
) -> u64 {
    let at_work = campaign
        .workplaces
        .iter()
        .fold(0_u64, |sum, row| sum.saturating_add(row.households));
    let seats = u16::try_from(page.body.seats.len()).unwrap_or(u16::MAX);
    let share = babylon_practice_contract::district_share(at_work, seats, seat).unwrap_or(0);
    if page.home_seat == Some(seat) {
        share.saturating_add(campaign.doors)
    } else {
        share
    }
}

/// The households of our home district, where the client holds the county's review: the district's part of the county's
/// public total, as the count draws it.
pub(super) fn home_households(
    client: &OrganizerClient,
    page: &CountyGovernmentPage,
) -> Option<u64> {
    let county = client.county_review.as_ref()?;
    let households = county
        .bands
        .iter()
        .fold(0_u64, |sum, band| sum.saturating_add(band.households));
    let seats = u16::try_from(page.body.seats.len()).ok()?;
    babylon_practice_contract::district_share(households, seats, page.home_seat?).ok()
}

/// Why the contract would refuse an act of the campaign resolving next period, as far as the page
/// and the view know; `None` for every other practice, and where the page holds nothing to judge
/// by. A refusal the page cannot judge, such as a member the roster does not hold, is the
/// review's to give.
pub(super) fn refusal(
    client: &OrganizerClient,
    view: &OrganizerView,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    if !drafts(choice) && !matches!(choice, OrganizerChoice::MoveBill { .. }) {
        return None;
    }
    if let Some(admitted) = super::land::admits(view, choice) {
        return admitted.err();
    }
    let Some(page) = client.government.as_ref() else {
        return Some(OrganizerRefusal::CampaignUnavailable);
    };
    let resolves = view.period.saturating_add(1);
    let campaign = standing(page, resolves);
    match choice {
        OrganizerChoice::DeclareCampaign { programme } => {
            if !programme.is_valid() {
                Some(OrganizerRefusal::InvalidCommand)
            } else if campaign.is_some() {
                Some(OrganizerRefusal::CampaignStanding)
            } else {
                None
            }
        }
        OrganizerChoice::MoveBill { bill } => {
            if !bill.is_valid() {
                Some(OrganizerRefusal::InvalidCommand)
            } else if page
                .campaign
                .as_ref()
                .is_none_or(|book| book.seats.is_empty())
            {
                Some(OrganizerRefusal::NoSeat)
            } else {
                None
            }
        }
        _ => {
            let Some(campaign) = campaign else {
                return Some(OrganizerRefusal::NoCampaign);
            };
            act_refusal(page, view, campaign, choice, resolves)
        }
    }
}

fn act_refusal(
    page: &CountyGovernmentPage,
    view: &OrganizerView,
    campaign: &OrganizerCampaign,
    choice: OrganizerChoice,
    resolves: u64,
) -> Option<OrganizerRefusal> {
    let parties = has_parties(page);
    match choice {
        OrganizerChoice::FileCandidacy { seat, road, .. } => {
            let seats = page.body.seats.len();
            let road_held = matches!(road, Road::WithoutAffiliation) || parties;
            if seat == 0 || usize::from(seat) > seats || !road_held {
                return Some(OrganizerRefusal::InvalidCommand);
            }
            let cycle = page
                .cycle
                .as_ref()
                .filter(|cycle| cycle.election_year == campaign.election_year);
            if cycle.is_some_and(|cycle| resolves > closes(cycle, road, parties)) {
                Some(OrganizerRefusal::PastFilingPeriod)
            } else if campaign.candidacies.iter().any(|row| row.seat == seat) {
                Some(OrganizerRefusal::CandidacyStands)
            } else if parties
                && road == Road::WithoutAffiliation
                && signatures(page, campaign, seat) < MICHIGAN_QUALIFYING_PETITION_MINIMUM
            {
                Some(OrganizerRefusal::PetitionShort)
            } else {
                None
            }
        }
        OrganizerChoice::Canvass { site } => {
            let cell = view.agitation.map(|notice| notice.neighbourhood_cell);
            (cell != Some(site)).then_some(OrganizerRefusal::InvalidCommand)
        }
        _ => None,
    }
}

/// The members the view names, in member order, those held by a force last: the ones a filing
/// can name as far as the client knows the roster.
pub(super) fn members(view: &OrganizerView) -> Vec<OrganizationMemberId> {
    let Some(notice) = &view.meeting else {
        return Vec::new();
    };
    let held: Vec<OrganizationMemberId> = notice
        .detentions
        .iter()
        .filter(|taken| taken.held)
        .map(|taken| taken.member)
        .collect();
    let mut named: Vec<OrganizationMemberId> = notice
        .slices
        .iter()
        .map(|slice| slice.member)
        .chain(notice.items.iter().map(|item| item.member))
        .chain(notice.slides.iter().map(|slides| slides.member))
        .chain(notice.detentions.iter().map(|taken| taken.member))
        .collect();
    named.sort_by_key(|member| (held.contains(member), member.to_bytes()));
    named.dedup();
    named
}

/// How many times what a unit of relief pays now the reading's relief programme pledges.
///
/// Designed, under Amendment AO, for the reading's menu only: the engine reads whatever price a
/// programme pledges. Gameplay: the client has no rate editor yet, and a programme that changes no
/// household's books cannot win a seat (the Director's ruling of 19 December 2026 is that a county
/// race is winnable through county relief), so the menu offers one relief pledge. Realism: a
/// relief campaign asks for a grant that feeds people, and a unit is one person's food for a
/// period (`county_support_unit_price`), so doubling it is a plain ask. Effort: a principled figure
/// needs the rate editor.
pub(super) const RELIEF_PLEDGE_TIMES: i128 = 2;

/// The programmes the reading offers to declare. A pay floor needs a rate, and the client has no
/// rate editor for it yet, so the programmes offered are the order when short and how the police go
/// after the street, which take none, and, where the county's unit of relief is known, county relief at [`RELIEF_PLEDGE_TIMES`] what
/// a unit pays now.
pub(super) fn programmes(unit_price_micros: Option<i128>) -> Vec<OrganizerProgramme> {
    let none = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        street_policing: None,
        county_relief: None,
    };
    let mut offered: Vec<OrganizerProgramme> = [CountyDebtOrder::Creditors, CountyDebtOrder::Force]
        .map(|order| OrganizerProgramme {
            order_when_short: Some(order),
            ..none
        })
        .into();
    offered.extend(
        [StreetPolicing::ReportedThefts, StreetPolicing::NoJail].map(|policy| OrganizerProgramme {
            street_policing: Some(policy),
            ..none
        }),
    );
    if let Some(unit_micros) = unit_price_micros
        .filter(|price| *price > 0)
        .and_then(|price| price.checked_mul(RELIEF_PLEDGE_TIMES))
    {
        offered.push(OrganizerProgramme {
            county_relief: Some(OrganizerReliefUnit { unit_micros }),
            ..none
        });
    }
    offered
}

/// What a unit of the county's relief pays now, where the client holds the county's review.
pub(super) fn unit_price(client: &OrganizerClient) -> Option<i128> {
    client
        .county_review
        .as_ref()
        .map(|county| county.unit_price_micros)
}

/// The canvass the view can draft: at the neighbourhood's hex.
pub(super) fn canvass(view: &OrganizerView) -> Option<OrganizerChoice> {
    view.agitation.map(|notice| OrganizerChoice::Canvass {
        site: notice.neighbourhood_cell,
    })
}

/// What our account holds, in a sentence, as the view discloses it.
pub(super) fn fund(view: &OrganizerView) -> String {
    view.strike
        .and_then(|notice| notice.fund)
        .and_then(|fund| fund.flows)
        .map_or_else(
            || "We don't know yet what our account holds this period.".into(),
            |flows| {
                format!(
                    "Our account holds {} as period {} opens.",
                    human_numbers::money(flows.cash_micros),
                    flows.period
                )
            },
        )
}

/// The households our members reached at each workplace, where the campaign stands.
fn at_work(text: &mut String, view: &OrganizerView, page: &CountyGovernmentPage) {
    let Some(campaign) = standing(page, page.period.saturating_add(1)) else {
        return;
    };
    if campaign.workplaces.is_empty() {
        return;
    }
    text.push_str("\n\nREACHED AT WORK");
    for reach in &campaign.workplaces {
        let _ = write!(
            text,
            "\n{} · {}",
            super::organize_sites::workplace_name(view, reach.workplace),
            words::counted(reach.households, "household", "households")
        );
    }
}

/// The reading under the cards: what the page holds of the Commission, the filings, the counts and the law.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let Some(view) = super::strike_fund::live_view(client, session) else {
        return "The campaign is read at the live period. Return Live to read it.".into();
    };
    let (page, shown) = match government_read::page(client, session, view_shown, god_mode) {
        Ok(found) => found,
        Err(words) => return words,
    };
    let names = Names::of(page, Some(view.actor_id), client.county_review.as_ref());
    let mut text = format!("Read at period {} · {}", page.period, shown.badge());
    at_work(&mut text, view, page);
    words::seats(&mut text, page, names);
    words::filings(&mut text, page, names);
    words::counts(&mut text, page, names);
    words::election_law(&mut text, page);
    if shown == Shown::Full {
        let _ = write!(text, "\n\n{ONE_RULE}");
    }
    text
}

/// The bills of our programme, which a seat may move.
pub(super) fn programme_bills(page: &CountyGovernmentPage) -> Vec<OrganizerBill> {
    page.campaign
        .as_ref()
        .and_then(|book| book.campaign.as_ref())
        .map_or_else(Vec::new, |campaign| campaign.programme.bills())
}
