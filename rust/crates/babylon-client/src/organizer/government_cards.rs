//! The county's government as cards (ADR364; elections and government design G.3, D, L.3): a sentence on what our
//! seats can carry, then our seats, each bill of our programme with the control that moves it, what a bill needs, the
//! last vote and the county's money. The law the game follows here stands on cards below. What only stands on the
//! books, Michigan's election law and the roads that are closed are folded into boxes at the bottom.
//!
//! It shows the page the reading reads (`government_read`), so the full view's page fills it in god mode. A value the
//! page does not hold is stated as not known, by name (UI-07).

use super::government::{self, QUESTION};
use super::government_read;
use super::government_words::{self as words, Names};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{
    campaign, campaign_cards, county_vote, presentation, strike_fund, OrganizerClient,
    OrganizerInspector,
};
use crate::human_numbers;
use crate::navigation::{GodMode, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip::{self, Composed, Span};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, Theme};
use babylon_persistence::national_economy::government::{
    CountyGovernmentPage, CountyLedgerPage, Known, LawLine,
};
use babylon_practice_contract::{
    EventId, LawJurisdiction, LawStatus, OrganizerBill, OrganizerChoice,
};
use bevy::prelude::*;

const FOLD: &str = "government/fold/";

/// What stands over the cards of the law.
const LAW: &str = "The law the county is under";

/// A heading at the bottom of the board, and the lines of the box over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Folded {
    pub(super) heading: String,
    pub(super) lines: Vec<String>,
}

/// What the board shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) lead: String,
    /// What we can do there, and what it takes.
    pub(super) cards: Vec<Sheet>,
    /// The law the game follows, and every law the county made.
    pub(super) law: Vec<Sheet>,
    pub(super) folded: Vec<Folded>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the board, a card or a folded line to a line.
    pub(super) fn words(&self) -> String {
        let mut said = vec![self.lead.clone()];
        said.extend(self.cards.iter().chain(&self.law).map(Sheet::words));
        for fold in &self.folded {
            said.push(fold.heading.clone());
            said.extend(fold.lines.iter().cloned());
        }
        said.join("\n")
    }
}

/// What the board reads: the page, our seats on it, and what a control needs to move a bill now.
struct County<'a> {
    client: &'a OrganizerClient,
    session: &'a ObserverSession,
    page: &'a CountyGovernmentPage,
    names: Names<'a>,
    ours: &'a [u16],
}

fn open(label: &str, reading: OrganizerInspector) -> (String, OrganizerAction) {
    (label.into(), OrganizerAction::Inspect(reading))
}

/// The seats of a phrase inside a sentence: "seats 1 to 3, 7".
fn seats(numbers: &[u16]) -> String {
    words::seat_numbers(numbers).to_lowercase()
}

impl County<'_> {
    fn votes(&self) -> u16 {
        u16::try_from(self.ours.len()).unwrap_or(u16::MAX)
    }

    /// What our seats can carry, in a sentence.
    fn lead(&self) -> String {
        let (ours, of) = (self.votes(), self.page.body.seats.len());
        if let Some(motion) = &self.page.motion {
            return format!(
                "The commission votes in period {} on {}.",
                motion.moved_period.saturating_add(1),
                words::lever_words(motion.bill.lever)
            );
        }
        if ours == 0 {
            return format!(
                "We hold none of the commission's {of} seats, and moving a bill takes one."
            );
        }
        let held = format!("We hold {ours} of the commission's {of} seats");
        if ours >= self.page.votes_to_override {
            format!("{held}: enough to pass a bill, and to beat the Executive's veto.")
        } else if ours >= self.page.votes_to_pass {
            format!("{held}: enough to pass a bill, but not to beat the Executive's veto.")
        } else {
            format!(
                "{held}, and a bill needs {} votes.",
                self.page.votes_to_pass
            )
        }
    }

    /// Our seats, whose the others are, and until when.
    fn our_seats(&self) -> Sheet {
        let mut card = Sheet::named(CardStock::Index, "Our seats");
        if self.ours.is_empty() {
            card.lines.push((
                Glyph::BallotBox,
                "We hold no seat. Seats are won in the county's elections.".into(),
            ));
            card.acts
                .push(open("See the campaign", OrganizerInspector::Campaign));
        } else {
            card.ink = Ink::Red;
            card.lines
                .push((Glyph::Flag, format!("We hold {}.", seats(self.ours))));
        }
        let mut others: Vec<(u64, Vec<u16>)> = Vec::new();
        for seat in &self.page.body.seats {
            if self.ours.contains(&seat.number) {
                continue;
            }
            match others.iter_mut().find(|(who, _)| *who == seat.organization) {
                Some((_, numbers)) => numbers.push(seat.number),
                None => others.push((seat.organization, vec![seat.number])),
            }
        }
        for (who, numbers) in others {
            card.lines.push((
                Glyph::People,
                campaign_cards::sentence(&format!(
                    "{} hold {}",
                    self.names.organization(who),
                    seats(&numbers)
                )),
            ));
        }
        let ends = |seat: fn(u64, u64) -> u64| {
            self.page
                .body
                .seats
                .iter()
                .map(|row| row.term_ends_period)
                .reduce(seat)
        };
        if let (Some(first), Some(last)) = (ends(u64::min), ends(u64::max)) {
            card.lines.push((
                Glyph::Clock,
                if first == last {
                    format!("Every term ends in period {first}.")
                } else {
                    format!("The terms end in periods {first} to {last}.")
                },
            ));
        }
        card
    }

    /// The period from which `bill` is law already, where it is.
    fn law_from(&self, bill: OrganizerBill) -> Option<u64> {
        self.page.law.iter().find_map(|line| {
            let from = line.row.effective.from;
            let row = bill
                .row(self.page.county, from, EventId([0; 32]))
                .ok()
                .filter(|_| matches!(line.status, Some(LawStatus::InForce | LawStatus::Pending)))?;
            (row.jurisdiction == line.row.jurisdiction
                && row.lever == line.row.lever
                && row.value == line.row.value)
                .then_some(from)
        })
    }

    /// A bill of our programme, with the control that moves it or why it can't be moved.
    fn bill(&self, bill: OrganizerBill) -> Sheet {
        let mut card = Sheet::named(CardStock::Bill, "A bill we can move");
        card.lines.push((
            Glyph::Scroll,
            campaign_cards::sentence(&words::bill_words(bill)),
        ));
        if let Some(from) = self.law_from(bill) {
            card.name = "A bill we made law".into();
            card.ink = Ink::Red;
            card.lines.push((
                Glyph::Flag,
                if from > self.page.period {
                    format!("It passed, and it's law from period {from}.")
                } else {
                    format!("It has been law since period {from}.")
                },
            ));
            return card;
        }
        let Some(view) = strike_fund::live_view(self.client, self.session) else {
            card.name = "A bill we pledged".into();
            card.lines.push((
                Glyph::TurnBack,
                "Bills are moved in the live period. Return Live to move it.".into(),
            ));
            return card;
        };
        let choice = OrganizerChoice::MoveBill { bill };
        if let Some(refusal) = campaign::refusal(self.client, view, choice) {
            card.name = "A bill we pledged".into();
            card.lines
                .push((Glyph::Lock, presentation::refusal(refusal).into()));
            return card;
        }
        card.lines.push((
            Glyph::Clock,
            "Moved now, it is voted next period. If it passes, it's law the period after.".into(),
        ));
        card.acts.push((
            format!("Move this bill · {} hours", view.contact_hours),
            OrganizerAction::Choose(choice),
        ));
        card
    }

    /// The bills of our programme, or that we pledged none.
    fn bills(&self) -> Vec<Sheet> {
        let bills = campaign::programme_bills(self.page);
        if bills.is_empty() {
            let mut card = Sheet::named(CardStock::Bill, "No bill to move");
            card.lines.push((
                Glyph::Scroll,
                "We have pledged no bill. Declare a campaign with a programme first.".into(),
            ));
            if !self.ours.is_empty() {
                card.acts
                    .push(open("See the campaign", OrganizerInspector::Campaign));
            }
            return vec![card];
        }
        bills.into_iter().map(|bill| self.bill(bill)).collect()
    }

    /// The bill that waits for its vote.
    fn motion(&self) -> Option<Sheet> {
        let motion = self.page.motion.as_ref()?;
        let mut card = Sheet::named(CardStock::Bill, "Up for a vote");
        card.lines = vec![
            (
                Glyph::Scroll,
                campaign_cards::sentence(&format!(
                    "{}: {}",
                    words::lever_words(motion.bill.lever),
                    words::value_words(&motion.bill.value)
                )),
            ),
            (
                Glyph::BallotBox,
                format!(
                    "Moved by {} in period {}. The commission votes in period {}.",
                    self.names.organization(motion.mover),
                    motion.moved_period,
                    motion.moved_period.saturating_add(1)
                ),
            ),
            (
                Glyph::Clock,
                format!(
                    "If it passes, it's law from period {}.",
                    motion.bill.effective.from
                ),
            ),
        ];
        Some(card)
    }

    /// What a bill needs, and what one of ours would get.
    fn needs(&self) -> Sheet {
        let (ours, pass, beat) = (
            self.votes(),
            self.page.votes_to_pass,
            self.page.votes_to_override,
        );
        let mut card = Sheet::named(CardStock::Index, "What a bill needs");
        card.lines = vec![
            (
                Glyph::BallotBox,
                format!(
                    "{pass} of the {} votes to pass.",
                    self.page.body.seats.len()
                ),
            ),
            (
                Glyph::Shield,
                format!("{beat} to beat the Executive's veto."),
            ),
            (
                Glyph::People,
                match ours {
                    0 => "We have no vote there.".into(),
                    _ if ours >= beat => format!("Our bill would get {ours}, enough for both."),
                    _ if ours >= pass => {
                        format!("Our bill would get {ours}. It passes, and a veto stops it.")
                    }
                    _ => format!(
                        "Our bill would get {ours}, so it fails, {} short.",
                        words::counted(pass.saturating_sub(ours).into(), "vote", "votes")
                    ),
                },
            ),
            (
                Glyph::Coin,
                format!("{}, and none of ours does.", words::INCUMBENTS_VOTE),
            ),
        ];
        if ours >= beat {
            card.ink = Ink::Red;
        }
        card
    }

    /// The last bill the commission voted on.
    fn last_vote(&self) -> Option<Sheet> {
        let record = self.page.roll_call.as_ref()?;
        let call = &record.roll_call;
        let mut card = Sheet::named(CardStock::Form, "The last vote");
        card.lines = vec![
            (
                Glyph::Scroll,
                campaign_cards::sentence(&format!(
                    "{}: {}",
                    words::lever_words(call.bill.lever),
                    words::value_words(&call.bill.value)
                )),
            ),
            (
                Glyph::BallotBox,
                format!(
                    "Period {}: {} for it and {} against.",
                    record.voted_period, call.ayes, call.nays
                ),
            ),
            (
                Glyph::Flag,
                match (call.passed, call.vetoed, call.overridden) {
                    (false, _, _) => "It failed.".into(),
                    (true, true, false) => {
                        "It passed, the Executive vetoed it, and the veto stood.".into()
                    }
                    (true, false, _) => {
                        format!(
                            "It passed, as law from period {}.",
                            call.bill.effective.from
                        )
                    }
                    (true, true, true) => format!(
                        "It passed over the Executive's veto, as law from period {}.",
                        call.bill.effective.from
                    ),
                },
            ),
        ];
        if county_vote::has_entry(self.client, self.session) {
            card.acts.push(open(
                "How the commission voted",
                OrganizerInspector::CountyVote,
            ));
        }
        Some(card)
    }

    /// What the county holds and what it cut, or that it takes a seat to see it.
    fn money(&self) -> Sheet {
        let mut card = Sheet::named(CardStock::Form, "The county's money");
        card.lines = match &self.page.ledger {
            Known::Held(ledger) => paid(ledger),
            Known::NotHeld(_) => vec![(
                Glyph::Lock,
                "It takes a seat to see each request, payment and cut. The totals are public."
                    .into(),
            )],
        };
        card.acts.push(open(
            "See the county's ledger",
            OrganizerInspector::CountyLedger,
        ));
        card
    }

    fn law(&self, line: &LawLine) -> Sheet {
        let mut card = Sheet::named(CardStock::Form, words::law_name(line));
        card.lines = vec![
            (Glyph::Scroll, words::law_sets(line)),
            (
                Glyph::Clock,
                campaign_cards::sentence(&words::status_words(self.page, line)),
            ),
            (Glyph::Book, words::law_source(line)),
        ];
        if !line.read_by_economy {
            card.lines.push((Glyph::Pause, NOT_FOLLOWED.into()));
        }
        card
    }

    /// What is on the books and changes nothing on this page's cards.
    fn folded(&self) -> Vec<Folded> {
        let mut folded = Vec::new();
        let unread: Vec<_> = self
            .page
            .law
            .iter()
            .filter(|line| !on_a_card(line))
            .collect();
        if !unread.is_empty() {
            let mut lines = vec![NOT_FOLLOWED_YET.to_owned()];
            lines.extend(unread.into_iter().map(|line| {
                format!(
                    "{}. {} {} {}",
                    words::law_name(line),
                    words::law_sets(line),
                    campaign_cards::sentence(&words::status_words(self.page, line)),
                    words::law_source(line)
                )
            }));
            folded.push(Folded {
                heading: "Laws nothing in the game follows yet".into(),
                lines,
            });
        }
        if !self.page.election_law.is_empty() {
            folded.push(Folded {
                heading: "Michigan's election law".into(),
                lines: words::election_law_lines(self.page),
            });
        }
        if !self.page.closed_roads.is_empty() {
            folded.push(Folded {
                heading: "Roads that are closed to us".into(),
                lines: words::closed_road_lines(self.page),
            });
        }
        folded
    }
}

const NOT_FOLLOWED: &str = "Nothing in the game follows this law yet.";
const NOT_FOLLOWED_YET: &str =
    "These stand on the books, and nothing in the game follows them yet.";

/// Whether a law stands on a card: the game follows it, or the county made it.
fn on_a_card(line: &LawLine) -> bool {
    line.read_by_economy || matches!(line.row.jurisdiction, LawJurisdiction::Place(_))
}

/// What the county holds, may spend, and paid of what was asked.
fn paid(ledger: &CountyLedgerPage) -> Vec<(Glyph, String)> {
    let money = human_numbers::money;
    let mut lines = vec![
        (
            Glyph::Coin,
            format!("The county holds {}.", money(ledger.cash_micros)),
        ),
        (
            Glyph::Shield,
            format!(
                "Its spending limit is {}.",
                money(ledger.spending_limit_micros)
            ),
        ),
    ];
    let Some(spending) = &ledger.spending else {
        lines.push((Glyph::Hourglass, "It has closed no payments yet.".into()));
        return lines;
    };
    let asked = spending.rows.len() as u64;
    let cuts: Vec<i128> = spending
        .rows
        .iter()
        .map(|row| row.cut_micros)
        .filter(|cut| *cut > 0)
        .collect();
    lines.push((
        Glyph::Scroll,
        match (asked, cuts.len()) {
            (0, _) => format!("Nobody asked it for money in period {}.", spending.period),
            (_, 0) => format!(
                "In period {} it paid every request in full.",
                spending.period
            ),
            (_, cut) => format!(
                "In period {} it cut {cut} of {}, by {} in all.",
                spending.period,
                words::counted(asked, "request", "requests"),
                money(cuts.iter().sum())
            ),
        },
    ));
    lines
}

/// The board of the page on show, or `None` where no page is.
pub(super) fn shown(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> Option<Shown> {
    let (page, _) = government_read::page(client, session, view_shown, god_mode).ok()?;
    let county = County {
        client,
        session,
        page,
        names: government::names(client, session, page),
        ours: page
            .campaign
            .as_ref()
            .map_or(&[][..], |book| book.seats.as_slice()),
    };
    let mut cards = vec![county.our_seats()];
    cards.extend(county.motion());
    cards.extend(county.bills());
    cards.push(county.needs());
    cards.extend(county.last_vote());
    cards.push(county.money());
    Some(Shown {
        lead: county.lead(),
        cards,
        law: page
            .law
            .iter()
            .filter(|line| on_a_card(line))
            .map(|line| county.law(line))
            .collect(),
        folded: county.folded(),
    })
}

/// The board, laid again when what it shows changes, so that a pressed control keeps focus.
#[derive(Component, Default)]
pub(super) struct Board {
    laid: Option<Shown>,
}

/// Spawns the board above the reading, empty, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Government),
        Board::default(),
    ));
}

fn lay(
    position: Navigation,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    mut boards: Query<(Entity, &mut Board)>,
    mut commands: Commands,
) {
    let shown = shown(
        &client,
        &session,
        position.perspective(),
        position.god_mode(),
    );
    for (entity, mut board) in &mut boards {
        if board.laid == shown {
            continue;
        }
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|board| {
                if let Some(shown) = &shown {
                    lay_board(board, shown);
                }
            });
        board.laid.clone_from(&shown);
    }
}

fn lay_board(board: &mut ChildSpawnerCommands, shown: &Shown) {
    board.spawn(ui::text(QUESTION, 14.0, theme::GRAY));
    board
        .spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    sheets::lay(board, FOUR_IN_A_ROW, &shown.cards);
    if !shown.law.is_empty() {
        board
            .spawn(ui::text(LAW, 20.0, theme::PAPER))
            .insert(ObserverFontRole::Display);
        sheets::lay(board, FOUR_IN_A_ROW, &shown.law);
    }
    board.spawn(lay_out::rank(18.0)).with_children(|row| {
        for (at, fold) in shown.folded.iter().enumerate() {
            row.spawn((
                ui::text(&fold.heading, 14.0, theme::YELLOW),
                TooltipAnchor(TooltipKey::new(format!("{FOLD}{at}"))),
            ));
        }
    });
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    boards: Query<&Board>,
    (theme, fonts): (Res<Theme>, Res<InterfaceFonts>),
) {
    for request in requests.read() {
        let Some(at) = request
            .key
            .as_str()
            .strip_prefix(FOLD)
            .and_then(|at| at.parse::<usize>().ok())
        else {
            continue;
        };
        let fold = boards
            .iter()
            .find_map(|board| board.laid.as_ref()?.folded.get(at));
        if let Some(fold) = fold {
            let composed = Composed {
                heading: fold.heading.clone(),
                lines: fold
                    .lines
                    .iter()
                    .map(|line| vec![Span::Words(line.clone())])
                    .collect(),
            };
            tooltip::spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, lay.in_set(ObserverSet::Paint));
}

/// Fills the boxes over the folded headings, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}

/// The acts the board's controls hold, for a test to press.
#[cfg(test)]
pub(super) fn shown_acts(world: &mut World) -> Vec<OrganizerChoice> {
    let mut stack: Vec<Entity> = world
        .query_filtered::<Entity, With<Board>>()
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
