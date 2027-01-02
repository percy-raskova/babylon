//! Tooltips for what an organizer meets: its own organization, its partners, its workplace,
//! City PD, the strike and the county (PER-413).
//!
//! A tooltip reads only the organizer's in-memory view of the committed period, so it opens at
//! once. What it shows is what the organization knows: the view is the known-only projection.
//! A link inside a tooltip is an anchor for the next tooltip; a click on it opens its page. City
//! PD, the stoppage, the county and the organization's own workplace have wiki pages (ADR354):
//! the link opens the page once the view names the subject, and until then what stands for it.
//! Each of their tooltips ends with a link to that page, where there is one.

use babylon_interface::kit::{
    TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipPageRequested, TooltipSystems,
};
use babylon_interface::theme::{InterfaceFonts, Theme};
use babylon_practice_contract::{
    self as contract, OrganizerAidKind, OrganizerStrikeCall, OrganizerTenantActKind, OrganizerView,
};
use bevy::prelude::{
    App, Changed, Commands, Entity, IntoScheduleConfigs, MessageReader, MessageWriter, Query, Res,
    Update,
};

use super::archive_nav::WikiWayIn;
use super::county::Standing;
use super::presentation;
use super::scene::OrganizerSubject;
use super::strike_sites;
use super::tenants;
use super::ui::{ActionButton, OrganizerAction};
use super::{archive_nav, wiki_facts, OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::tooltip::{self, Composed as Body, Span};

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
    /// What an order at a landlord's homes does (ADR430).
    Tenants(OrganizerTenantActKind),
    /// The wiki page of a subject the organizer's screen stands for.
    Page(WikiWayIn),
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
            Self::Tenants(act) => format!("{PREFIX}tenants/{}", tenants::act_word(act)),
            Self::Page(way_in) => format!("{PREFIX}page/{}", way_in_word(way_in)),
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
        if kind == "page" {
            return WikiWayIn::ALL
                .into_iter()
                .find(|way_in| way_in_word(*way_in) == id)
                .map(Self::Page);
        }
        if kind == "tenants" {
            return tenants::ACTS
                .into_iter()
                .find(|act| tenants::act_word(*act) == id)
                .map(Self::Tenants);
        }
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

    /// What a click on this tip's link opens; `None` where nothing stands for it. A subject of
    /// the board is selected. City PD, the stoppage, the county and the organization's own
    /// workplace open their wiki page where the view names the subject, and otherwise what
    /// stands for it: City PD has no page before a visit discloses it, a stoppage none while
    /// no call stands, the county none without a county review.
    pub(super) fn page(
        self,
        client: &OrganizerClient,
        session: &ObserverSession,
    ) -> Option<OrganizerAction> {
        let own_workplace = client
            .view_in(session)
            .map(|view| OrganizerSubject::Workplace(view.workplace_id));
        let (way_in, otherwise) = match self {
            // The business the organization organizes at has a page; any other subject of
            // the board is selected there.
            Self::Subject(subject) if Some(subject) == own_workplace => (
                WikiWayIn::Workplace,
                Some(OrganizerAction::SelectSubject(subject)),
            ),
            Self::Subject(subject) => return Some(OrganizerAction::SelectSubject(subject)),
            Self::Tenants(_) => return Some(OrganizerAction::Inspect(OrganizerInspector::Tenants)),
            Self::Page(WikiWayIn::Workplace) => (
                WikiWayIn::Workplace,
                own_workplace.map(OrganizerAction::SelectSubject),
            ),
            Self::CityPd | Self::Page(WikiWayIn::Agency) => (
                WikiWayIn::Agency,
                Some(OrganizerAction::Inspect(OrganizerInspector::Doctrine)),
            ),
            Self::Strike | Self::Page(WikiWayIn::Stoppage) => (
                WikiWayIn::Stoppage,
                Some(OrganizerAction::Inspect(OrganizerInspector::StrikeFund)),
            ),
            Self::County | Self::Page(WikiWayIn::County) => (
                WikiWayIn::County,
                Some(OrganizerAction::Inspect(OrganizerInspector::CountyLedger)),
            ),
        };
        if archive_nav::wiki_page(way_in, client, session).is_some() {
            Some(OrganizerAction::OpenWikiPage(way_in))
        } else {
            otherwise
        }
    }

    /// The tip a board control opens on hover: its subject, or the county for each of the
    /// county's four readings.
    fn of_control(action: OrganizerAction) -> Option<Self> {
        match action {
            OrganizerAction::SelectSubject(subject) => Some(Self::Subject(subject)),
            OrganizerAction::Inspect(
                OrganizerInspector::CountyLedger
                | OrganizerInspector::CountyRoster
                | OrganizerInspector::CountySession
                | OrganizerInspector::FoodRun,
            ) => Some(Self::County),
            OrganizerAction::Choose(choice) => {
                contract::tenant_act(choice).map(|act| Self::Tenants(act.kind))
            }
            _ => None,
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
        Tip::Subject(subject) => {
            let own = subject == OrganizerSubject::Workplace(view.workplace_id);
            let composed = subject_tip(subject, view);
            if own {
                with_page_link(composed, WikiWayIn::Workplace, client, session)
            } else {
                composed
            }
        }
        Tip::CityPd => with_page_link(
            city_pd_tip(client, view),
            WikiWayIn::Agency,
            client,
            session,
        ),
        Tip::Strike => with_page_link(strike_tip(view), WikiWayIn::Stoppage, client, session),
        Tip::County => with_page_link(county_tip(client), WikiWayIn::County, client, session),
        Tip::Tenants(act) => {
            let (heading, lines) = tenants::act_rule(act);
            Composed {
                heading: heading.into(),
                lines: lines.iter().map(|told| line(vec![words(*told)])).collect(),
            }
        }
        Tip::Page(way_in) => page_tip(way_in, client, session),
    }
}

/// The word that spells a way-in inside a tooltip key.
const fn way_in_word(way_in: WikiWayIn) -> &'static str {
    match way_in {
        WikiWayIn::Agency => "agency",
        WikiWayIn::Stoppage => "stoppage",
        WikiWayIn::County => "county",
        WikiWayIn::Workplace => "workplace",
    }
}

/// `composed` with a last line that links the subject's wiki page, where the view names one.
fn with_page_link(
    mut composed: Composed,
    way_in: WikiWayIn,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Composed {
    if archive_nav::wiki_page(way_in, client, session).is_some() {
        composed.lines.push(line(vec![
            words("Its record: "),
            Piece::Link(Tip::Page(way_in), "the wiki page".into()),
        ]));
    }
    composed
}

/// The tooltip of a wiki page link: what the page holds, or that there is none yet.
fn page_tip(way_in: WikiWayIn, client: &OrganizerClient, session: &ObserverSession) -> Composed {
    let Some(page) = archive_nav::wiki_page(way_in, client, session) else {
        return Composed {
            heading: "No wiki page yet".into(),
            lines: vec![line(vec![words(match way_in {
                WikiWayIn::Agency => "City PD has a page once a visit of it is on our record.",
                WikiWayIn::Stoppage => "A stoppage has a page while its call stands.",
                WikiWayIn::County => "The county has a page in a campaign with a county review.",
                WikiWayIn::Workplace => "The view names no workplace of ours.",
            })])],
        };
    };
    let holds = match way_in {
        WikiWayIn::Agency => {
            "What City PD has done to us: the methods it has used on us, its visits and the members it holds."
        }
        WikiWayIn::Stoppage => "What we asked, where, and whether we can hold out.",
        WikiWayIn::County => "The county's record, and who gained and lost work there.",
        WikiWayIn::Workplace => "The business's record: its people, its accounts and its sites.",
    };
    Composed {
        heading: page.label().map_or_else(
            || "The county's wiki page".to_owned(),
            |label| format!("Wiki page: {label}"),
        ),
        lines: vec![
            line(vec![words(holds)]),
            line(vec![words("Click to open it.")]),
        ],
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
                    || vec![line(vec![words("We don't know where they stand.")])],
                    |p| {
                        vec![
                            line(vec![words(format!(
                                "{} committed a period",
                                hours(p.promised_hours)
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
            "{} of organizing time this period",
            hours(view.available_hours)
        ))]),
        line(vec![words(format!(
            "{}, {} committed a period",
            tooltip::counted(view.positions.len() as u128, "contributor", "contributors"),
            hours(promised)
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
            "Holds {} of line, {} of upkeep a period",
            tooltip::counted(doctrine.held.len() as u128, "point", "points"),
            hours(doctrine.upkeep_hours)
        ))]));
    }
    if !view.state_nodes_used.is_empty() {
        lines.push(line(vec![
            Piece::Link(Tip::CityPd, "City PD".into()),
            words(format!(
                " has used {} on us",
                tooltip::counted(view.state_nodes_used.len() as u128, "method", "methods")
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
    // The visits the view discloses, as the agency's wiki page lists them.
    let visits = wiki_facts::visits(client, view).count();
    if visits > 0 {
        lines.push(line(vec![words(format!(
            "{} to the organization's places on record",
            tooltip::counted(visits as u128, "visit", "visits")
        ))]));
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
            "Pay now {} an hour, {} a period",
            human_numbers::money(i128::from(pay.rate_micros_per_hour)),
            tooltip::counted(pay.member_hours.into(), "member hour", "member hours")
        ))]));
    }
    for call in &view.strike_spread {
        lines.push(line(vec![words(format!(
            "Spread to {} in period {}, asking {} more pay",
            strike_sites::workplace_name(view, call.workplace),
            call.called_period,
            presentation::asked_percent(call.asked_steps)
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

/// A count of hours with its noun.
fn hours(count: u64) -> String {
    tooltip::counted(count.into(), "hour", "hours")
}

/// Gives every board control that stands for a subject a tooltip of it: a control that selects
/// a subject, each of the county's four readings, and each order at a landlord's homes.
fn anchor_subject_controls(
    mut commands: Commands,
    controls: Query<(Entity, &ActionButton), Changed<ActionButton>>,
) {
    for (entity, button) in &controls {
        match Tip::of_control(button.0) {
            Some(tip) => {
                commands.entity(entity).try_insert(TooltipAnchor(tip.key()));
            }
            None => {
                commands.entity(entity).try_remove::<TooltipAnchor>();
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
        tooltip::spawn_body(
            &mut commands,
            *theme,
            &fonts,
            request.body,
            &composed.shown(),
        );
    }
}

impl Composed {
    /// The tooltip as the client's shared body takes it: each link by its key.
    fn shown(&self) -> Body {
        Body {
            heading: self.heading.clone(),
            lines: self
                .lines
                .iter()
                .map(|pieces| {
                    pieces
                        .iter()
                        .map(|piece| match piece {
                            Piece::Words(shown) => Span::Words(shown.clone()),
                            Piece::Link(tip, shown) => Span::Link {
                                key: tip.key(),
                                words: shown.clone(),
                            },
                        })
                        .collect()
                })
                .collect(),
        }
    }
}

/// A click on a link inside a box opens its page, or what stands for it.
fn open_pages(
    mut pages: MessageReader<TooltipPageRequested>,
    client: Res<OrganizerClient>,
    session: Option<Res<ObserverSession>>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    let Some(session) = session else {
        return;
    };
    for page in pages.read() {
        let action = Tip::from_key(&page.key).and_then(|tip| tip.page(&client, &session));
        if let Some(action) = action {
            actions.write(action);
        }
    }
}

pub(super) fn install(app: &mut App) {
    tooltip::install(app);
    app.add_systems(
        Update,
        (
            anchor_subject_controls.before(TooltipSystems::Step),
            fill_bodies.after(TooltipSystems::Step),
            open_pages,
        ),
    );
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tests;
