//! Tooltips for what an organizer meets: its own organization, its partners, its workplace,
//! City PD, the strike and the county (PER-413).
//!
//! A tooltip reads only the organizer's in-memory view of the committed period, so it opens at
//! once. What it shows is what the organization knows: the view is the known-only projection.
//! A link inside a tooltip is an anchor for the next tooltip; a click on it opens the reading that
//! stands for its page until the wiki has a page of that kind.

use std::fmt::Write as _;

use babylon_interface::kit::{
    self, AnchorReach, TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipPageRequested,
    TooltipSystems,
};
use babylon_interface::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle};
use babylon_practice_contract::{OrganizerAidKind, OrganizerStrikeCall, OrganizerView};
use bevy::prelude::{
    App, Changed, Commands, Entity, IntoScheduleConfigs, MessageReader, MessageWriter, Query, Res,
    Text, Update,
};

use super::county::Standing;
use super::presentation;
use super::scene::OrganizerSubject;
use super::strike_sites;
use super::ui::{ActionButton, OrganizerAction};
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;

/// What a tooltip stands for: one of the organizer's subjects, or a body it meets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tip {
    /// A subject drawn on the organizer's board.
    Subject(OrganizerSubject),
    /// City PD, the police of the county.
    CityPd,
    /// The stoppage called at the organization's workplace.
    Strike,
    /// The county and its review of relief.
    County,
}

const PREFIX: &str = "organizer/";

impl Tip {
    /// The tooltip key that spells this tip.
    pub(super) fn key(self) -> TooltipKey {
        let spelled = match self {
            Self::Subject(subject) => {
                let (kind, id) = match subject {
                    OrganizerSubject::Collective(id) => ("collective", id),
                    OrganizerSubject::AidPartner(id) => ("aid-partner", id),
                    OrganizerSubject::Contributor(id) => ("contributor", id),
                    OrganizerSubject::WorkplaceCommittee(id) => ("committee", id),
                    OrganizerSubject::NeighborhoodGroup(id) => ("neighborhood", id),
                    OrganizerSubject::Workplace(id) => ("workplace", id),
                };
                format!("{PREFIX}{kind}/{id}")
            }
            Self::CityPd => format!("{PREFIX}city-pd"),
            Self::Strike => format!("{PREFIX}strike"),
            Self::County => format!("{PREFIX}county"),
        };
        TooltipKey::new(spelled)
    }

    /// The tip a key spells, or `None` for a key this module did not write.
    pub(super) fn from_key(key: &TooltipKey) -> Option<Self> {
        let rest = key.as_str().strip_prefix(PREFIX)?;
        match rest {
            "city-pd" => return Some(Self::CityPd),
            "strike" => return Some(Self::Strike),
            "county" => return Some(Self::County),
            _ => {}
        }
        let (kind, id) = rest.split_once('/')?;
        let id: u64 = id.parse().ok()?;
        let subject = match kind {
            "collective" => OrganizerSubject::Collective(id),
            "aid-partner" => OrganizerSubject::AidPartner(id),
            "contributor" => OrganizerSubject::Contributor(id),
            "committee" => OrganizerSubject::WorkplaceCommittee(id),
            "neighborhood" => OrganizerSubject::NeighborhoodGroup(id),
            "workplace" => OrganizerSubject::Workplace(id),
            _ => return None,
        };
        Some(Self::Subject(subject))
    }

    /// What a click on this tip's link opens: its reading, until the wiki has its page.
    fn page(self) -> OrganizerAction {
        match self {
            Self::Subject(subject) => OrganizerAction::SelectSubject(subject),
            Self::CityPd => OrganizerAction::Inspect(OrganizerInspector::Doctrine),
            Self::Strike => OrganizerAction::Inspect(OrganizerInspector::StrikeFund),
            Self::County => OrganizerAction::Inspect(OrganizerInspector::CountyLedger),
        }
    }
}

/// One piece of a tooltip line: words, or a link to another tip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Words(String),
    Link(Tip, String),
}

/// A composed tooltip: its heading and its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Composed {
    pub heading: String,
    pub lines: Vec<Vec<Piece>>,
}

fn words(text: impl Into<String>) -> Piece {
    Piece::Words(text.into())
}

fn line(pieces: Vec<Piece>) -> Vec<Piece> {
    pieces
}

/// Composes the tooltip for `tip` from the organizer's view of the committed period. A tip the
/// view does not hold says so and invents nothing.
pub(super) fn compose(tip: Tip, client: &OrganizerClient, session: &ObserverSession) -> Composed {
    let Some(view) = client.view_in(session) else {
        return Composed {
            heading: "Not yet known".into(),
            lines: vec![line(vec![words(
                "The organization's view of this period has not arrived.",
            )])],
        };
    };
    match tip {
        Tip::Subject(subject) => subject_tip(subject, view),
        Tip::CityPd => city_pd_tip(client, view),
        Tip::Strike => strike_tip(view),
        Tip::County => county_tip(client),
    }
}

fn subject_tip(subject: OrganizerSubject, view: &OrganizerView) -> Composed {
    match subject {
        OrganizerSubject::Collective(_) => organization_tip(view),
        OrganizerSubject::WorkplaceCommittee(id) => Composed {
            heading: presentation::partner(view, id).to_owned(),
            lines: vec![
                line(vec![
                    words("Workplace committee at "),
                    Piece::Link(
                        Tip::Subject(OrganizerSubject::Workplace(view.workplace_id)),
                        view.workplace_label.clone(),
                    ),
                ]),
                agreement_line(view, id),
            ],
        },
        OrganizerSubject::NeighborhoodGroup(id) => Composed {
            heading: presentation::partner(view, id).to_owned(),
            lines: vec![
                line(vec![words("Neighborhood group")]),
                agreement_line(view, id),
            ],
        },
        OrganizerSubject::Workplace(id) => workplace_tip(view, id),
        OrganizerSubject::AidPartner(id) => {
            let partner = view.aid_partners.iter().find(|p| p.actor_id == id);
            Composed {
                heading: presentation::partner(view, id).to_owned(),
                lines: vec![line(vec![words(match partner.map(|p| p.kind) {
                    Some(OrganizerAidKind::Local) => "Aid partner in this county",
                    Some(OrganizerAidKind::Remote) => "Aid partner outside this county",
                    None => "Not among the organization's known aid partners",
                })])],
            }
        }
        OrganizerSubject::Contributor(id) => {
            let position = view.positions.iter().find(|p| p.contributor_id == id);
            Composed {
                heading: position.map_or_else(|| format!("Contributor {id}"), |p| p.label.clone()),
                lines: position.map_or_else(
                    || {
                        vec![line(vec![words(
                            "No position of this contributor is recorded.",
                        )])]
                    },
                    |p| {
                        vec![
                            line(vec![words(format!(
                                "{} hours committed a period",
                                p.promised_hours
                            ))]),
                            line(vec![words(format!("Concern: {}", p.concern))]),
                        ]
                    },
                ),
            }
        }
    }
}

fn organization_tip(view: &OrganizerView) -> Composed {
    let promised: u64 = view.positions.iter().map(|p| p.promised_hours).sum();
    let mut lines = vec![
        line(vec![words(format!(
            "{} hours of organizing time this period",
            view.available_hours
        ))]),
        line(vec![words(format!(
            "{} contributors, {promised} hours committed a period",
            view.positions.len()
        ))]),
        line(vec![
            words("Organizing at "),
            Piece::Link(
                Tip::Subject(OrganizerSubject::Workplace(view.workplace_id)),
                view.workplace_label.clone(),
            ),
        ]),
    ];
    if let Some(doctrine) = &view.doctrine {
        lines.push(line(vec![words(format!(
            "Holds {} points of line, {} hours of upkeep a period",
            doctrine.held.len(),
            doctrine.upkeep_hours
        ))]));
    }
    if !view.state_nodes_used.is_empty() {
        lines.push(line(vec![
            Piece::Link(Tip::CityPd, "City PD".into()),
            words(format!(
                " has used {} of its methods on us",
                view.state_nodes_used.len()
            )),
        ]));
    }
    if let Some(call) = standing_call(view) {
        lines.push(line(vec![
            words("A "),
            Piece::Link(Tip::Strike, "stoppage".into()),
            words(format!(
                " is called at {}",
                strike_sites::workplace_name(view, call.workplace)
            )),
        ]));
    }
    Composed {
        heading: view.organization_label.clone(),
        lines,
    }
}

fn workplace_tip(view: &OrganizerView, id: u64) -> Composed {
    if id != view.workplace_id {
        return Composed {
            heading: presentation::partner(view, id).to_owned(),
            lines: vec![line(vec![words(
                "A workplace the organization does not organize.",
            )])],
        };
    }
    let report = presentation::situation(view, id, view.period);
    let first = report.lines().next().unwrap_or_default().to_owned();
    let mut lines = vec![
        line(vec![
            words("Committee: "),
            Piece::Link(
                Tip::Subject(OrganizerSubject::WorkplaceCommittee(
                    view.workplace_partner_id,
                )),
                view.workplace_partner_label.clone(),
            ),
        ]),
        line(vec![words(first)]),
    ];
    if standing_call(view).is_some_and(|call| call.workplace.is_none()) {
        lines.push(line(vec![
            words("A "),
            Piece::Link(Tip::Strike, "stoppage".into()),
            words(" is called here"),
        ]));
    }
    Composed {
        heading: view.workplace_label.clone(),
        lines,
    }
}

fn agreement_line(view: &OrganizerView, partner: u64) -> Vec<Piece> {
    let agreement = view.agreements.iter().find(|agreement| {
        agreement.partner_actor_id == partner
            && agreement.valid_from_period <= view.period
            && view.period <= agreement.valid_through_period
    });
    line(vec![words(agreement.map_or_else(
        || "No agreement in scope this period".to_owned(),
        |agreement| {
            format!(
                "Agreement in scope, periods {} to {}",
                agreement.valid_from_period, agreement.valid_through_period
            )
        },
    ))])
}

fn city_pd_tip(client: &OrganizerClient, view: &OrganizerView) -> Composed {
    let mut lines = Vec::new();
    if view.state_nodes_used.is_empty() {
        lines.push(line(vec![words(
            "City PD has used none of its methods on us that we know of.",
        )]));
    }
    for used in &view.state_nodes_used {
        lines.push(line(vec![words(format!(
            "{} · since period {}",
            super::doctrine::node_name(&used.node),
            used.first_period
        ))]));
    }
    let visits = client.city_pd_encounters.len();
    if visits > 0 {
        let mut visited = format!("{visits} visit");
        if visits != 1 {
            visited.push('s');
        }
        let _ = write!(visited, " to the organization's places on record");
        lines.push(line(vec![words(visited)]));
    }
    lines.push(line(vec![
        words("Paid by "),
        Piece::Link(Tip::County, "the county".into()),
    ]));
    Composed {
        heading: "City PD".into(),
        lines,
    }
}

/// The call that stands, where one does: at our own workplace or at another of our members'.
fn standing_call(view: &OrganizerView) -> Option<OrganizerStrikeCall> {
    view.strike.and_then(|strike| strike.call)
}

fn strike_tip(view: &OrganizerView) -> Composed {
    let Some(call) = standing_call(view) else {
        return Composed {
            heading: "Stoppage".into(),
            lines: vec![line(vec![words("No stoppage is called.")])],
        };
    };
    let name = strike_sites::workplace_name(view, call.workplace);
    let place = if call.workplace.is_none() {
        Piece::Link(
            Tip::Subject(OrganizerSubject::Workplace(view.workplace_id)),
            name,
        )
    } else {
        words(name)
    };
    let mut lines = vec![
        line(vec![
            words("Called at "),
            place,
            words(format!(" in period {}", call.called_period)),
        ]),
        line(vec![words(format!(
            "Asks {} more pay",
            presentation::asked_percent(call.asked_steps)
        ))]),
    ];
    // The notice's pay is what our people earn at our own workplace, so it answers only a call there.
    let own_pay = view
        .strike
        .and_then(|strike| strike.pay)
        .filter(|_| call.workplace.is_none());
    if let Some(pay) = own_pay {
        lines.push(line(vec![words(format!(
            "Pay now {} an hour, {} member hours a period",
            human_numbers::currency(i128::from(pay.rate_micros_per_hour)),
            human_numbers::grouped(u128::from(pay.member_hours))
        ))]));
    }
    Composed {
        heading: "Stoppage".into(),
        lines,
    }
}

fn county_tip(client: &OrganizerClient) -> Composed {
    let Some(county) = client.county_review.as_ref() else {
        return Composed {
            heading: "The county".into(),
            lines: vec![line(vec![words("This campaign has no county review.")])],
        };
    };
    let standing = match super::county::standing(county) {
        Some(Standing::EveryUnit) => "paid every listed household unit",
        Some(Standing::SomeUnits) => "paid some listed household units",
        Some(Standing::NoUnit) => "paid no listed household unit",
        None => "has not sat yet",
    };
    Composed {
        heading: county.administration_label.clone(),
        lines: vec![
            line(vec![words(format!("Its last relief session {standing}"))]),
            line(vec![
                words("Pays "),
                Piece::Link(Tip::CityPd, "City PD".into()),
            ]),
        ],
    }
}

/// Gives every board control that selects a subject a tooltip for that subject.
fn anchor_subject_controls(
    mut commands: Commands,
    controls: Query<(Entity, &ActionButton), Changed<ActionButton>>,
) {
    for (entity, button) in &controls {
        match button.0 {
            OrganizerAction::SelectSubject(subject) => {
                commands
                    .entity(entity)
                    .insert(TooltipAnchor(Tip::Subject(subject).key()));
            }
            _ => {
                commands.entity(entity).remove::<TooltipAnchor>();
            }
        }
    }
}

/// Fills each opened box this module's keys ask for.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    client: Res<OrganizerClient>,
    session: Option<Res<ObserverSession>>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    let Some(session) = session else {
        return;
    };
    for request in requests.read() {
        let Some(tip) = Tip::from_key(&request.key) else {
            continue;
        };
        let composed = compose(tip, &client, &session);
        spawn_body(&mut commands, *theme, &fonts, request.body, &composed);
    }
}

fn spawn_body(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    body: Entity,
    composed: &Composed,
) {
    commands.entity(body).with_child(text::text(
        &theme,
        fonts,
        TypeStyle::BodyStrong,
        ColorToken::Ink,
        &composed.heading,
    ));
    for pieces in &composed.lines {
        let row = kit::tooltip_line(commands);
        for piece in pieces {
            let shown = match piece {
                Piece::Words(shown) => commands.spawn(text::text(
                    &theme,
                    fonts,
                    TypeStyle::BodySm,
                    ColorToken::InkMuted,
                    shown,
                )),
                Piece::Link(tip, shown) => commands.spawn((
                    text::text(
                        &theme,
                        fonts,
                        TypeStyle::BodySmStrong,
                        ColorToken::Gold,
                        shown,
                    ),
                    TooltipAnchor(tip.key()),
                )),
            }
            .id();
            commands.entity(row).add_child(shown);
        }
        commands.entity(body).add_child(row);
    }
}

/// A link in the last box reads as a page link: the kit marks it, and the arrow says so.
fn mark_page_links(mut texts: Query<(&mut Text, &AnchorReach), Changed<AnchorReach>>) {
    for (mut shown, reach) in &mut texts {
        let arrow = " \u{203a}";
        let has = shown.0.ends_with(arrow);
        match reach {
            AnchorReach::Page if !has => shown.0.push_str(arrow),
            AnchorReach::NextBox if has => {
                let kept = shown.0.len() - arrow.len();
                shown.0.truncate(kept);
            }
            _ => {}
        }
    }
}

/// A click on a link inside a box opens what stands for its page.
fn open_pages(
    mut pages: MessageReader<TooltipPageRequested>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    for page in pages.read() {
        if let Some(tip) = Tip::from_key(&page.key) {
            actions.write(tip.page());
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (
            anchor_subject_controls.before(TooltipSystems::Step),
            fill_bodies.after(TooltipSystems::Step),
            mark_page_links.after(TooltipSystems::Place),
            open_pages,
        ),
    );
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tests;
