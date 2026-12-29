//! The Government reading (ADR364; elections and government design G.3, D, L.3): who holds the
//! county, what law is in force over us, and what our seats can do this period.
//!
//! It lists the Commission seat by seat with each holder and line; each row of law by government,
//! with its status, and for a preempted row the row that voids it; Michigan's election law with
//! its sources; the roads that are closed, with their reasons; the motion, the last roll call seat
//! by seat, and the lapses; and the county's ledger, which a seat opens. Its controls move a bill
//! of our programme from a seat we hold.
//!
//! It reads the government page of the viewed period (`government_read`): the known-only page on
//! the organizer's snapshot, or god mode's full page. A value the page does not hold is stated as
//! not known, by name (UI-07).
use super::campaign;
use super::government_read;
use super::government_words::{self as words, Names};
#[cfg(test)]
use super::ui::ActionButton;
use super::ui::{self, DetailControls, OrganizerAction};
use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use babylon_practice_contract::{OrganizerChoice, OrganizerRefusal};
use bevy::prelude::*;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Government";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Who holds the county, what law is in force over us, and what can our seats do this period?";

/// Whether the board offers the reading: a government page of the viewed period.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    client.campaign == Some(*session.campaign.as_uuid())
        && client
            .government
            .as_ref()
            .is_some_and(|page| page.period == session.viewed_tick)
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the
/// board's control that opens it, and, while it is open at the live period, moving a bill.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::Government) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(OrganizerChoice::MoveBill { .. })
            if open == OrganizerInspector::Government =>
        {
            Some(super::strike_fund::live_view(client, session).is_some())
        }
        _ => None,
    }
}

/// The body of the reading.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let (page, shown) = match government_read::page(client, session, view_shown, god_mode) {
        Ok(found) => found,
        Err(words) => return words,
    };
    let ours = client.view_in(session).map(|view| view.actor_id);
    let names = Names::of(page, ours, client.county_review.as_ref());
    let mut text = format!(
        "{QUESTION}\n\nRead at period {} · {}",
        page.period,
        shown.badge()
    );
    words::seats(&mut text, page, names);
    words::law(&mut text, page);
    words::business(&mut text, page, names);
    words::election_law(&mut text, page);
    let seats = page
        .campaign
        .as_ref()
        .map_or(&[][..], |book| book.seats.as_slice());
    if seats.is_empty() {
        text.push_str("\n\nOUR SEATS · none. Moving a bill needs a seat.");
    } else {
        let _ = write!(
            text,
            "\n\nOUR SEATS · {} · a bill moved now is voted next period and, passed, in force the period after",
            seats
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        );
        let _ = write!(text, "\n{}", words::our_bill(page, seats.len()));
    }
    words::ledger(&mut text, page);
    text
}

/// The reading's controls: moving each bill of our programme, at the live period.
pub(super) fn controls(client: &OrganizerClient, session: &ObserverSession) -> Vec<Control> {
    let (Some(view), Some(page)) = (
        super::strike_fund::live_view(client, session),
        client.government.as_ref(),
    ) else {
        return Vec::new();
    };
    let bills = campaign::programme_bills(page);
    if bills.is_empty() {
        return vec![Control {
            label:
                "Move a bill · we have pledged no bill: declare a campaign with a programme first."
                    .into(),
            choice: None,
        }];
    }
    bills
        .into_iter()
        .map(|bill| {
            let choice = OrganizerChoice::MoveBill { bill };
            let refusal = campaign::refusal(client, view, choice);
            let label = format!(
                "Move a bill · {} · {} hours",
                words::bill_words(bill),
                view.contact_hours
            );
            Control::act(label, choice, refusal)
        })
        .collect()
}

/// One control: its words, with the refusal by name where the contract would refuse it, and the
/// act it drafts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Control {
    pub(super) label: String,
    pub(super) choice: Option<OrganizerChoice>,
}

impl Control {
    /// An act's control, with the refusal by name where the contract would refuse it.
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
}

/// The panel that holds the reading's controls.
#[derive(Component, Default)]
pub(super) struct GovernmentRows {
    shown: Option<Vec<Control>>,
}

/// The panel of controls, empty until a view and a page are held.
pub(super) fn spawn_rows(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Government),
        GovernmentRows::default(),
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

/// Rebuilds the controls when what they would say changes.
pub(super) fn sync_rows(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut panels: Query<(Entity, &mut GovernmentRows)>,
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
        .query_filtered::<Entity, With<GovernmentRows>>()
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
