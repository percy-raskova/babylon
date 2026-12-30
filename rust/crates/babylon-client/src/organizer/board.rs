//! Composition of the native organizer workspace.
use super::scene::OrganizerSubject;
use super::ui::{
    self, ActionButton, DetailControls, OrganizerAction, OrganizerRoot, SceneDetail, SceneEvidence,
    SceneRoot, Scope, TextPart,
};
use super::workspace;
use super::workspace::ALL_PRACTICES;
use super::workspace_copy::{self as copy, Bulletin, DatedLink, Destination};
use super::{presentation, OrganizerClient, OrganizerInspector};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::market::Current;
use crate::navigation::PopoverKind;
use crate::navigation::Workspace;
use crate::observer::{ObserverSession, SessionPhase};
use crate::observer_focus::ObserverFocusTarget;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::{ObserverCommand, ObserverFontRole};
use crate::production::ProductionCommand;
use crate::ui::{self as widgets, Interaction};
use crate::visit_history::position::ReadingRegion;
use crate::visual_assets::{VisualAssetId, VisualAssets};
use babylon_interface::kit::{card_table as lay_out, CardCue, CardMotion, Pose};
use babylon_interface::theme::{
    CardStock, ColorToken, Glyph, PrintedGlyph, PrintedStock, SheetLight,
};
use babylon_persistence::runtime_session::OrganizerChoice;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use widgets::Stand;
use workspace::ChoiceAvailability;

use crate::observer_theme::{PRINT, PRINT_RED as RUST};

#[derive(Component)]
pub(crate) struct Overlay;
#[derive(Component)]
struct Portrait(Option<VisualAssetId>);
#[derive(Component)]
pub(super) struct ChoicePair;
#[derive(Component)]
pub(crate) struct DecisionDeck;
#[derive(Component)]
pub(super) struct ComparisonCard(usize);
#[derive(Component)]
struct BulletinLinks;
/// A practice printed as a ticket, and how it stands. The ticket chosen lies in the light and stands out
/// from the others; one that cannot be taken up now is turned a little and lies in the shade.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
#[require(PrintedStock = PrintedStock { stock: CardStock::Ticket, light: SheetLight::Shaded }, CardMotion = CardMotion::lying(Pose::FLAT))]
pub(super) struct PracticeTicket(pub(super) Stand);
/// The glyph of the practice a comparison card offers.
#[derive(Component)]
struct CardGlyph(usize);
#[derive(Component)]
struct DispatchPanel;
#[derive(Component)]
struct PeriodTitle;
#[derive(Component)]
struct CardCost(usize);
#[derive(Component)]
struct CardLine {
    slot: usize,
    field: CardField,
}
#[derive(Clone, Copy)]
enum CardField {
    Title,
    Terms,
    Status,
}

/// A glyph in the ink of a printed sheet, `side` pixels square.
pub(super) fn glyph(glyph: Glyph, side: f32) -> impl Bundle {
    (
        lay_out::glyph_place(side),
        PrintedGlyph {
            glyph,
            ink: ColorToken::Print,
        },
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        Pickable::IGNORE,
    )
}

fn kicker(parent: &mut ChildSpawnerCommands, label: &str, color: Color) {
    parent
        .spawn(ui::text(label, 12.0, color))
        .insert(ObserverFontRole::Exact);
}

fn portrait(subject: OrganizerSubject) -> Option<VisualAssetId> {
    match subject {
        OrganizerSubject::Collective(_) => Some(VisualAssetId::GroupWayneCollective),
        OrganizerSubject::NeighborhoodGroup(_) => Some(VisualAssetId::GroupNeighborhoodContact),
        OrganizerSubject::WorkplaceCommittee(_) => Some(VisualAssetId::GroupWorkplaceCommittee),
        OrganizerSubject::AidPartner(_)
        | OrganizerSubject::Contributor(_)
        | OrganizerSubject::Workplace(_) => None,
    }
}

pub(super) fn thumbnail(parent: &mut ChildSpawnerCommands, subject: OrganizerSubject) {
    if let Some(id) = portrait(subject) {
        parent.spawn((
            Node {
                width: px(42),
                height: px(42),
                margin: UiRect::right(px(8)),
                flex_shrink: 0.0,
                ..default()
            },
            ImageNode::default(),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
            Portrait(Some(id)),
            Pickable::IGNORE,
        ));
    }
}

pub(super) fn spawn_workspace(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                display: Display::None,
                ..default()
            },
            OrganizerRoot,
            Pickable::IGNORE,
            ZIndex(7),
            TabGroup::new(8),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|root| {
            masthead(root);
            dossier(root);
            deck(root);
            dispatch_panel(root);
        });
}

fn masthead(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Overlay,
        Node {
            position_type: PositionType::Absolute,
            top: px(0),
            left: px(0),
            right: px(0),
            height: px(102),
            padding: UiRect::axes(px(18), px(2)),
            row_gap: px(2),
            ..ui::column()
        },
        widgets::plate(),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
    ))
    .with_children(|bar| {
        bar.spawn(Node {
            width: percent(100),
            height: px(34),
            flex_shrink: 0.0,
            column_gap: px(12),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            crate::visit_history::spawn(row);
            row.spawn((ui::text("", 22.0, theme::PAPER), TextPart::Title))
                .insert((
                    Name::new("wayne.workspace"),
                    ObserverFontRole::Display,
                    super::processing_feedback::IdleHeading,
                    Node {
                        flex_grow: 1.0,
                        min_width: px(0),
                        ..default()
                    },
                ));
            super::processing_feedback::spawn(row);
            crate::production::button(row, "World", ProductionCommand::Map);
            crate::production::button(row, crate::production::OPEN_LABEL, ProductionCommand::Open);
            crate::observer_ui::button(row, crate::classes::OPEN_LABEL, ObserverCommand::Classes);
            crate::observer_ui::button(
                row,
                crate::circulation::OPEN_LABEL,
                ObserverCommand::Circulation,
            );
            ui::button(row, "Archive", OrganizerAction::ArchiveSelection);
            crate::observer_ui::button(
                row,
                "Time",
                ObserverCommand::Disclosure(PopoverKind::TimeControls),
            );
            crate::observer_ui::button(row, "Menu", ObserverCommand::Menu);
            let advance = ui::button(row, "Advance one period", OrganizerAction::Advance);
            row.commands()
                .entity(advance)
                .insert(Name::new("wayne.advance"));
        });
        let resources = super::resource_hud::spawn(bar);
        bar.commands().entity(resources).insert(TextPart::Means);
    });
}

fn dossier(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Overlay,
        Node {
            position_type: PositionType::Absolute,
            right: px(16),
            width: percent(26),
            top: px(crate::observer_layout::UNDER_THE_BARS),
            // The dispatch panel, its foot and a gap stand below.
            bottom: px(FOOT + DISPATCH_HEIGHT + 14.0),
            padding: UiRect::all(px(12)),
            row_gap: px(6),
            ..ui::column()
        },
        widgets::plate(),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        Name::new("wayne.situation"),
    ))
    .with_children(|panel| {
        kicker(panel, "WHERE WE STAND", theme::COPPER);
        ui::spawn_scrolling_reading(panel, ReadingRegion::OrganizerWorkspace, |panel| {
            super::next_move::spawn(panel);
            panel.spawn((
                ImageNode::default(),
                DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                Portrait(None),
                Node {
                    width: percent(100),
                    aspect_ratio: Some(4.2),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            super::next_move::spawn_stakes(panel);
            panel
                .spawn((ui::text("", 16.0, theme::PAPER), SceneDetail))
                .insert(ObserverFontRole::Display);
            panel.spawn((
                ui::text("", 14.0, theme::PAPER),
                TextPart::Situation,
                ObserverFocusTarget::reading(None),
            ));
            ui::button(
                panel,
                "Offer them aid",
                OrganizerAction::PreparePartnerOffer,
            );
            panel
                .spawn((ui::row(), SceneEvidence))
                .with_children(|links| {
                    ui::button(
                        links,
                        "Read what we know of them",
                        OrganizerAction::InspectSubjectEvidence,
                    );
                });
            panel.spawn(ui::row()).with_children(|links| {
                for (label, dest) in [
                    ("Reports we have", OrganizerInspector::Evidence),
                    ("Relationships", OrganizerInspector::Relationships),
                    ("What we've done", OrganizerInspector::Receipts),
                    (super::events::TITLE, OrganizerInspector::Events),
                    ("Personal notes", OrganizerInspector::Notes),
                ] {
                    ui::button(links, label, OrganizerAction::Inspect(dest));
                }
                crate::observer_ui::button(links, "Trends", ObserverCommand::History);
            });
        });
    });
}

pub(super) fn subject_reading(scope: &Scope) -> String {
    let Some(view) = scope
        .client
        .view
        .as_ref()
        .filter(|view| view.period == scope.session.viewed_tick)
    else {
        return String::new();
    };
    let subject = scope
        .client
        .selected_subject
        .unwrap_or(OrganizerSubject::Collective(view.actor_id));
    match subject {
        OrganizerSubject::Workplace(_)
        | OrganizerSubject::WorkplaceCommittee(_)
        | OrganizerSubject::AidPartner(_) => {
            subject.report_subject(view).map_or_else(String::new, |id| {
                presentation::situation(view, id, scope.session.viewed_tick)
            })
        }
        OrganizerSubject::Contributor(id) => view
            .positions
            .iter()
            .find(|position| position.contributor_id == id)
            .map_or_else(String::new, |position| {
                format!(
                    "{} hours promised · {}",
                    position.promised_hours, position.concern
                )
            }),
        OrganizerSubject::NeighborhoodGroup(id)
            if view.standing.partner_actor_id == id && view.standing.authorized =>
        {
            format!(
                "We visit them each period, for {} organizer-hours. They decide for themselves whether to take part.",
                view.contact_hours
            )
        }
        OrganizerSubject::NeighborhoodGroup(_) => "Neighborhood work is paused.".into(),
        OrganizerSubject::Collective(_) => view.positions.first().map_or_else(
            || "No contributor statement available in this period.".into(),
            |position| {
                format!(
                    "Our members promise {} hours of their own time a period. What their households need comes first.",
                    crate::observer_ui::grouped(position.promised_hours)
                )
            },
        ),
    }
}

fn deck(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Overlay,
        DecisionDeck,
        Name::new("wayne.choices"),
        Node {
            position_type: PositionType::Absolute,
            left: px(16),
            right: percent(28),
            bottom: px(FOOT),
            padding: UiRect::all(px(12)),
            row_gap: px(6),
            ..ui::column()
        },
        widgets::sheet(),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
    ))
    .with_children(|deck| {
        deck.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(8),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(decision_controls);
        deck.spawn((ui::text("", 13.0, RUST), TextPart::ReviewAvailability));
        super::amount_editor::spawn(deck);
        deck.spawn((
            ChoicePair,
            Node {
                flex_shrink: 0.0,
                min_height: px(0),
                column_gap: px(8),
                row_gap: px(8),
                overflow: Overflow::scroll_y(),
                ..default()
            },
        ))
        .with_children(comparison_cards);
        deck.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(10),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|foot| {
            foot.spawn((ui::text("", 12.0, PRINT), TextPart::DraftStatus));
            foot.spawn((ui::text("", 13.0, PRINT), TextPart::Message))
                .insert(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    flex_shrink: 1.0,
                    min_width: px(0),
                    ..default()
                });
        });
    });
}

fn decision_controls(bar: &mut ChildSpawnerCommands) {
    bar.spawn((ui::text("", 24.0, PRINT), TextPart::ChoiceHeading))
        .insert((
            ObserverFontRole::Display,
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                ..default()
            },
        ));
    ui::button(
        bar,
        "Our routine",
        OrganizerAction::Inspect(OrganizerInspector::Direction),
    );
    ui::button(
        bar,
        "Everything we can do",
        OrganizerAction::Inspect(OrganizerInspector::Practices),
    );
    ui::button(
        bar,
        "Details",
        OrganizerAction::Inspect(OrganizerInspector::Practices),
    );
    ui::button(
        bar,
        super::closing_report::TITLE,
        OrganizerAction::Inspect(OrganizerInspector::ClosingReport),
    );
    // Beside the report: at the verdict period the player may choose to play on (ADR370).
    ui::button(
        bar,
        super::closing_report::KEEP_PLAYING,
        OrganizerAction::KeepPlaying,
    );
    let review = ui::button(bar, "Look over the plan", OrganizerAction::Review);
    bar.commands()
        .entity(review)
        .insert(Name::new("wayne.review"));
    // Beside the review: the accepted ruling waiting for the next period can be withdrawn.
    ui::button(bar, "Take it back", OrganizerAction::Withdraw);
}

fn comparison_cards(pair: &mut ChildSpawnerCommands) {
    for (i, choice) in [OrganizerChoice::Reinforce, OrganizerChoice::Hold]
        .into_iter()
        .enumerate()
    {
        pair.spawn((
            widgets::pressable(),
            PracticeTicket::default(),
            ComparisonCard(i),
            ActionButton(OrganizerAction::Choose(choice)),
            ObserverFocusTarget::action(None),
            Node {
                flex_basis: px(0),
                flex_grow: 1.0,
                flex_shrink: 0.0,
                min_width: px(0),
                padding: UiRect::axes(px(24), px(16)),
                row_gap: px(3),
                ..ui::column()
            },
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|card| {
            // The glyph stands beside the head, so no line of it runs under the glyph.
            card.spawn(lay_out::rank(12.0)).with_children(|top| {
                top.spawn(lay_out::filling(lay_out::file(3.0)))
                    .with_children(|head| {
                        head.spawn((
                            ui::text("", 12.0, PRINT),
                            CardLine {
                                slot: i,
                                field: CardField::Status,
                            },
                        ))
                        .insert(ObserverFontRole::Exact);
                        head.spawn((
                            ui::text("", 20.0, PRINT),
                            CardLine {
                                slot: i,
                                field: CardField::Title,
                            },
                        ))
                        .insert(ObserverFontRole::Display);
                    });
                top.spawn(glyph(super::action_style::glyph(choice), 40.0))
                    .insert(CardGlyph(i));
            });
            card.spawn(ui::text("Cost: ", 14.0, PRINT))
                .with_children(|line| {
                    line.spawn((
                        TextSpan::new(""),
                        CardCost(i),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            weight: FontWeight::BOLD,
                            ..default()
                        },
                        TextColor(PRINT),
                        ObserverFontRole::Body,
                    ));
                });
            card.spawn((
                ui::text("", 14.0, PRINT),
                CardLine {
                    slot: i,
                    field: CardField::Terms,
                },
            ));
        });
    }
}

/// The boards that belong together, under the heading they stand by.
type Shelf = (&'static str, &'static [(&'static str, OrganizerInspector)]);

/// The shelf of what lies past the county.
const THE_WIDER_WORLD: &str = "The wider world";

/// The way to the share market, on the shelf of the wider world. It is shut until shares have prices.
#[derive(Component)]
struct MarketDoor;

/// Every board of the organization, sorted by what a player comes for.
const SHELVES: [Shelf; 4] = [
    (
        "Our people",
        &[
            (super::meeting::TITLE, OrganizerInspector::Meeting),
            (super::doctrine::TITLE, OrganizerInspector::Doctrine),
            (super::strike_fund::TITLE, OrganizerInspector::StrikeFund),
        ],
    ),
    (
        "Who we organize",
        &[
            (
                super::organize_sites::TITLE,
                OrganizerInspector::OrganizeSites,
            ),
            (super::strike_sites::TITLE, OrganizerInspector::StrikeSites),
            (super::strike_over::TITLE, OrganizerInspector::StrikeOver),
            (super::tenants::TITLE, OrganizerInspector::Tenants),
            (super::prisons::TITLE, OrganizerInspector::Prisons),
            (super::nations::TITLE, OrganizerInspector::Nations),
            (super::off_the_books::TITLE, OrganizerInspector::OffTheBooks),
            ("Food run", OrganizerInspector::FoodRun),
        ],
    ),
    (
        "The State",
        &[
            (super::contact::TITLE, OrganizerInspector::Contact),
            (super::detention::TITLE, OrganizerInspector::Detention),
            ("Wayne hearing", OrganizerInspector::Hearing),
            (super::campaign::TITLE, OrganizerInspector::Campaign),
            (super::election_notice::TITLE, OrganizerInspector::Election),
            (super::county_vote::TITLE, OrganizerInspector::CountyVote),
            (super::government::TITLE, OrganizerInspector::Government),
        ],
    ),
    (
        THE_WIDER_WORLD,
        &[
            (super::land::TITLE, OrganizerInspector::Land),
            (super::empire::TITLE, OrganizerInspector::Empire),
            (super::abroad::TITLE, OrganizerInspector::Abroad),
            (
                super::contradictions::TITLE,
                OrganizerInspector::Contradictions,
            ),
            ("County ledger", OrganizerInspector::CountyLedger),
            ("Household roster", OrganizerInspector::CountyRoster),
            ("County session", OrganizerInspector::CountySession),
        ],
    ),
];

/// Whether `reading` is one of the boards.
pub(super) fn lists(reading: OrganizerInspector) -> bool {
    SHELVES
        .iter()
        .flat_map(|(_, boards)| *boards)
        .any(|(_, board)| *board == reading)
}

/// A heading with its boards. It goes with the last of them.
#[derive(Component)]
struct ShelfOfBoards;

fn boards(parent: &mut ChildSpawnerCommands) {
    parent.spawn(lay_out::file(6.0)).with_children(|shelves| {
        for (heading, boards) in SHELVES {
            shelves
                .spawn((lay_out::wrapping(lay_out::rank(8.0), 4.0), ShelfOfBoards))
                .with_children(|shelf| {
                    shelf.spawn(ui::text(heading, 14.0, theme::YELLOW));
                    for (label, board) in boards {
                        ui::button(shelf, label, OrganizerAction::Inspect(*board));
                    }
                    if heading == THE_WIDER_WORLD {
                        shelf
                            .spawn((lay_out::rank(0.0), MarketDoor))
                            .with_children(|door| {
                                crate::observer_ui::button(
                                    door,
                                    crate::market::OPEN_LABEL,
                                    ObserverCommand::Market,
                                );
                            });
                    }
                });
        }
    });
}

fn open_the_market_door(
    market: Option<Res<Current>>,
    mut doors: Query<&mut Node, With<MarketDoor>>,
) {
    let wanted = if market.is_some_and(|market| market.has_prices()) {
        Display::Flex
    } else {
        Display::None
    };
    for mut door in &mut doors {
        if door.display != wanted {
            door.display = wanted;
        }
    }
}

/// Every button that opens a board.
type OpensABoard = Or<(With<ActionButton>, With<MarketDoor>)>;

/// Puts a heading away while none of its boards has anything to read.
fn close_shelves(
    shelves: Query<(Entity, &Children), With<ShelfOfBoards>>,
    buttons: Query<(), OpensABoard>,
    mut nodes: Query<&mut Node>,
) {
    for (shelf, parts) in &shelves {
        let open = parts
            .iter()
            .filter(|part| buttons.contains(*part))
            .any(|part| {
                nodes
                    .get(part)
                    .is_ok_and(|node| node.display != Display::None)
            });
        let wanted = if open { Display::Flex } else { Display::None };
        if let Ok(mut node) = nodes.get_mut(shelf) {
            if node.display != wanted {
                node.display = wanted;
            }
        }
    }
}

/// How far the desk's lowest panels stand from the foot of the window: over the bar that names what is picked.
const FOOT: f32 = 12.0 + crate::glance::RISE;

/// The gap between the comparison and the map over it. On the smallest window the list on the map needs the rest.
const OVER_THE_DECK: f32 = 5.0;

/// The dispatch panel's height: the period's news, and the first boards under it.
const DISPATCH_HEIGHT: f32 = 310.0;

fn dispatch_panel(root: &mut ChildSpawnerCommands) {
    root.spawn((
        Overlay,
        DispatchPanel,
        Node {
            position_type: PositionType::Absolute,
            right: px(16),
            bottom: px(FOOT),
            width: percent(26),
            height: px(DISPATCH_HEIGHT),
            max_height: px(DISPATCH_HEIGHT),
            padding: UiRect::all(px(13)),
            row_gap: px(6),
            ..ui::column()
        },
        widgets::plate(),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
    ))
    .with_children(|panel| {
        panel
            .spawn((ui::text("", 23.0, theme::PAPER), PeriodTitle))
            .insert(ObserverFontRole::Display);
        // The boards stand in the reading with the period's news, so a panel of any height scrolls to every one of them.
        ui::spawn_scrolling_reading(panel, ReadingRegion::OrganizerDispatch, |reading| {
            reading.spawn((
                ui::text("", 15.0, theme::PAPER),
                TextPart::Aftermath,
                ObserverFocusTarget::reading(None),
            ));
            reading.spawn((ui::row(), BulletinLinks));
            boards(reading);
        });
    });
}

pub(super) fn all_practices(body: &mut ChildSpawnerCommands) {
    body.spawn((ui::column(), DetailControls(OrganizerInspector::Practices)))
        .with_children(|list| {
            // The dispatch's boards stand under the period's news, so the page of what we can do opens on them.
            boards(list);
            list.spawn(lay_out::spread(14.0)).with_children(|tickets| {
                for choice in ALL_PRACTICES {
                    ui::spawn_approach(tickets, choice);
                }
            });
        });
}

fn paint_cards(
    scope: Scope,
    mut cards: Query<(
        &ComparisonCard,
        &mut ActionButton,
        Ref<Interaction>,
        &mut PracticeTicket,
    )>,
    mut glyphs: Query<(&CardGlyph, &mut PrintedGlyph)>,
    mut texts: Query<(&CardLine, &mut Text)>,
    mut costs: Query<(&CardCost, &mut TextSpan)>,
) {
    if scope.view.scene(scope.session.organizer_enabled) != Workspace::Organizer {
        return;
    }
    if !(scope.client.is_changed()
        || scope.session.is_changed()
        || scope.view.is_changed()
        || cards
            .iter()
            .any(|(_, _, interaction, _)| interaction.is_changed()))
    {
        return;
    }
    let choices = workspace::comparison(&scope.client, &scope.session);
    for (slot, mut button, _, mut ticket) in &mut cards {
        if let Some(choices) = &choices {
            let choice = &choices.alternatives[slot.0];
            button.set_if_neq(ActionButton(OrganizerAction::Choose(choice.choice)));
            let stand = if choice.choice == choices.draft_choice {
                Stand::Chosen
            } else if choice.availability == ChoiceAvailability::Reviewable {
                Stand::Ready
            } else {
                Stand::Shut
            };
            ticket.set_if_neq(PracticeTicket(stand));
            for (of, mut printed) in &mut glyphs {
                let glyph = super::action_style::glyph(choice.choice);
                if of.0 == slot.0 && printed.glyph != glyph {
                    printed.glyph = glyph;
                }
            }
        }
    }
    let deck = choices.as_ref().zip(scope.client.view.as_ref());
    for (slot, mut span) in &mut costs {
        let value = deck.map_or_else(String::new, |(choices, view)| {
            copy::terms(view, &choices.alternatives[slot.0])
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("Cost: ")
                .to_owned()
        });
        if span.0 != value {
            span.0 = value;
        }
    }
    for (field, mut value) in &mut texts {
        let next = deck.map_or_else(
            || match field.field {
                CardField::Status => "NOT KNOWN YET".into(),
                CardField::Title => {
                    if scope.session.viewed_tick == scope.session.durable_tick {
                        "Reading what we can do…".into()
                    } else {
                        "What we could do then is not kept".into()
                    }
                }
                CardField::Terms => String::new(),
            },
            |(choices, view)| {
                let term = &choices.alternatives[field.slot];
                match field.field {
                    CardField::Title => term.title.clone(),
                    CardField::Terms => copy::terms(view, term)
                        .lines()
                        .skip(1)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    CardField::Status => {
                        let ours = term.choice == choices.draft_choice;
                        let status = if ours { "OUR PLAN" } else { "OR INSTEAD" };
                        let standing = match term.availability {
                            // Only the plan is set; the other card is what it was chosen over.
                            ChoiceAvailability::OtherSet { .. } => "The other is set".to_owned(),
                            availability if ours => copy::plan_standing(availability, term.choice),
                            availability => copy::availability(availability),
                        };
                        format!("{status}   /   {standing}")
                    }
                }
            },
        );
        value.set_if_neq(Text::new(next));
    }
}

type MovedTickets = Or<(
    Changed<Interaction>,
    Changed<PracticeTicket>,
    Changed<ActionButton>,
)>;

type LaidTicket = (
    &'static Interaction,
    &'static PracticeTicket,
    &'static ActionButton,
    &'static mut PrintedStock,
    &'static mut CardMotion,
    &'static mut Node,
    Has<ComparisonCard>,
);

/// Lays each ticket as it stands: lit and lifted under the pointer, lit and forward when it is chosen.
fn lay_tickets(mut tickets: Query<LaidTicket, MovedTickets>, mut commands: Commands) {
    for (interaction, ticket, button, mut printed, mut motion, mut node, drafted) in &mut tickets {
        let shut = ticket.0 == Stand::Shut;
        let chosen = ticket.0 == Stand::Chosen;
        let under = !shut && *interaction != Interaction::None;
        let light = if chosen || under {
            SheetLight::Lit
        } else {
            SheetLight::Shaded
        };
        let stock = match button.0 {
            // The period's own work is drawn up on tickets, whatever it is.
            OrganizerAction::Choose(choice) if !drafted => super::action_style::stock(choice),
            _ => printed.stock,
        };
        if printed.stock != stock {
            node.padding = stock.panel_margins();
        }
        printed.set_if_neq(PrintedStock { stock, light });
        let lifted = Pose::FLAT.at(0.0, -4.0);
        let pose = match (shut, chosen, *interaction) {
            (true, ..) => Pose::FLAT.turned(-0.4),
            (_, _, Interaction::Pressed) => Pose::FLAT.at(0.0, 2.0),
            (_, _, Interaction::Hovered) => lifted,
            (_, true, Interaction::None) => Pose::FLAT.at(0.0, -2.0),
            _ => Pose::FLAT,
        };
        if pose == lifted && motion.destination() != lifted {
            commands.trigger(CardCue::Lifted);
        }
        motion.send(pose);
    }
}

/// The two cards of agitation take the hexes the view names (PER-56). A card is built before any view
/// arrives, so its control and its two lines hold a place number until this gives them the campaign's hex.
/// They hold the number again when a view without agitation terms replaces that one.
fn site_agitation_cards(
    client: Res<OrganizerClient>,
    mut held: Local<Option<[u64; 2]>>,
    mut buttons: Query<&mut ActionButton>,
    mut parts: Query<&mut TextPart>,
) {
    if !client.is_changed() && !buttons.iter_mut().any(|button| button.is_added()) {
        return;
    }
    let places = workspace::agitation_sites(None);
    let from = held.unwrap_or(places);
    let to = workspace::agitation_sites(client.view.as_ref());
    let moved = |choice: OrganizerChoice| match choice {
        OrganizerChoice::Agitate { site } => (0..places.len())
            .find(|place| site != to[*place] && (site == places[*place] || site == from[*place]))
            .map(|place| OrganizerChoice::Agitate { site: to[place] }),
        _ => None,
    };
    for mut button in &mut buttons {
        if let OrganizerAction::Choose(choice) = button.0 {
            if let Some(next) = moved(choice) {
                button.0 = OrganizerAction::Choose(next);
            }
        }
    }
    for mut part in &mut parts {
        match *part {
            TextPart::Approach(choice) => {
                if let Some(next) = moved(choice) {
                    *part = TextPart::Approach(next);
                }
            }
            TextPart::ChoiceMarker(choice) => {
                if let Some(next) = moved(choice) {
                    *part = TextPart::ChoiceMarker(next);
                }
            }
            _ => {}
        }
    }
    *held = Some(to);
}

/// A complete campaign offers no choice: the deck shows its closing report in place of the cards
/// (ADR341 D3).
fn close_cards(session: Res<ObserverSession>, mut cards: Query<&mut Node, With<ComparisonCard>>) {
    let display = if session.phase == SessionPhase::Complete {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut cards {
        if node.display != display {
            node.display = display;
        }
    }
}

#[derive(Component)]
struct HistoryLinks;

pub(super) fn history_links(parent: &mut ChildSpawnerCommands) {
    parent.spawn((ui::row(), HistoryLinks));
}

fn paint_history_links(
    scope: Scope,
    mut commands: Commands,
    regions: Query<Entity, With<HistoryLinks>>,
    mut cache: Local<Vec<(String, DatedLink)>>,
) {
    if scope.position.inspector() != OrganizerInspector::Receipts
        || !(scope.client.is_changed() || scope.session.is_changed())
    {
        return;
    }
    let mut links = Vec::new();
    if let Some(dispatch) = workspace::dispatch(&scope.client, scope.session.viewed_tick) {
        for report in dispatch
            .history
            .reports
            .iter()
            .chain(&dispatch.current.reports)
        {
            let observation = report.observation;
            links.push((
                format!(
                    "{} · {}",
                    report.source.label,
                    super::presentation::report_about(observation)
                ),
                DatedLink::new(
                    &scope.session,
                    dispatch.period,
                    Destination::Detail(report.destination),
                ),
            ));
        }
    }
    if *cache == links {
        return;
    }
    for entity in &regions {
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|row| {
                for (caption, link) in &links {
                    ui::button(row, caption, OrganizerAction::Follow(*link));
                }
            });
    }
    *cache = links;
}

fn paint_bulletin(
    scope: Scope,
    mut commands: Commands,
    mut cached: Local<Option<Bulletin>>,
    links: Query<Entity, With<BulletinLinks>>,
    mut panels: Query<&mut Node, With<DispatchPanel>>,
    mut readings: Query<(&ReadingRegion, &mut ScrollPosition)>,
    mut text: Query<(&mut Text, Option<&PeriodTitle>, Option<&TextPart>)>,
) {
    if scope.view.scene(scope.session.organizer_enabled) != Workspace::Organizer
        || !(scope.client.is_changed() || scope.session.is_changed() || scope.view.is_changed())
    {
        return;
    }
    let next = copy::bulletin(&scope);
    if cached.as_ref() == Some(&next) {
        return;
    }
    for mut panel in &mut panels {
        let height = if next.compact {
            Val::Auto
        } else {
            px(DISPATCH_HEIGHT)
        };
        if panel.height != height {
            panel.height = height;
        }
    }
    if cached
        .as_ref()
        .is_some_and(|old| old.heading != next.heading)
    {
        // Another period's news opens at its first line, wherever the last one was left.
        for (region, mut position) in &mut readings {
            if *region == ReadingRegion::OrganizerDispatch {
                position.0 = Vec2::ZERO;
            }
        }
    }
    for (mut text, heading, part) in &mut text {
        if heading.is_some() {
            text.set_if_neq(Text::new(&next.heading));
        } else if matches!(part, Some(TextPart::Aftermath)) {
            text.set_if_neq(Text::new(&next.copy));
        }
    }
    if cached.as_ref().is_none_or(|old| old.links != next.links) {
        for entity in &links {
            commands
                .entity(entity)
                .despawn_children()
                .with_children(|links| {
                    for (caption, link) in &next.links {
                        ui::button(links, caption, OrganizerAction::Follow(*link));
                    }
                });
        }
    }
    *cached = Some(next);
}

fn paint_portraits(
    scope: Scope,
    assets: Option<Res<VisualAssets>>,
    mut images: Query<(Ref<Portrait>, &mut ImageNode, &mut Node)>,
) {
    let Some(assets) = assets else {
        return;
    };
    if scope.view.scene(scope.session.organizer_enabled) != Workspace::Organizer {
        return;
    }
    for (portrait_node, mut image, mut node) in &mut images {
        if !(portrait_node.is_added()
            || scope.client.is_changed()
            || scope.session.is_changed()
            || scope.view.is_changed()
            || assets.is_changed())
        {
            continue;
        }
        let id = portrait_node.0.or_else(|| {
            let scene = scope.client.scene_for(&scope.session)?;
            let node = scope
                .client
                .selected_subject
                .and_then(|subject| scene.nodes.iter().find(|node| node.subject == subject))
                .or_else(|| scene.nodes.first())?;
            portrait(node.subject)
        });
        let display = if id.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if let Some(id) = id {
            let mut next = ImageNode::new(assets.image(id));
            if portrait_node.0.is_none() {
                // Dossier art uses the central landscape band of each 512px square.
                next.rect = Some(Rect::new(0.0, 112.0, 512.0, 112.0 + 512.0 / 2.8));
            }
            if image.image != next.image || image.rect != next.rect {
                *image = next;
            }
        }
    }
}

fn fit_scene(
    decks: Query<&ComputedNode, With<DecisionDeck>>,
    mut scenes: Query<&mut Node, With<SceneRoot>>,
) {
    let Ok(deck) = decks.single() else {
        return;
    };
    // Under an open page the deck has no size. The scene keeps its place until the deck is laid
    // out again, or its list would stand over the plan for a frame on the way back.
    if deck.size().y <= 0.0 {
        return;
    }
    // Keep the map and its relation reading above the actual comparison text.
    let bottom = px(FOOT + deck.size().y * deck.inverse_scale_factor + OVER_THE_DECK);
    for mut scene in &mut scenes {
        if scene.bottom != bottom {
            scene.bottom = bottom;
        }
    }
}

pub(super) fn install(app: &mut App) {
    super::resource_hud::install(app);
    super::table_room::install(app);
    super::contact_table::install(app);
    super::doctrine_table::install(app);
    super::abroad_cards::install(app);
    super::processing_feedback::install(app);
    super::strike_cards::install(app);
    super::organize_cards::install(app);
    super::tenant_cards::install(app);
    super::meeting_cards::install(app);
    super::campaign_cards::install(app);
    super::fund_cards::install(app);
    super::ending::install(app);
    super::empire::install(app);
    super::aid_cards::install(app);
    super::government_cards::install(app);
    super::prisons::install(app);
    super::government_read::install(app);
    super::land_cards::install(app);
    app.add_systems(
        Update,
        (
            fit_scene,
            (paint_cards, lay_tickets).chain(),
            close_cards,
            open_the_market_door.before(close_shelves),
            close_shelves,
            paint_bulletin,
            paint_history_links,
            paint_portraits,
        )
            .in_set(ObserverSet::Paint),
    );
    app.add_systems(
        Update,
        site_agitation_cards
            .after(ObserverSet::Install)
            .before(ObserverSet::Paint),
    );
}
