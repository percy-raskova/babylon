//! How a strike of ours ended, on a page of its own (ADR349 R1, ADR410 L11).
//!
//! It opens by itself in the period in which we learn of the end, and before any notice of the police: a player who
//! won, or lost, reads that first. It says what was won and for whom, how the walkout went, what it cost us and what
//! comes next. Every figure is one the committed view or the books of that same close hold: the contract, the last
//! walkout, the forecast's count of what stoppages cost the employer, and what our fund paid. One the view does not
//! carry is left out (UI-07).

use super::rule_boxes::{self, Rules};
use super::sheets::{self, Ink, Sheet, FOUR_IN_A_ROW};
use super::ui::{self, DetailControls, OrganizerAction};
use super::{
    organize_sites, pay_cuts, strike_fund, strike_sites, OrganizerClient, OrganizerInspector,
};
use crate::human_numbers;
use crate::navigation::{Navigation, Workspace};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip;
use babylon_interface::kit::{TooltipBodyRequested, TooltipSystems};
use babylon_interface::theme::{CardStock, Glyph, InterfaceFonts, Theme};
use babylon_persistence::runtime_session::{
    OrganizerView, PaidStriker, PeopleThere, StrikeEnd, Walkout, WorkplaceWalkout,
};
use babylon_practice_contract::{OrganizationContract, OrganizerStrikeTerms};
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use uuid::Uuid;

/// The title of the page, and the label of the board's control that reopens it.
pub(super) const TITLE: &str = "How the strike ended";

/// The decision question the page answers (UI-10).
pub(super) const QUESTION: &str =
    "What did the strike bring us, what did it cost, and what comes next?";

const RULE: &str = "strike-over/rule/";

const RULES: &Rules = &[
    (
        "Why an employer gives in",
        &["The employer gives in once strikes there have cost them more within a year than the raise would cost them in a year."],
    ),
    (
        "Why people go back",
        &["Each household decides for itself. It stays out while a year of the raise is worth more to it than the pay it has lost."],
    ),
    (
        "What a contract does",
        &[
            "The raise holds for everyone paid there, member or not, until the contract ends.",
            "We can't call another strike there before then.",
        ],
    ),
];

/// How it ended, as the view and the books of the last close hold it.
#[derive(Clone, Copy, Debug)]
enum End<'a> {
    /// The employer gave way.
    Won(&'a OrganizationContract),
    /// People went back to work.
    WentBack,
    /// We withdrew the call.
    CalledOff,
}

/// A strike whose end is news in the live period.
#[derive(Clone, Copy, Debug)]
struct Over<'a> {
    /// The workplace, or `None` for our own.
    workplace: Option<OrganizerStrikeTerms>,
    end: End<'a>,
    /// The hours withheld, where the graph held a tie for the strike.
    walkout: Option<Walkout>,
}

/// The place a contract is of, as a call names it: `None` for our own workplace.
fn place_of(view: &OrganizerView, contract: &OrganizationContract) -> Option<OrganizerStrikeTerms> {
    let at = contract.workplace();
    (!pay_cuts::is_own(view, at)).then_some(at)
}

/// The contract won in the period the view is of: its raise holds from the next.
fn just_won(view: &OrganizerView) -> Option<&OrganizationContract> {
    let next = view.period.checked_add(1)?;
    view.won_contracts
        .iter()
        .find(|contract| contract.from_period == next)
}

/// Whether the employer at `workplace` gave way in the period the view is of. The tie of the walkout learns its end a
/// period later, so it still stands as out in that one.
pub(super) fn won_now(view: &OrganizerView, workplace: Option<OrganizerStrikeTerms>) -> bool {
    just_won(view).is_some_and(|contract| place_of(view, contract) == workplace)
}

/// The end that is news in the view's period: a win of that period, or a walkout that lasted until the period before
/// and was not won.
fn over<'a>(view: &'a OrganizerView, walkouts: &[WorkplaceWalkout]) -> Option<Over<'a>> {
    if let Some(contract) = just_won(view) {
        let workplace = place_of(view, contract);
        return Some(Over {
            workplace,
            end: End::Won(contract),
            walkout: walkouts
                .iter()
                .find(|row| row.workplace == workplace && row.walkout.end == StrikeEnd::Standing)
                .map(|row| row.walkout),
        });
    }
    walkouts.iter().find_map(|row| {
        let end = match row.walkout.end {
            StrikeEnd::WentBack => End::WentBack,
            StrikeEnd::CalledOff => End::CalledOff,
            StrikeEnd::Standing | StrikeEnd::Won => return None,
        };
        let first_back = row.walkout.began.checked_add(row.walkout.turns)?;
        (first_back == view.period).then_some(Over {
            workplace: row.workplace,
            end,
            walkout: Some(row.walkout),
        })
    })
}

/// What stoppages there have cost the employer within the year. A win starts that count again from nothing, so there is
/// none to show then: a zero beside it would say that the strike cost the employer nothing.
fn lost(view: &OrganizerView, over: Over<'_>) -> Option<i128> {
    strike_sites::forecast_at(view, over.workplace)
        .map(|row| row.employer_count_micros)
        .filter(|lost| *lost > 0)
}

/// How it ended, in one sentence: the page's head, and what the next advice starts from.
fn result(view: &OrganizerView, over: Over<'_>) -> String {
    let place = strike_sites::workplace_name(view, over.workplace);
    match over.end {
        End::Won(contract) => format!(
            "We won the strike at {place}: {} more an hour.",
            human_numbers::money(contract.rise_micros_per_hour)
        ),
        End::WentBack => format!("The strike at {place} ended without a raise."),
        End::CalledOff => format!("We called off the strike at {place}, without a raise."),
    }
}

/// The result, for the advice of the period in which it is news.
pub(super) fn news(client: &OrganizerClient, session: &ObserverSession) -> Option<String> {
    let view = strike_fund::live_view(client, session)?;
    Some(result(view, over(view, &client.walkouts)?))
}

/// What the message line says when the end of a strike pauses play.
pub(super) fn pause_message(view: &OrganizerView, walkouts: &[WorkplaceWalkout]) -> Option<String> {
    over(view, walkouts).map(|over| format!("Play paused: {}", result(view, over)))
}

/// Whether the board offers the page: the end of a strike is news in the live period.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    strike_fund::live_view(client, session)
        .is_some_and(|view| over(view, &client.walkouts).is_some())
}

/// Whether the board's control for the page is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::StrikeOver))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// What a win pays, to whom and for how long; or why there is no raise.
fn brought(view: &OrganizerView, over: Over<'_>, people: &[PeopleThere]) -> Sheet {
    let End::Won(contract) = over.end else {
        let why = if matches!(over.end, End::WentBack) {
            "People went back to work before the employer gave in."
        } else {
            "We withdrew the call, and whoever was out went back."
        };
        return Sheet {
            lines: vec![(Glyph::TurnBack, why.into())],
            ..Sheet::named(CardStock::Handbill, "No raise")
        };
    };
    let paid = people
        .iter()
        .find(|row| row.workplace == contract.workplace())
        .filter(|row| row.at_work > 0)
        .map_or_else(
            || "It goes to everyone paid there.".into(),
            |row| {
                format!(
                    "It goes to everyone paid there: {} people now.",
                    human_numbers::grouped(row.at_work.into())
                )
            },
        );
    let period = view.period;
    Sheet {
        ink: Ink::Red,
        lines: vec![
            (Glyph::People, paid),
            (
                Glyph::Clock,
                format!(
                    "It holds from period {} through period {}. That's {}.",
                    contract.from_period,
                    contract.last_period,
                    strike_sites::periods(contract.last_period.saturating_sub(period))
                ),
            ),
        ],
        ..Sheet::named(
            CardStock::Handbill,
            format!(
                "{} more an hour",
                human_numbers::money(contract.rise_micros_per_hour)
            ),
        )
    }
}

/// How long people were out, and what it did to the employer.
fn went(view: &OrganizerView, over: Over<'_>) -> Sheet {
    let mut lines = Vec::new();
    if let Some(walkout) = over.walkout {
        lines.push((
            Glyph::BrokenGear,
            format!(
                "{} of work stopped, over {} from period {}.",
                hours(walkout.hours),
                strike_sites::periods(walkout.turns),
                walkout.began
            ),
        ));
    }
    if let Some(lost) = lost(view, over) {
        lines.push((
            Glyph::Factory,
            format!(
                "Strikes there have cost the employer {} within the year.",
                human_numbers::currency_at_a_glance(lost)
            ),
        ));
    }
    lines.push((
        Glyph::Barricade,
        if matches!(over.end, End::Won(_)) {
            "That passed what the raise costs them in a year, so they gave in.".into()
        } else {
            "That didn't pass what the raise would cost them in a year, so they held out.".into()
        },
    ));
    Sheet {
        lines,
        ..Sheet::named(CardStock::Clipping, "The walkout")
    }
}

fn hours(count: u64) -> String {
    let unit = if count == 1 { "hour" } else { "hours" };
    format!("{} {unit}", human_numbers::grouped(count.into()))
}

/// What the fund paid our members over the whole strike. We learn of a loss a period after the last of it, so the
/// closed period's own figure would miss it.
fn paid_out(over: Over<'_>, paid: &[PaidStriker]) -> Option<String> {
    let strikers = strikers(over, paid);
    let sum = strikers
        .iter()
        .try_fold(0_i128, |sum, row| sum.checked_add(row.money_micros))?;
    let households: BTreeMap<_, _> = strikers
        .iter()
        .map(|row| (row.member, row.households))
        .collect();
    let count = u32::try_from(households.values().sum::<u64>()).ok()?;
    (sum > 0).then(|| strike_fund::paid_words(sum, count))
}

/// What the fund paid each member since the strike began, period by period.
fn strikers(over: Over<'_>, paid: &[PaidStriker]) -> Vec<PaidStriker> {
    let since = over.walkout.map(|walkout| walkout.began);
    paid.iter()
        .filter(|row| since.is_some_and(|began| row.period >= began))
        .copied()
        .collect()
}

/// What we paid, whom the police hold and the readiness that is left.
fn cost(view: &OrganizerView, over: Over<'_>, paid: &[PaidStriker]) -> Sheet {
    let mut lines = Vec::new();
    let notice = view.strike;
    if let Some(paid) = paid_out(over, paid).or_else(|| strike_fund::paid_news(view)) {
        lines.push((Glyph::Coin, paid));
    }
    if let Some(left) = notice
        .and_then(|notice| notice.fund?.flows)
        .map(|flows| flows.cash_micros)
    {
        lines.push((
            Glyph::Coin,
            format!("We have {} left.", human_numbers::money(left)),
        ));
    }
    let since = over.walkout.map_or(view.period, |walkout| walkout.began);
    let taken: Vec<_> = view
        .meeting
        .iter()
        .flat_map(|meeting| &meeting.detentions)
        .filter(|taken| taken.from_period >= since)
        .map(|taken| taken.member.party_name())
        .collect();
    if !taken.is_empty() {
        lines.push((
            Glyph::Cell,
            format!(
                "Since it began, the police have taken {}.",
                taken.join(", ")
            ),
        ));
    }
    if let Some(agitation) = view.agitation {
        lines.push((
            Glyph::Megaphone,
            format!(
                "A call uses up readiness. We have {} of {} now.",
                agitation.workplace_readiness,
                babylon_practice_contract::AGITATION_READINESS_CAP
            ),
        ));
    }
    Sheet {
        lines,
        ..Sheet::named(CardStock::Bill, "What it cost us")
    }
}

/// Where the result leaves us.
fn next(view: &OrganizerView, over: Over<'_>) -> Sheet {
    let mut lines = vec![(
        Glyph::Barricade,
        match over.end {
            End::Won(contract) => format!(
                "The contract bars another strike there through period {}.",
                contract.last_period
            ),
            End::WentBack if strike_sites::call_stands(view) => {
                "Our call still stands there, and people may walk out again.".into()
            }
            End::WentBack | End::CalledOff => {
                "We can call there again once people are ready.".into()
            }
        },
    )];
    if let Some(place) = organize_sites::first_to_investigate(view) {
        lines.push((Glyph::Lens, format!("Look for the next one at {place}.")));
    }
    let held = view.meeting.as_ref().is_some_and(|meeting| {
        meeting
            .detentions
            .iter()
            .any(|taken| taken.answer.is_none())
    });
    let mut acts = vec![(
        "See where to organize".into(),
        OrganizerAction::Inspect(OrganizerInspector::OrganizeSites),
    )];
    if held {
        acts.insert(
            0,
            (
                "See whom the police took".into(),
                OrganizerAction::Inspect(OrganizerInspector::Detention),
            ),
        );
    }
    Sheet {
        lines,
        acts,
        ..Sheet::named(CardStock::Index, "What comes next")
    }
}

/// Our members whom the books show walking out, by name; others may have gone out unpaid once the fund ran dry. Strike
/// pay goes only to those whose hours the strike stopped, and they stopped work in the open, so no name here tells what
/// isn't public (the Director's ruling of 2026-12-29): a member who stayed at work is never on it.
fn who_walked(over: Over<'_>, paid: &[PaidStriker]) -> Option<String> {
    let members: BTreeMap<_, _> = strikers(over, paid)
        .iter()
        .map(|row| (row.member, row.households))
        .collect();
    let names = super::membership::all_by_name(members.into_iter())?;
    Some(format!("Among those who walked out: {names}."))
}

/// What the page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    lead: String,
    won: bool,
    /// Who walked out, under the picture.
    names: Option<String>,
    cards: Vec<Sheet>,
}

#[cfg(test)]
impl Shown {
    /// Every word of the page, a card to a line.
    pub(super) fn words(&self) -> String {
        let mut words = vec![self.lead.clone()];
        words.extend(self.names.clone());
        words.extend(self.cards.iter().map(Sheet::words));
        words.join("\n")
    }
}

/// What the page shows of the live period, or `None` where no strike ended.
pub(super) fn shown(client: &OrganizerClient, session: &ObserverSession) -> Option<Shown> {
    let view = strike_fund::live_view(client, session)?;
    let over = over(view, &client.walkouts)?;
    Some(Shown {
        lead: result(view, over),
        won: matches!(over.end, End::Won(_)),
        names: who_walked(over, &client.paid_strikers),
        cards: vec![
            brought(view, over, &client.people_there),
            went(view, over),
            cost(view, over, &client.paid_strikers),
            next(view, over),
        ],
    })
}

/// The figures behind the cards, exact.
pub(super) fn reading(client: &OrganizerClient, session: &ObserverSession) -> String {
    let Some(view) = strike_fund::live_view(client, session) else {
        return NONE.into();
    };
    let Some(over) = over(view, &client.walkouts) else {
        return NONE.into();
    };
    let mut lines = vec!["The figures behind the cards".to_owned()];
    if let End::Won(contract) = over.end {
        lines.push(format!(
            "The raise · {} an hour, from period {} through period {}",
            human_numbers::money(contract.rise_micros_per_hour),
            contract.from_period,
            contract.last_period
        ));
    }
    if let Some(lost) = lost(view, over) {
        lines.push(format!(
            "What strikes there have cost the employer within the year · {}",
            human_numbers::money(lost)
        ));
    }
    if let Some(walkout) = over.walkout {
        lines.push(format!(
            "The walkout · {} withheld over {}, from period {}",
            hours(walkout.hours),
            strike_sites::periods(walkout.turns),
            walkout.began
        ));
    }
    lines.join("\n")
}

/// What the page says where no strike ended in the live period.
const NONE: &str = "No strike of ours ended this period.";

/// The period whose page has opened, so a page the player closes stays closed and the police's notice waits for it.
#[derive(Default, Resource)]
pub(super) struct Opened(Option<(Uuid, u64)>);

impl Opened {
    /// Whether the page of the live period is still to be read: every other notice waits behind it.
    pub(super) fn is_due(&self, client: &OrganizerClient, session: &ObserverSession) -> bool {
        self.0 != Some(key(session)) && has_entry(client, session)
    }
}

fn key(session: &ObserverSession) -> (Uuid, u64) {
    (*session.campaign.as_uuid(), session.durable_tick)
}

/// Opens the page once for a live period in which a strike ended, through the board's own action.
pub(super) fn open_when_over(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    position: Navigation,
    mut opened: ResMut<Opened>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    if !opened.is_due(&client, &session) {
        return;
    }
    if position.inspector() == OrganizerInspector::StrikeOver {
        opened.0 = Some(key(&session));
    } else if position.world_live()
        && !position.touring()
        && position.workspace() == Some(Workspace::Organizer)
        && position.inspector() == OrganizerInspector::Closed
    {
        actions.write(OrganizerAction::Inspect(OrganizerInspector::StrikeOver));
    }
}

/// The page, laid again when what it shows changes.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// The two pictures, one over the other: a crowd in the street for a win, and people going back through the gate for a
/// loss. `design/bevy-assets/cards/make_cards.py` cuts them.
#[derive(Default, Resource)]
struct Pictures(Handle<Image>);

const PICTURES: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/cards/strikes.png"
));
const PICTURE: Vec2 = Vec2::new(1410.0, 300.0);

fn load_pictures(app: &mut App) {
    let registry = app
        .world()
        .get_resource::<EmbeddedAssetRegistry>()
        .filter(|_| app.world().contains_resource::<Assets<Image>>());
    if let Some(registry) = registry {
        let name = Path::new("cards/strikes.png");
        registry.insert_asset(name.to_path_buf(), name, PICTURES);
        let pictures = app
            .world()
            .resource::<AssetServer>()
            .load("embedded://cards/strikes.png");
        app.insert_resource(Pictures(pictures));
    } else {
        app.init_resource::<Pictures>();
    }
}

/// The part of the sheet that shows this end.
const fn cut(won: bool) -> Rect {
    let top = if won { 0.0 } else { PICTURE.y };
    Rect {
        min: Vec2::new(0.0, top),
        max: Vec2::new(PICTURE.x, top + PICTURE.y),
    }
}

/// Spawns the empty page above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::StrikeOver),
        Head::default(),
    ));
}

fn lay(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    pictures: Res<Pictures>,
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
                    lay_head(head, shown, &pictures);
                }
            });
    }
}

fn lay_head(head: &mut ChildSpawnerCommands, shown: &Shown, pictures: &Pictures) {
    head.spawn(ui::text(QUESTION, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    let mut across = ui::row();
    across.width = percent(100);
    across.aspect_ratio = Some(PICTURE.x / PICTURE.y);
    let mut picture = ImageNode::new(pictures.0.clone());
    picture.rect = Some(cut(shown.won));
    head.spawn((across, picture));
    if let Some(names) = &shown.names {
        head.spawn(ui::text(names, 17.0, theme::PAPER));
    }
    sheets::lay(head, FOUR_IN_A_ROW, &shown.cards);
    rule_boxes::headings(head, RULE, RULES);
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
    load_pictures(app);
    app.init_resource::<Opened>()
        .add_systems(Update, lay.in_set(ObserverSet::Paint));
}

/// Fills the boxes, where the client shows any.
pub(super) fn install_tips(app: &mut App) {
    tooltip::install(app);
    app.add_systems(Update, fill_bodies.after(TooltipSystems::Step));
}
