//! The world abroad as cards: one sentence, a freight ticket for each region that can break away or has, and the
//! rules of it in boxes. The reading under them holds the figures of life at home.

use super::abroad::{self, Hold, RegionCard, Shown};
use super::ui::{self, DetailControls};
use super::{board, OrganizerClient, OrganizerInspector};
use super::{region_names, rule_boxes};
use crate::class_graph::read::ClassGraphReading;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::glance::named;
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::tooltip::{self, Composed, Span};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{
    CardMotion, Pose, TooltipAnchor, TooltipBodyRequested, TooltipKey, TooltipSystems,
};
use babylon_interface::theme::{
    CardStock, ColorToken, Glyph, InterfaceFonts, PrintedStock, SheetLight, Theme,
};
use bevy::prelude::*;

/// The width of a card: three stand in a row.
const WIDTH: f32 = 300.0;

/// What leads the names of the other regions.
const OTHERS: &str = "Held by their own owners, so none of them breaks away:";

const REGION: &str = "abroad/region/";
const RULE: &str = "abroad/rule/";

/// The head of the board, laid again when what it shows changes.
#[derive(Component, Default)]
pub(super) struct Head {
    laid: Option<Shown>,
}

/// Spawns the empty head above the reading, once.
pub(super) fn spawn(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::Abroad),
        Head::default(),
    ));
}

fn lay(
    position: Navigation,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    classes: Option<Res<ClassGraphReading>>,
    mut heads: Query<(Entity, &mut Head)>,
    mut commands: Commands,
) {
    if position.inspector() != OrganizerInspector::Abroad {
        return;
    }
    let shown = abroad::shown(&client, &session, classes.as_deref());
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

fn lay_head(head: &mut ChildSpawnerCommands, shown: &Shown) {
    head.spawn(ui::text(abroad::QUESTION, 14.0, theme::GRAY));
    head.spawn(ui::text(&shown.lead, 25.0, theme::PAPER))
        .insert(ObserverFontRole::Display);
    rule_boxes::headings(head, RULE, abroad::RULES);
    head.spawn(ui::row()).with_children(|cards| {
        for (at, card) in shown.cards.iter().enumerate() {
            ticket(cards, at, card);
        }
    });
    if !shown.others.is_empty() {
        region_names::lay(head, OTHERS, &shown.others);
    }
}

/// A region as the ticket of its freight: whole while it is held, stamped once it is away.
fn ticket(cards: &mut ChildSpawnerCommands, at: usize, card: &RegionCard) {
    let stamp = match card.hold {
        Hold::Held => None,
        Hold::Free => Some("FREE"),
        Hold::Shut => Some("SHUT"),
    };
    cards
        .spawn((
            lay_out::printed(
                lay_out::wide(lay_out::upright(lay_out::file(2.0), 118.0), WIDTH),
                CardStock::Ticket,
            ),
            PrintedStock {
                stock: CardStock::Ticket,
                light: if stamp.is_some() {
                    SheetLight::Lit
                } else {
                    SheetLight::Shaded
                },
            },
            TooltipAnchor(TooltipKey::new(format!("{REGION}{at}"))),
            Name::new(card.name.clone()),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|sheet| {
            sheet.spawn(lay_out::rank(8.0)).with_children(|top| {
                top.spawn(board::glyph(
                    if card.hold == Hold::Free {
                        Glyph::Flag
                    } else {
                        Glyph::Crate
                    },
                    24.0,
                ));
                let mut name = top.spawn(ui::text(&card.name, 18.0, theme::PRINT));
                name.insert(ObserverFontRole::Display);
                if let Some(names) = region_names::names(card.region) {
                    name.insert(named::on_paper(names));
                }
            });
            for line in &card.lines {
                sheet.spawn(ui::text(line, 14.0, theme::PRINT));
            }
            if let Some(stamp) = stamp {
                sheet
                    .spawn((
                        // In the lower corner, off the longest names.
                        lay_out::pinned_low(lay_out::file(0.0), 14.0),
                        CardMotion::lying(Pose::FLAT.turned(-8.0)),
                        Pickable::IGNORE,
                    ))
                    .with_children(|mark| {
                        mark.spawn(ui::text(stamp, 24.0, theme::play(ColorToken::PrintRed)))
                            .insert(ObserverFontRole::Display);
                    });
            }
        });
}

/// What the box of `key` tells: the figures behind a card, or a rule.
fn told(key: &TooltipKey, shown: Option<&Shown>) -> Option<Composed> {
    let Some(at) = key.as_str().strip_prefix(REGION) else {
        return rule_boxes::told(key, RULE, abroad::RULES);
    };
    let card = shown?.cards.get(at.parse::<usize>().ok()?)?;
    Some(Composed {
        heading: card.name.clone(),
        lines: card
            .figures
            .iter()
            .map(|line| vec![Span::Words(line.clone())])
            .collect(),
    })
}

fn fill_bodies(
    mut commands: Commands,
    mut requests: MessageReader<TooltipBodyRequested>,
    heads: Query<&Head>,
    theme: Res<Theme>,
    fonts: Res<InterfaceFonts>,
) {
    for request in requests.read() {
        let shown = heads.iter().find_map(|head| head.laid.as_ref());
        if let Some(composed) = told(&request.key, shown) {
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
