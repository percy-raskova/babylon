//! The Campaign reading (ADR364; elections and government design G.3, B.9, C.1, L.3): for each
//! seat, its holder and line and our road; the counts as they stand, each opened on its rows; our
//! reach; a petition's signatures against those it needs; our hours and our fund; and the periods
//! left to the filing period, the qualifying period, the primary and the general count.
//!
//! Its controls draft the campaign's acts, as "Where to organize" drafts a contact: declare a
//! campaign with a programme, file for a seat in a party's primary or without party affiliation,
//! canvass the neighbourhood, and send the members' hours to doors or back to their workplaces.
//! Each control says when the contract would refuse it, by the refusal's name, as far as the page
//! knows; the review of a drafted act gives the contract's own answer.
//!
//! The reading reads the committed organizer view of the live period and the government page
//! beside it (`government_read`). A value neither carries is stated as not known, with what is
//! missing, and is never shown as zero (UI-07).
use super::government_read::{self, Shown};
use super::government_words::{self as words, Names};
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use babylon_persistence::national_economy::government::{CountyGovernmentPage, CyclePage};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    CountyDebtOrder, OrganizationMemberId, OrganizerBill, OrganizerCampaign, OrganizerChoice,
    OrganizerMemberHours, OrganizerProgramme, OrganizerRefusal, OrganizerReliefUnit, PartyLine,
    Road, MICHIGAN_COUNTY_FILING_FEE_MICROS, MICHIGAN_QUALIFYING_PETITION_MINIMUM,
};
use bevy::prelude::*;
use std::cmp::Ordering;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Campaign";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str = "Which road do we take for each seat, whom must we reach before its count, and what does it cost us?";

/// The one rule the count applies, as the full view states it (design B.3).
const ONE_RULE: &str = "THE RULE · Each household of a district compares what its own books would hold under each slate it knows the programme of, and under the payroll's standing slate where the county pays it. It votes for the slate worth most to it when that lead exceeds a vote's cost and its group has the hour. A household no slate reached, and the county does not pay, stays home. The count has no dice: what is shown is exact.";

/// What the roads cost and where each is decided (design B.9.6).
const ROADS: &str = "In a party's primary · 2 hours and the $100 fee (MCL 46.411), by the filing period; decided at the primary in August, against the incumbents and the payroll's standing vote.\nWithout party affiliation · 2 hours and a qualifying petition, no fee (MCL 168.590), by the qualifying period; decided at the general count in November, against the same payroll.\nA line carries no votes of its own: a household's vote follows its own books, never a label.";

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

/// The signatures a petition for `seat` holds at least and at most (design B.9.2). Households the
/// members reached at work fall one part in each district; those reached at doors sign only in
/// our home district, which the organizer's view does not name. So a seat holds at least its
/// share of the workplace reach, and at most that and every door.
pub(super) fn signatures(
    page: &CountyGovernmentPage,
    campaign: &OrganizerCampaign,
    seat: u16,
) -> (u64, u64) {
    let at_work = campaign
        .workplaces
        .iter()
        .fold(0_u64, |sum, row| sum.saturating_add(row.households));
    let seats = u16::try_from(page.body.seats.len()).unwrap_or(u16::MAX);
    let share = babylon_practice_contract::district_share(at_work, seats, seat).unwrap_or(0);
    (share, share.saturating_add(campaign.doors))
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
                && signatures(page, campaign, seat).1 < MICHIGAN_QUALIFYING_PETITION_MINIMUM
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
/// relief campaign asks for a grant that feeds a household, and a unit is a household's food for a
/// period (`county_support_unit_price`), so doubling it is a plain ask. Effort: a principled figure
/// needs the rate editor.
pub(super) const RELIEF_PLEDGE_TIMES: i128 = 2;

/// The programmes the reading offers to declare. A pay floor needs a rate, and the client has no
/// rate editor for it yet, so the programmes offered are the order when short, which takes none,
/// and, where the county's unit of relief is known, county relief at [`RELIEF_PLEDGE_TIMES`] what
/// a unit pays now.
pub(super) fn programmes(unit_price_micros: Option<i128>) -> Vec<OrganizerProgramme> {
    let none = OrganizerProgramme {
        county_pay_floor: None,
        order_when_short: None,
        private_pay_floor: None,
        county_relief: None,
    };
    let mut offered: Vec<OrganizerProgramme> = [CountyDebtOrder::Creditors, CountyDebtOrder::Force]
        .map(|order| OrganizerProgramme {
            order_when_short: Some(order),
            ..none
        })
        .into();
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
fn canvass(view: &OrganizerView) -> Option<OrganizerChoice> {
    view.agitation.map(|notice| OrganizerChoice::Canvass {
        site: notice.neighbourhood_cell,
    })
}

/// The fund, as the view discloses it.
fn fund(view: &OrganizerView) -> String {
    view.strike
        .and_then(|notice| notice.fund)
        .and_then(|fund| fund.flows)
        .map_or_else(
            || "not known: the world did not disclose our account for this period".into(),
            |flows| {
                format!(
                    "{} as period {} opens",
                    human_numbers::currency_to_cent(flows.cash_micros),
                    flows.period
                )
            },
        )
}

fn means(text: &mut String, view: &OrganizerView) {
    let _ = write!(
        text,
        "\n\nOUR MEANS\nHours · {} free for the next period · each act of the campaign takes {}; the members' door order takes none\nOur account · {}\nThe filing fee in a party's primary · {} (MCL 46.411), paid from our account when the filing resolves",
        words::counted(view.available_hours, "hour", "hours"),
        words::counted(view.contact_hours, "hour", "hours"),
        fund(view),
        human_numbers::currency_to_cent(MICHIGAN_COUNTY_FILING_FEE_MICROS)
    );
}

fn petition(text: &mut String, page: &CountyGovernmentPage) {
    if !has_parties(page) {
        return;
    }
    let _ = write!(
        text,
        "\n\nTHE PETITION · without party affiliation\nNeeds · {} signatures in the seat's district (MCL 168.544f's minimum, as the contract holds it)\nA signature is a household of the district our campaign has reached: at doors, in our home district only; at work, one part in each district.",
        human_numbers::grouped(u128::from(MICHIGAN_QUALIFYING_PETITION_MINIMUM))
    );
    let resolves = page.period.saturating_add(1);
    let Some(campaign) = standing(page, resolves) else {
        text.push_str("\nHolds · none: we have declared no campaign that stands, and a petition counts only what a campaign has reached.");
        return;
    };
    text.push_str("\nOur home district is not on the organizer's view, so each seat holds its share of our reach at work and, if it is our home district, every door as well. The review of a filing counts it exactly.");
    for seat in &page.body.seats {
        let (least, most) = signatures(page, campaign, seat.number);
        let verdict = if least >= MICHIGAN_QUALIFYING_PETITION_MINIMUM {
            "enough"
        } else if most < MICHIGAN_QUALIFYING_PETITION_MINIMUM {
            "short"
        } else {
            "enough only if it is our home district"
        };
        let _ = write!(
            text,
            "\nSeat {} · {} at work, {} with our doors · {verdict}",
            seat.number,
            human_numbers::grouped(u128::from(least)),
            human_numbers::grouped(u128::from(most))
        );
    }
}

/// The body of the reading.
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
    let mut text = format!(
        "{QUESTION}\n\nRead at period {} · {}",
        page.period,
        shown.badge()
    );
    words::cycle(&mut text, page.cycle.as_ref(), page.period);
    means(&mut text, view);
    let workplace = |workplace| super::organize_sites::workplace_name(view, workplace);
    words::book(&mut text, page.campaign.as_ref(), &workplace);
    petition(&mut text, page);
    let _ = write!(text, "\n\nTHE ROADS\n{ROADS}");
    words::election_law(&mut text, page);
    words::seats(&mut text, page, names);
    words::filings(&mut text, page, names);
    words::counts(&mut text, page, names);
    if shown == Shown::Full {
        let _ = write!(text, "\n\n{ONE_RULE}");
    }
    text.push_str(
        "\n\nEach act below drafts the act for review; nothing is sent until the review.",
    );
    text
}

/// One control: its words, with the refusal by name where the contract would refuse it, and the
/// act it drafts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Control {
    pub(super) label: String,
    pub(super) choice: Option<OrganizerChoice>,
}

impl Control {
    pub(super) fn act(
        label: String,
        choice: OrganizerChoice,
        refusal: Option<OrganizerRefusal>,
    ) -> Self {
        let label = match refusal {
            Some(refusal) => format!(
                "{label}\nREFUSED: {}",
                super::presentation::refusal(refusal)
            ),
            None => label,
        };
        Self {
            label,
            choice: Some(choice),
        }
    }

    fn line(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            choice: None,
        }
    }
}

fn declare_controls(client: &OrganizerClient, view: &OrganizerView, controls: &mut Vec<Control>) {
    controls.push(Control::line("Declare a campaign, pledging a programme"));
    for programme in programmes(unit_price(client)) {
        let choice = OrganizerChoice::DeclareCampaign { programme };
        let bills = programme
            .bills()
            .into_iter()
            .map(words::bill_words)
            .collect::<Vec<_>>()
            .join("; ");
        controls.push(Control::act(
            format!("Declare · {bills} · {} hours", view.contact_hours),
            choice,
            refusal(client, view, choice),
        ));
    }
}

fn road_label(road: Road, page: &CountyGovernmentPage, campaign: &OrganizerCampaign) -> String {
    let parties = has_parties(page);
    let closes = page
        .cycle
        .as_ref()
        .filter(|cycle| cycle.election_year == campaign.election_year)
        .map_or_else(String::new, |cycle| {
            format!(" · closes period {}", closes(cycle, road, parties))
        });
    let cost = if road == Road::WithoutAffiliation && parties {
        format!(
            "a petition of {}",
            human_numbers::grouped(u128::from(MICHIGAN_QUALIFYING_PETITION_MINIMUM))
        )
    } else {
        human_numbers::currency_to_cent(MICHIGAN_COUNTY_FILING_FEE_MICROS)
    };
    format!("{} · {cost}{closes}", words::road_words(road))
}

fn file_controls(
    client: &OrganizerClient,
    view: &OrganizerView,
    page: &CountyGovernmentPage,
    controls: &mut Vec<Control>,
) {
    let resolves = view.period.saturating_add(1);
    let Some(campaign) = standing(page, resolves) else {
        controls.push(Control::line(format!(
            "File for a seat · {}",
            super::presentation::refusal(OrganizerRefusal::NoCampaign)
        )));
        return;
    };
    let Some(member) = members(view).first().copied() else {
        controls.push(Control::line(format!(
            "File for a seat · {} The organizer's view names none of our members.",
            super::presentation::refusal(OrganizerRefusal::NoMemberToName)
        )));
        return;
    };
    let roads: Vec<Road> = if has_parties(page) {
        PartyLine::ALL
            .into_iter()
            .map(Road::Primary)
            .chain([Road::WithoutAffiliation])
            .collect()
    } else {
        vec![Road::WithoutAffiliation]
    };
    controls.push(Control::line(format!(
        "File for a seat, naming {}",
        super::meeting::member_words(member)
    )));
    for seat in &page.body.seats {
        controls.push(Control::line(format!(
            "Seat {} · held by {} on {}",
            seat.number,
            Names::of(page, Some(view.actor_id), None).organization(seat.organization),
            words::line_words(seat.line)
        )));
        for road in &roads {
            let choice = OrganizerChoice::FileCandidacy {
                seat: seat.number,
                member,
                road: *road,
            };
            controls.push(Control::act(
                format!(
                    "File · seat {} · {} · {} hours",
                    seat.number,
                    road_label(*road, page, campaign),
                    view.contact_hours
                ),
                choice,
                refusal(client, view, choice),
            ));
        }
    }
}

fn reach_controls(client: &OrganizerClient, view: &OrganizerView, controls: &mut Vec<Control>) {
    match canvass(view) {
        Some(choice) => controls.push(Control::act(
            format!("Canvass the neighbourhood · {} hours", view.contact_hours),
            choice,
            refusal(client, view, choice),
        )),
        None => controls.push(Control::line(
            "Canvass · not offered: this campaign has no neighbourhood hex to knock in.",
        )),
    }
    let standing_order = client
        .government
        .as_ref()
        .and_then(|page| standing(page, view.period.saturating_add(1)))
        .map(|campaign| campaign.members_to);
    for (to, words) in [
        (
            OrganizerMemberHours::Doors,
            "Send the members' hours to doors",
        ),
        (
            OrganizerMemberHours::Workplaces,
            "Send the members' hours back to their workplaces",
        ),
    ] {
        let choice = OrganizerChoice::SendMembers { to };
        let label = if standing_order == Some(to) {
            format!("{words} · the order that stands")
        } else {
            format!("{words} · a standing order, no hours")
        };
        controls.push(Control::act(label, choice, refusal(client, view, choice)));
    }
}

/// The reading's controls, in order: declare, file for each seat on each road, canvass, and the
/// members' order. Empty without the live view and a page.
pub(super) fn controls(client: &OrganizerClient, session: &ObserverSession) -> Vec<Control> {
    let (Some(view), Some(page)) = (
        super::strike_fund::live_view(client, session),
        client.government.as_ref(),
    ) else {
        return Vec::new();
    };
    let mut controls = Vec::new();
    declare_controls(client, view, &mut controls);
    file_controls(client, view, page, &mut controls);
    reach_controls(client, view, &mut controls);
    controls
}

/// The panel that holds the reading's controls.
#[derive(Component, Default)]
pub(super) struct CampaignRows {
    shown: Option<Vec<Control>>,
}

/// The panel of controls, empty until a view and a page are held.
pub(super) fn spawn_rows(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Campaign),
        CampaignRows::default(),
    ));
}

/// Spawns `controls` under `panel`: a line of words for each line, a button for each act.
pub(super) fn spawn_controls(commands: &mut Commands, panel: Entity, controls: Vec<Control>) {
    commands
        .entity(panel)
        .despawn_related::<Children>()
        .with_children(|panel| {
            for control in controls {
                match control.choice {
                    Some(choice) => {
                        ui::button(panel, &control.label, OrganizerAction::Choose(choice));
                    }
                    None => {
                        panel.spawn(ui::text(control.label, 15.0, theme::PAPER));
                    }
                }
            }
        });
}

/// Rebuilds the controls when what they would say changes. Drafting an act changes the draft and
/// not the page, so it rebuilds nothing and the pressed control keeps focus.
pub(super) fn sync_rows(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut panels: Query<(Entity, &mut CampaignRows)>,
    mut commands: Commands,
) {
    let shown = controls(&client, &session);
    for (panel, mut rows) in &mut panels {
        if rows.shown.as_ref() == Some(&shown) {
            continue;
        }
        rows.shown = Some(shown.clone());
        spawn_controls(&mut commands, panel, shown.clone());
    }
}

/// Registers the controls' rebuild.
pub(super) fn install(app: &mut App) {
    app.add_systems(Update, sync_rows.in_set(ObserverSet::Paint));
}

/// The acts the reading's controls hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_acts(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<CampaignRows>>()
        .iter(world)
        .collect();
    let mut acts = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(ActionButton(OrganizerAction::Choose(choice))) =
            world.get::<ActionButton>(entity)
        {
            acts.push(*choice);
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    acts
}

/// The bills of our programme, which a seat may move.
pub(super) fn programme_bills(page: &CountyGovernmentPage) -> Vec<OrganizerBill> {
    page.campaign
        .as_ref()
        .and_then(|book| book.campaign.as_ref())
        .map_or_else(Vec::new, |campaign| campaign.programme.bills())
}
