//! The campaign as cards: one sentence that says where we stand, a clipping for each date of the cycle, a bill for
//! each programme we could pledge or for the one we did, the doors and our members' hours, and a card for each seat of
//! the Commission with the roads still open to us under it. A road the contract would refuse has no button, and the
//! card says why. The rules stand in boxes over their headings.

use super::campaign::{self, QUESTION};
use super::government_words::{self as words, Names};
use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{presentation, strike_fund, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, SheetLight, Theme};
use babylon_persistence::national_economy::government::{CountyGovernmentPage, CyclePage};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    CountyDebtOrder, OrganizationMemberId, OrganizerBill, OrganizerCampaign, OrganizerChoice,
    OrganizerMemberHours, OrganizerRefusal, PartyLine, Road, MICHIGAN_COUNTY_FILING_FEE_MICROS,
    MICHIGAN_QUALIFYING_PETITION_MINIMUM,
};
use bevy::prelude::*;

/// The width of a date's clipping: the cycle's five stand in a row.
const DATE_WIDTH: f32 = 178.0;

const RULE: &str = "campaign/rule/";

/// The rules of the race, each in a box over its heading (design B.9.6; ADR364).
const RULES: &Rules = &[
    (
        "The roads",
        &[
            "In a party's primary: a fee (MCL 46.411), by the day filing closes. The primary decides it in August, against the incumbents and the payroll's standing vote.",
            "Without a party: a petition and no fee (MCL 168.590), by the day petitions close. The general election decides it in November, against the same payroll.",
        ],
    ),
    (
        "The petition",
        &[
            "It takes names from the seat's district (MCL 168.544f's minimum, as the contract holds it).",
            "A name is a household of the district our campaign has reached: at doors, in our home district only; at work, one part in each district.",
            "Our home district is the one our neighborhood votes in. Its seat says so.",
        ],
    ),
    (
        "How people vote",
        &[
            "A line carries no votes of its own: a household's vote follows its own books, never a label.",
            "The county's own staff and the households on its relief vote for the incumbents when no campaign reaches them.",
        ],
    ),
    (
        "What a campaign opens",
        &[
            "Declaring one pledges a programme. It opens filing, the canvass and our members' order to go to doors.",
            "The order to our members takes none of our organizer's hours.",
        ],
    ),
];

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    cost: String,
    dates: Vec<Sheet>,
    pledges: String,
    work: Vec<Sheet>,
    filing: String,
    seats: Vec<Sheet>,
}

/// The lines of the box over `heading`.
#[cfg(test)]
pub(super) fn rule(heading: &str) -> Option<&'static [&'static str]> {
    RULES
        .iter()
        .find(|(name, _)| *name == heading)
        .map(|(_, lines)| *lines)
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![
            self.lead.clone(),
            self.cost.clone(),
            self.pledges.clone(),
            self.filing.clone(),
        ];
        words.extend(
            [&self.dates, &self.work, &self.seats]
                .into_iter()
                .flatten()
                .map(Sheet::words),
        );
        words.join("\n")
    }
}

/// What the board reads: the live view, the page beside it, and the campaign that stands when an act drafted now
/// resolves.
struct Race<'a> {
    client: &'a OrganizerClient,
    view: &'a OrganizerView,
    page: &'a CountyGovernmentPage,
    campaign: Option<&'a OrganizerCampaign>,
}

/// A sentence from words that carry no capital and no full stop.
pub(super) fn sentence(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        format!("{}{}.", first.to_uppercase(), letters.as_str())
    })
}

impl Race<'_> {
    fn refusal(&self, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
        campaign::refusal(self.client, self.view, choice)
    }

    /// The campaign in one sentence: whether we run, for which seats, and what is counted next.
    fn lead(&self) -> String {
        let Some(cycle) = self.page.cycle.as_ref() else {
            return "The game holds no election after this period.".into();
        };
        let Some(campaign) = self.campaign else {
            return format!(
                "We've declared no campaign for {}. Pledge a programme, and we can file for a seat.",
                cycle.election_year
            );
        };
        let year = campaign.election_year;
        let seats: Vec<u16> = campaign.candidacies.iter().map(|row| row.seat).collect();
        if seats.is_empty() {
            return format!("We're running in {year}, and we've filed for no seat yet.");
        }
        let in_a_primary = campaign
            .candidacies
            .iter()
            .any(|row| matches!(row.road, Road::Primary(_)));
        let next = if in_a_primary && self.page.period <= cycle.primary {
            format!("The primary is counted in period {}.", cycle.primary)
        } else {
            format!("The election is counted in period {}.", cycle.count)
        };
        format!(
            "We filed for {} in {year}. {next}",
            words::seat_numbers(&seats).to_lowercase()
        )
    }

    /// What an act takes and what we have for it.
    fn cost(&self) -> String {
        let fund = campaign::fund(self.view);
        let held = self
            .page
            .campaign
            .as_ref()
            .filter(|book| !book.seats.is_empty())
            .map_or_else(
                || "We hold no seat.".into(),
                |book| {
                    format!(
                        "We hold {}.",
                        words::seat_numbers(&book.seats).to_lowercase()
                    )
                },
            );
        format!(
            "Each act takes {}, and our organizer has {} free. {fund} {held}",
            words::counted(self.view.contact_hours, "hour", "hours"),
            human_numbers::grouped(u128::from(self.view.available_hours)),
        )
    }

    /// What we pledge: each programme on offer, or the one that stands.
    fn programmes(&self) -> Vec<Sheet> {
        if let Some(campaign) = self.campaign {
            let mut lines: Vec<_> = campaign
                .programme
                .bills()
                .into_iter()
                .flat_map(pledge)
                .collect();
            lines.push((
                Glyph::Flag,
                format!(
                    "Declared in period {} for the election of {}.",
                    campaign.declared_period, campaign.election_year
                ),
            ));
            return vec![Sheet {
                ink: Ink::Red,
                lines,
                ..Sheet::named(CardStock::Bill, "Our programme")
            }];
        }
        campaign::programmes(campaign::unit_price(self.client))
            .into_iter()
            .map(|programme| {
                let bills = programme.bills();
                let mut sheet = Sheet::named(
                    CardStock::Bill,
                    bills.first().copied().map_or("A programme", title),
                );
                sheet.lines = bills.into_iter().flat_map(pledge).collect();
                self.offer(
                    &mut sheet,
                    "Declare on this",
                    OrganizerChoice::DeclareCampaign { programme },
                );
                sheet
            })
            .collect()
    }

    /// Puts the act under the card, or on the card why it would be refused.
    fn offer(&self, sheet: &mut Sheet, label: &str, choice: OrganizerChoice) {
        match self.refusal(choice) {
            None => sheet
                .acts
                .push((label.into(), OrganizerAction::Choose(choice))),
            Some(refusal) => {
                let why = (Glyph::Lock, presentation::refusal(refusal).into());
                if !sheet.lines.contains(&why) {
                    sheet.lines.push(why);
                }
            }
        }
    }

    fn doors(&self) -> Sheet {
        let mut sheet = Sheet::named(CardStock::Ticket, "Knock on doors");
        if let Some(campaign) = self.campaign {
            let reached = campaign::home_households(self.client, self.page).map_or_else(
                || {
                    format!(
                        "{} reached at doors in our home district.",
                        words::counted(campaign.doors, "household", "households")
                    )
                },
                |district| home_doors(campaign.doors, district),
            );
            sheet.lines.push((Glyph::House, reached));
        }
        match campaign::canvass(self.view) {
            Some(choice) => self.offer(&mut sheet, "Canvass the neighborhood", choice),
            None => sheet.lines.push((
                Glyph::Lock,
                "This campaign has no neighborhood to knock in.".into(),
            )),
        }
        sheet
    }

    fn members(&self) -> Sheet {
        let mut sheet = Sheet::named(CardStock::Ticket, "Our members' hours");
        let at_prison = self
            .view
            .prison_work
            .as_ref()
            .and_then(|notice| Some(super::prisons::name(Some(notice), notice.work?.prison)));
        let on_land = self.view.common_land.is_some_and(|land| land.ordered);
        let at_strike = self.view.strike_help.as_ref().and_then(|help| help.sent_to);
        let care = self.view.care;
        // An order to a prison, to common land, to a care program or to a strike stands over the campaign's own.
        let go = if on_land {
            Some(OrganizerMemberHours::CommonLand)
        } else if care.is_some_and(|care| care.ordered) {
            Some(OrganizerMemberHours::Care)
        } else if let Some(place) = at_strike {
            Some(OrganizerMemberHours::Strike(place))
        } else {
            self.campaign.map(|campaign| campaign.members_to)
        };
        let (now, other, label) = match go {
            Some(OrganizerMemberHours::Doors) => (
                Some("They go to doors in our home district."),
                OrganizerMemberHours::Workplaces,
                "Send them back to work",
            ),
            Some(OrganizerMemberHours::Workplaces) => (
                Some("They go to the people they work beside."),
                OrganizerMemberHours::Doors,
                "Send them to doors",
            ),
            Some(OrganizerMemberHours::CommonLand) => (
                Some("They tend common land."),
                OrganizerMemberHours::Workplaces,
                "Send them back to work",
            ),
            Some(OrganizerMemberHours::Care) => (
                Some("They look after people who go without care."),
                OrganizerMemberHours::Workplaces,
                "Send them back to work",
            ),
            Some(OrganizerMemberHours::Strike(_)) => (
                Some("They give their hours to the strike at another workplace."),
                OrganizerMemberHours::Workplaces,
                "Send them back to work",
            ),
            None => (None, OrganizerMemberHours::Doors, "Send them to doors"),
        };
        let held = at_prison
            .as_ref()
            .map(|place| format!("They work with the people held at {place}, or their families."));
        if let Some(now) = held.or_else(|| now.map(Into::into)) {
            sheet.lines.push((Glyph::Escort, now));
        }
        if let Some(campaign) = self.campaign {
            let at_work = campaign
                .workplaces
                .iter()
                .fold(0_u64, |sum, row| sum.saturating_add(row.households));
            sheet.lines.push((
                Glyph::Factory,
                format!(
                    "{} reached at work.",
                    words::counted(at_work, "household", "households")
                ),
            ));
        }
        if at_prison.is_some() {
            sheet.acts.push((
                "Bring them back".into(),
                OrganizerAction::Choose(OrganizerChoice::SendToPrison { work: None }),
            ));
        } else {
            let send = OrganizerChoice::SendMembers { to: other };
            self.offer(&mut sheet, label, send);
            if care.is_some_and(|care| !care.ordered) {
                let to = OrganizerMemberHours::Care;
                let send = OrganizerChoice::SendMembers { to };
                self.offer(&mut sheet, "Send them to look after people", send);
            }
        }
        sheet
    }

    /// The roads the body's law leaves open to a filing.
    fn roads(&self) -> Vec<Road> {
        if campaign::has_parties(self.page) {
            PartyLine::ALL
                .into_iter()
                .map(Road::Primary)
                .chain([Road::WithoutAffiliation])
                .collect()
        } else {
            vec![Road::WithoutAffiliation]
        }
    }

    /// What a filing takes, said once over the seats.
    fn filing(&self, member: Option<OrganizationMemberId>) -> String {
        if self.campaign.is_none() {
            return "Filing opens once we've declared a campaign.".into();
        }
        let Some(member) = member else {
            return format!(
                "{} This page names none of our members.",
                presentation::refusal(OrganizerRefusal::NoMemberToName)
            );
        };
        let name = member.party_name();
        let fee = human_numbers::money(MICHIGAN_COUNTY_FILING_FEE_MICROS);
        let takes = if campaign::has_parties(self.page) {
            format!(
                "To file for a seat, we name {name}. A party's primary costs {fee}. Without a party, it takes a petition of {} names.",
                human_numbers::grouped(u128::from(MICHIGAN_QUALIFYING_PETITION_MINIMUM))
            )
        } else {
            format!("To file for a seat, we name {name}. It costs {fee}.")
        };
        self.page.home_seat.map_or(takes.clone(), |home| {
            format!("Our doors count only in our home district, seat {home}.\n{takes}")
        })
    }

    fn seat(
        &self,
        number: u16,
        held: String,
        (roads, member): (&[Road], Option<OrganizationMemberId>),
    ) -> Sheet {
        let mut sheet = Sheet::named(CardStock::Index, format!("Seat {number}"));
        sheet.lines.push((Glyph::People, held));
        if self.page.home_seat == Some(number) {
            sheet.lines.push((
                Glyph::House,
                "Our home district: every door we knock on is here.".into(),
            ));
        }
        let Some(campaign) = self.campaign else {
            return sheet;
        };
        if let Some(ours) = campaign.candidacies.iter().find(|row| row.seat == number) {
            sheet.stock = CardStock::Bill;
            sheet.ink = Ink::Red;
            sheet.lines.push((
                Glyph::BallotBox,
                format!(
                    "We filed {}, {}.",
                    ours.member.party_name(),
                    words::road_words(ours.road)
                ),
            ));
            return sheet;
        }
        if campaign::has_parties(self.page) {
            sheet.lines.push((
                Glyph::Scroll,
                petition(campaign::signatures(self.page, campaign, number)),
            ));
        }
        let Some(member) = member else {
            return sheet;
        };
        for &road in roads {
            let choice = OrganizerChoice::FileCandidacy {
                seat: number,
                member,
                road,
            };
            // The petition's own line says that it is short.
            if self.refusal(choice) != Some(OrganizerRefusal::PetitionShort) {
                self.offer(&mut sheet, road_label(road), choice);
            }
        }
        sheet
    }

    fn seats(&self, member: Option<OrganizationMemberId>) -> Vec<Sheet> {
        let names = Names::of(self.page, Some(self.view.actor_id), None);
        let roads = self.roads();
        self.page
            .body
            .seats
            .iter()
            .map(|seat| {
                let held = format!(
                    "Held by {} on {}.",
                    names.organization(seat.organization),
                    words::line_words(seat.line)
                );
                self.seat(seat.number, held, (&roads, member))
            })
            .collect()
    }
}

/// What the bill would do, and whose votes it wins where the pledge alone doesn't tell.
fn pledge(bill: OrganizerBill) -> Vec<(Glyph, String)> {
    let mut lines = vec![(Glyph::Scroll, sentence(&words::bill_words(bill)))];
    if matches!(bill, OrganizerBill::CountyRelief(_)) {
        lines.push((
            Glyph::People,
            "It wins the households on county relief that we reach. The county's own staff gain nothing by it, and those we reach stay home.".into(),
        ));
    }
    lines
}

/// What a programme is about, for the head of its card.
const fn title(bill: OrganizerBill) -> &'static str {
    match bill {
        OrganizerBill::CountyPayFloor(_) => "Pay at the county",
        OrganizerBill::OrderWhenShort(CountyDebtOrder::Creditors) => "Creditors paid first",
        OrganizerBill::OrderWhenShort(CountyDebtOrder::Force) => "City PD paid first",
        OrganizerBill::PrivatePayFloor(_) => "Pay in the county",
        OrganizerBill::CountyRelief(_) => "County relief",
        OrganizerBill::StreetPolicing(_) => "Police and the street",
    }
}

const fn road_label(road: Road) -> &'static str {
    match road {
        Road::Primary(PartyLine::LargerParty) => "Larger party",
        Road::Primary(PartyLine::SmallerParty) => "Smaller party",
        Road::WithoutAffiliation => "No party",
    }
}

/// The doors knocked against the homes there are: the count reaches no household twice.
fn home_doors(doors: u64, district: u64) -> String {
    let homes = human_numbers::grouped(u128::from(district));
    if doors < district {
        let doors = human_numbers::grouped(u128::from(doors));
        format!("{doors} of the {homes} households in our home district reached at doors.")
    } else {
        format!(
            "All {homes} households in our home district reached at doors. More doors win no more votes."
        )
    }
}

/// The names a petition holds against those it needs, and no more than it needs.
fn petition(names: u64) -> String {
    let needs = MICHIGAN_QUALIFYING_PETITION_MINIMUM;
    let number = |count| human_numbers::grouped(u128::from(count));
    format!(
        "{} of the {} names for a petition, {}.",
        number(names.min(needs)),
        number(needs),
        if names >= needs { "enough" } else { "too few" }
    )
}

/// A clipping for each date of the cycle, with the periods left to it.
fn dates(cycle: &CyclePage, period: u64) -> Vec<Sheet> {
    [
        ("Filing closes", cycle.filing_closes, None),
        ("Petitions close", cycle.qualifying_closes, None),
        ("Primary", cycle.primary, Some(cycle.nominees_news)),
        ("Election", cycle.count, Some(cycle.count_news)),
        ("Seats taken", cycle.seated, None),
    ]
    .into_iter()
    .map(|(name, at, news)| {
        let mut sheet = Sheet::named(CardStock::Clipping, name);
        sheet.lines.push((
            Glyph::Hourglass,
            format!("Period {at}: {}.", words::left(period, at)),
        ));
        if let Some(news) = news {
            sheet
                .lines
                .push((Glyph::Newspaper, format!("In the news in period {news}.")));
        }
        if at < period {
            sheet.light = SheetLight::Shaded;
        }
        sheet
    })
    .collect()
}

/// What the board shows of the live period, or `None` without the live view and a page.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let page = client.government.as_ref()?;
    let race = Race {
        client,
        view,
        page,
        campaign: campaign::standing(page, view.period.saturating_add(1)),
    };
    let member = campaign::members(view).first().copied();
    let mut work = race.programmes();
    work.push(race.doors());
    work.push(race.members());
    Some(Shown {
        lead: race.lead(),
        cost: race.cost(),
        dates: page
            .cycle
            .as_ref()
            .map_or_else(Vec::new, |cycle| dates(cycle, page.period)),
        pledges: if race.campaign.is_some() {
            "What we pledge, and whom we reach".into()
        } else {
            "Pledge a programme".into()
        },
        work,
        filing: race.filing(member),
        seats: race.seats(member),
    })
}

/// The board, laid again when what it shows changes. Drafting an act changes the draft and not the page, so it lays
/// nothing again and the pressed control keeps focus.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty board above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Campaign),
        Head::default(),
    ));
}

fn lay(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if heads.is_empty() || !(client.is_changed() || session.is_changed()) {
        return;
    }
    let shown = shown(&client, &session);
    for (entity, mut head) in &mut heads {
        if head.laid == shown {
            continue;
        }
        head.laid.clone_from(&shown);
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|head| {
                if let Some(shown) = &shown {
                    lay_head(head, shown);
                }
            });
    }
}

fn heading(head: &mut ChildSpawnerCommands, words: &str) {
    head.spawn(ui::text(words, 19.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
}

fn lay_head(head: &mut ChildSpawnerCommands, shown: &Shown) {
    head.spawn(ui::text(QUESTION, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    rule_boxes::headings(head, RULE, RULES);
    head.spawn(ui::text(&shown.cost, 14.0, theme::GRAY));
    if !shown.dates.is_empty() {
        sheets::lay(head, DATE_WIDTH, &shown.dates);
    }
    heading(head, &shown.pledges);
    sheets::lay(head, FOUR_IN_A_ROW, &shown.work);
    heading(head, "The seats");
    head.spawn(ui::text(&shown.filing, 14.0, theme::GRAY));
    sheets::lay(head, FOUR_IN_A_ROW, &shown.seats);
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        if let Some(composed) = rule_boxes::told(&request.key, RULE, RULES) {
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, lay.in_set(ObserverSet::Paint));
}

/// Fills the boxes, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}

/// The acts the board's cards hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_acts(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<Head>>()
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
