//! Native Bevy controls and evidence inspectors for the lawful organizer projection.

use super::amount_editor::{self, AmountField};
use super::navigation::OrganizerFocus;
use super::{board, workspace, workspace_copy as copy, OurCounty};
use crate::class_graph::read;
use crate::class_graph::read::ClassGraphReading;
use crate::dispatch::Dispatch;
use crate::selection::{Selection, Thing};
use crate::visit_history::position::NavigationFocus;
use crate::visit_history::position::ReadingRegion;
use crate::visit_history::NavigationHistory;

#[path = "report_view.rs"]
mod report_view;

#[path = "partner_map.rs"]
mod partner_map;

use super::archive_nav::{self, WikiWayIn};
use super::contact::ContactControl;
use super::scene::{
    BodyShape, OrganizerScene, OrganizerSceneMode, OrganizerSubject, RelationKind, SceneNode,
};
use super::workspace::{ChoiceComparison, DispatchDestination};
#[cfg(test)]
use crate::observer_focus::ObserverFocusPolicy;
use crate::wiki::nav::WikiPageRequested;
use babylon_persistence::runtime_session::{
    AgendaItemId, MeetingChoice, OrganizationMemberId, OrganizerChoice,
};
#[cfg(test)]
use babylon_persistence::ArchiveEvidenceClass;
use babylon_practice_contract::{DetentionAnswer, OrganizerMembersGive};
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use board::{ComparisonCard, Overlay, PracticeTicket};
use copy::{DatedLink, Destination};

use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{FocusedInput, InputFocus};
use bevy::prelude::*;

use crate::atlas::CountyAtlas;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::Workspace;
use crate::navigation::{Navigate, Navigation, NavigationSnapshot, Place, Reach};
use crate::observer::ObserverSession;
use crate::observer_focus::{
    ObserverFocusSystems, ObserverFocusTarget, ObserverKeyboardActivate, ObserverKeyboardClaim,
};
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::{ObserverCommand, ObserverFontRole};

use super::editor::FocusState;
use super::qualification_input::HandlerReceipt;
use super::{presentation, OrganizerClient, OrganizerInspector, RequestKind};
use crate::observer::SessionPhase;
use crate::observer_controls::ControlAvailability;
use crate::ui;
use crate::ui::{Block, BlockLabel, Interaction, Stand};
use babylon_interface::theme::ColorToken;
use bevy::input_focus::FocusCause;
use bevy::text::LineBreak;
use bevy::ui::UiSystems;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OrganizerAction {
    Open,
    SetSceneMode(OrganizerSceneMode),
    SelectSubject(OrganizerSubject),
    ShowAidPartners,
    PreparePartnerOffer,
    Choose(OrganizerChoice),
    FocusAmount(AmountField),
    DraftFromReport,
    Review,
    Confirm,
    Withdraw,
    Advance,
    /// Record the choice to keep playing past the verdict period (ADR370).
    KeepPlaying,
    Refresh,
    Inspect(OrganizerInspector),
    OpenReferences,
    InspectSubjectEvidence,
    Follow(DatedLink),
    PreviousEvidence,
    NextEvidence,
    KeepEvidence,
    RemoveReference,
    CloseInspector,
    ArchiveWorkplace,
    ArchiveReport,
    ArchiveSelection,
    ArchiveOrganization,
    /// Open the organizer's own organization wiki page through the archive
    /// context the wiki panel already shows in.
    OpenOrganizationWiki,
    /// Open the wiki page of a subject the view names (ADR354).
    OpenWikiPage(WikiWayIn),
    /// Moves the county roster by this many pages.
    RosterPage(i8),
    /// Picks the position in this slot of the roster's page for a review contact.
    ChooseRosterSlot(u8),
    /// Answers one item of the next meeting's agenda in the personal draft.
    MeetingAnswer(AgendaItemId, MeetingChoice),
    /// Answers one member's detention for the next meeting in the personal draft.
    DetentionAnswer(OrganizationMemberId, DetentionAnswer),
    /// Name a member to begin a year of work toward cadre, or take the name back.
    Train(OrganizationMemberId),
    /// Take a cadre off the job to work for us full time, or send one back to work (ADR505); again takes it back.
    Job(OrganizationMemberId),
    /// Ask this many hours of each member household from the next meeting on (R261231).
    MembersGive(OrganizerMembersGive),
    /// One control of the Contact card table.
    Contact(ContactControl),
}

/// Feedback for an accepted local navigation or draft selection.
#[derive(Event, Clone, Copy)]
pub(crate) enum OrganizerFeedback {
    Select,
    Open,
    Back,
}

/// Route shell shortcuts through the same availability checks as organizer controls.
#[derive(Event)]
pub(crate) struct OrganizerActionRequested(pub OrganizerAction);

/// Asks for the workplaces as the organization knows them.
#[derive(Event)]
pub(crate) struct KnownWorkplacesRequested;

#[derive(Event)]
pub(crate) struct OrganizerArchiveRequested {
    pub target: OrganizerArchiveTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrganizerArchiveTarget {
    Browse,
    Workplace,
    Collective,
    PartnerOrganization(u64),
}

#[derive(Component)]
pub(crate) struct OrganizerInspectorRoot;
#[derive(Component)]
pub(super) struct OrganizerRoot;
#[derive(Component)]
pub(crate) struct SceneRoot;
#[derive(Component)]
struct SceneContent;
#[derive(Component)]
pub(super) struct SceneDetail;

#[derive(Component)]
pub(super) struct SceneEvidence;
#[derive(Component)]
struct RelationStage;
#[derive(Component)]
struct RelationBody;
#[derive(Component)]
struct RelationSubject(OrganizerSubject);
#[derive(Component, Clone, Copy)]
struct RelationEdge {
    from: OrganizerSubject,
    to: OrganizerSubject,
    kind: RelationKind,
}

#[derive(Resource, Default)]
struct RenderedScene {
    scene: Option<OrganizerScene>,
    mode: Option<OrganizerSceneMode>,
    historical: Option<bool>,
    availability: Option<SceneAvailability>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SceneAvailability {
    Ready,
    Loading,
    HistoricalUnavailable,
    Refused(String),
    Unavailable,
}
#[derive(Component)]
struct InspectorShield;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) struct ActionButton(pub(super) OrganizerAction);
#[derive(Component)]
struct NotesField;
#[derive(Component)]
pub(super) struct DetailControls(pub(super) OrganizerInspector);
#[derive(Component)]
pub(super) struct ScrollHint(pub(super) Entity);

#[derive(Component, Clone, Copy)]
pub(super) enum TextPart {
    Title,
    Situation,
    Means,
    InspectorMeans,
    Context,
    Aftermath,
    ChoiceHeading,
    ReviewAvailability,
    Approach(OrganizerChoice),
    ChoiceMarker(OrganizerChoice),
    Review,
    Message,
    Notes,
    DraftStatus,
    ReferenceSummary,
    InspectorTitle,
    InspectorBody,
    RosterLine(u8),
}

pub(super) fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        TextLayout::linebreak(LineBreak::WordOrCharacter),
        Node {
            max_width: percent(100),
            flex_shrink: 0.0,
            ..default()
        },
        ObserverFontRole::Body,
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
    )
}

pub(super) fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(14),
        min_width: px(0),
        ..default()
    }
}

pub(super) fn row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: px(8),
        row_gap: px(8),
        flex_shrink: 0.0,
        min_width: px(0),
        ..default()
    }
}

pub(crate) fn button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: OrganizerAction,
) -> Entity {
    #[cfg(test)]
    super::button_words::hold(label, action);
    parent
        .spawn((
            ui::block(super::action_style::accent(action)),
            ActionButton(action),
            NavigationFocus::Organizer(OrganizerFocus::from_action(action)),
            ObserverFocusTarget::action(None),
            Node {
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(12), px(7)),
                min_width: px(0),
                flex_shrink: 0.0,
                ..default()
            },
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|children| {
            children.spawn(text(label, 14.0, theme::PAPER)).insert((
                BlockLabel,
                Node {
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
        })
        .id()
}

fn relation_subject(parent: &mut ChildSpawnerCommands, node: &SceneNode) {
    parent
        .spawn((
            ui::block(ColorToken::Chrome3),
            ActionButton(OrganizerAction::SelectSubject(node.subject)),
            RelationSubject(node.subject),
            ObserverFocusTarget::action(None),
            Node {
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(10), px(9)),
                min_width: px(0),
                flex_shrink: 0.0,
                ..default()
            },
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|children| {
            board::thumbnail(children, node.subject);
            children
                .spawn(text(node.caption(), 15.0, theme::PAPER))
                .insert(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    flex_shrink: 1.0,
                    ..default()
                });
        });
}

fn spawn(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: px(0),
                // The bar stays clear: a name on the page picks, and the bar takes the player to what is picked.
                bottom: px(crate::glance::HIGH),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::INK.with_alpha(0.8)),
            ZIndex(24),
            InspectorShield,
            Overlay,
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|shield| {
            let resources = super::resource_hud::spawn(shield);
            shield.commands().entity(resources).insert((
                TextPart::InspectorMeans,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(18),
                    right: px(18),
                    top: px(8),
                    height: px(60),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            shield
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(18),
                        right: px(18),
                        top: px(72),
                        height: px(28),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(super::processing_feedback::spawn);
        });

    spawn_scene(&mut commands);
    board::spawn_workspace(&mut commands);
    report_view::spawn(&mut commands);
}

fn spawn_scene(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16),
                right: percent(28),
                top: px(crate::observer_layout::UNDER_THE_BARS),
                bottom: px(266.0 + crate::glance::RISE),
                display: Display::None,
                ..column()
            },
            // Under the plan (7): the list follows the plan's height a frame late, and must not stand over it.
            ZIndex(6),
            SceneRoot,
            Name::new("wayne.subject"),
            Pickable::IGNORE,
            TabGroup::new(9),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|root| {
            root.spawn((
                Overlay,
                Node {
                    align_self: AlignSelf::Start,
                    ..row()
                },
            ))
            .with_children(|modes| {
                button(
                    modes,
                    "Places",
                    OrganizerAction::SetSceneMode(OrganizerSceneMode::Places),
                );
                button(
                    modes,
                    "Relationships",
                    OrganizerAction::SetSceneMode(OrganizerSceneMode::Relationships),
                );
            });
            root.spawn((
                Node {
                    flex_grow: 1.0,
                    min_height: px(0),
                    ..column()
                },
                SceneContent,
                Pickable::IGNORE,
            ));
            super::empire::spawn_sign(root);
        });
}

fn scene_refresh_pending(scope: &Scope) -> bool {
    scope.client.status_due
        || scope
            .client
            .pending
            .as_ref()
            .is_some_and(|pending| pending.kind == RequestKind::Status)
        || scope.session.advance_pending()
        || scope.session.lifecycle_pending()
        || matches!(
            scope.session.phase,
            SessionPhase::Connecting | SessionPhase::Loading | SessionPhase::Advancing
        )
}

fn scene_availability(scope: &Scope, scene: Option<&OrganizerScene>) -> SceneAvailability {
    if scene.is_some() {
        SceneAvailability::Ready
    } else if scope.session.phase == SessionPhase::Failed || scope.session.runtime_disconnected() {
        SceneAvailability::Refused(
            scope
                .session
                .error
                .clone()
                .unwrap_or_else(|| "Organizer connection lost.".into()),
        )
    } else if scene_refresh_pending(scope) {
        SceneAvailability::Loading
    } else if let Some(message) = scope.client.status_refusal(&scope.session) {
        SceneAvailability::Refused(message.into())
    } else if scope.session.viewed_tick != scope.session.durable_tick {
        SceneAvailability::HistoricalUnavailable
    } else {
        SceneAvailability::Unavailable
    }
}

fn scene_placeholder(availability: &SceneAvailability) -> &str {
    match availability {
        SceneAvailability::Ready => "",
        SceneAvailability::Loading => "Reading where we stand…",
        SceneAvailability::HistoricalUnavailable => {
            "We have no picture of where we stood in this period."
        }
        SceneAvailability::Refused(message) => message,
        SceneAvailability::Unavailable => "We have no picture of where we stand.",
    }
}

fn render_scene(
    mut commands: Commands,
    scope: Scope,
    mut rendered: ResMut<RenderedScene>,
    mut roots: Query<&mut Node, (With<SceneRoot>, Without<SceneContent>)>,
    contents: Query<Entity, With<SceneContent>>,
    mut details: Query<&mut Text, With<SceneDetail>>,
    mut evidence: Query<&mut Node, (With<SceneEvidence>, Without<SceneRoot>)>,
) {
    let primary = scope.view.workspace() == Some(Workspace::Organizer)
        && scope.session.organizer_enabled
        && scope.position.world_live()
        && (!scope.position.inspector().is_reading()
            || (scope.session.viewed_tick != scope.session.durable_tick
                && !super::reading_entry::in_history(scope.position.inspector())));
    for mut root in &mut roots {
        let mut next = root.clone();
        next.display = if primary {
            Display::Flex
        } else {
            Display::None
        };
        root.set_if_neq(next);
    }
    let next = scope.client.scene_for(&scope.session);
    let historical = scope.session.viewed_tick != scope.session.durable_tick;
    let availability = scene_availability(&scope, next.as_ref());
    let placeholder = scene_placeholder(&availability);
    let report_subject_selected = next.as_ref().is_some_and(|scene| {
        scene.nodes.iter().any(|node| {
            Some(node.subject) == scope.client.selected_subject
                && scope
                    .client
                    .view
                    .as_ref()
                    .and_then(|view| node.subject.report_subject(view))
                    .is_some()
        })
    });
    for mut node in &mut evidence {
        node.display = if report_subject_selected {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut detail in &mut details {
        let value = next.as_ref().map_or_else(
            || placeholder.into(),
            |scene| retained_scene_detail(&scope, scene),
        );
        detail.set_if_neq(Text::new(value));
    }
    if rendered.scene == next
        && rendered.mode == Some(scope.client.scene_mode)
        && rendered.historical == Some(historical)
        && rendered.availability.as_ref() == Some(&availability)
    {
        return;
    }
    rendered.scene.clone_from(&next);
    rendered.mode = Some(scope.client.scene_mode);
    rendered.historical = Some(historical);
    rendered.availability = Some(availability.clone());
    for content in &contents {
        commands.entity(content).despawn_children();
        commands.entity(content).with_children(|parent| {
            let Some(scene) = &next else {
                parent.spawn((
                    text(placeholder, 17.0, theme::PAPER),
                    BackgroundColor(theme::INK),
                ));
                if scope.session.viewed_tick != scope.session.durable_tick {
                    parent.spawn(row()).with_children(|links| {
                        button(
                            links,
                            "Reports we have",
                            OrganizerAction::Inspect(OrganizerInspector::Evidence),
                        );
                        button(
                            links,
                            "What we've done",
                            OrganizerAction::Inspect(OrganizerInspector::Receipts),
                        );
                        button(
                            links,
                            "Personal notes",
                            OrganizerAction::Inspect(OrganizerInspector::Notes),
                        );
                    });
                }
                return;
            };
            if scope.client.scene_mode == OrganizerSceneMode::Places {
                spawn_places(parent, scene);
            } else {
                spawn_relationships(parent, scene);
            }
        });
    }
}

fn retained_scene_detail(scope: &Scope, scene: &OrganizerScene) -> String {
    let selected = scope
        .client
        .selected_subject
        .or_else(|| scene.nodes.first().map(|node| node.subject));
    let mut detail = scene_detail(Some(scene), selected);
    if let Some(partner) = scope.client.selected_aid_partner(&scope.session) {
        use std::fmt::Write as _;
        let location = partner_map::county(partner).and_then(|id| {
            let atlas = scope.atlas.as_ref()?;
            atlas.county(atlas.index_of_fips(id.as_str())?)
        });
        if let Some(county) = location {
            write!(detail, "\nRecipient county · {}", county.name).expect("writing to a String");
        } else {
            detail.push_str("\nRecipient county unavailable");
        }
    }
    if scope.session.phase == SessionPhase::Failed || scope.session.runtime_disconnected() {
        let error = scope
            .session
            .error
            .as_deref()
            .unwrap_or("Organizer connection lost.");
        format!("Organizer scene error: {error}\n{detail}")
    } else if scene_refresh_pending(scope) {
        format!("This is how things stood when the last period closed.\n{detail}")
    } else if let Some(message) = scope.client.status_refusal(&scope.session) {
        format!("Organizer scene refresh refused: {message}\n{detail}")
    } else {
        detail
    }
}

fn scene_detail(scene: Option<&OrganizerScene>, selected: Option<OrganizerSubject>) -> String {
    let Some(scene) = scene else {
        return "Organizer scene unavailable for this period".into();
    };
    let Some(node) =
        selected.and_then(|subject| scene.nodes.iter().find(|node| node.subject == subject))
    else {
        return "Select a subject to inspect its disclosed relations".into();
    };
    let relationships = [
        RelationKind::Agreement,
        RelationKind::RoutineContact,
        RelationKind::EarnedContact,
        RelationKind::BodyIncidence,
    ]
    .into_iter()
    .filter_map(|kind| {
        let labels = scene
            .relations
            .iter()
            .filter(|relation| {
                (relation.from == node.subject || relation.to == node.subject)
                    && relation.kind == kind
            })
            .map(|relation| {
                if kind == RelationKind::Agreement {
                    let partner = if relation.from == node.subject {
                        relation.to
                    } else {
                        relation.from
                    };
                    scene
                        .nodes
                        .iter()
                        .find(|other| other.subject == partner)
                        .map_or_else(
                            || relation.label.clone(),
                            |other| format!("{}: {}", other.label, relation.label),
                        )
                } else {
                    relation.label.clone()
                }
            })
            .collect::<Vec<_>>();
        (!labels.is_empty()).then(|| {
            if kind == RelationKind::Agreement {
                labels.join("\n")
            } else {
                relation_summary(kind, &labels.iter().map(String::as_str).collect::<Vec<_>>())
            }
        })
    })
    .collect::<Vec<_>>()
    .join("\n");
    if relationships.is_empty() {
        node.caption()
    } else {
        format!("{}\n{}", node.caption(), relationships)
    }
}

fn spawn_places(parent: &mut ChildSpawnerCommands, scene: &OrganizerScene) {
    parent
        .spawn((
            Node {
                align_self: AlignSelf::Start,
                width: px(255),
                max_height: percent(100),
                overflow: Overflow::scroll_y(),
                // Five groups with names of two lines stand in full above a plan card with a long sentence.
                padding: UiRect::axes(px(12), px(8)),
                row_gap: px(4),
                ..column()
            },
            Overlay,
            ReadingRegion::OrganizerScene,
            NavigationFocus::Reading(ReadingRegion::OrganizerScene),
            ObserverFocusTarget::reading(None),
            crate::observer_map3d::symbols::MapObstruction,
            Visibility::Inherited,
            BackgroundColor(theme::INK.with_alpha(0.9)),
        ))
        .with_children(|dock| {
            dock.spawn(text("Groups and places", 20.0, theme::PAPER))
                .insert(ObserverFontRole::Display);
            if scene.mapped_aid_partners > 1 {
                button(
                    dock,
                    "Show aid partners on map",
                    OrganizerAction::ShowAidPartners,
                );
            }
            dock.spawn(Node {
                row_gap: px(3),
                ..column()
            })
            .with_children(|buttons| {
                for node in &scene.nodes {
                    let subject = button(
                        buttons,
                        &node.caption(),
                        OrganizerAction::SelectSubject(node.subject),
                    );
                    buttons.commands().entity(subject).insert(Node {
                        width: percent(100),
                        max_width: percent(100),
                        padding: UiRect::axes(px(8), px(3)),
                        border: UiRect::bottom(px(2)),
                        flex_shrink: 0.0,
                        row_gap: px(0),
                        ..column()
                    });
                }
            });
        });
    parent.spawn(Node {
        flex_grow: 1.0,
        ..default()
    });
}

fn spawn_relationships(parent: &mut ChildSpawnerCommands, scene: &OrganizerScene) {
    parent
        .spawn((
            Node {
                flex_grow: 1.0,
                min_height: px(0),
                row_gap: px(8),
                ..column()
            },
            Overlay,
            BackgroundColor(theme::INK.with_alpha(0.86)),
        ))
        .with_children(|stage| {
            stage.spawn(text(&scene.body_status, 14.0, theme::YELLOW));
            let region = stage
                .spawn((
                    Node {
                        position_type: PositionType::Relative,
                        flex_grow: 1.0,
                        min_height: px(0),
                        overflow: Overflow::scroll_y(),
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::axes(percent(2), px(8)),
                        ..default()
                    },
                    RelationStage,
                    ReadingRegion::OrganizerScene,
                    NavigationFocus::Reading(ReadingRegion::OrganizerScene),
                    ObserverFocusTarget::reading(None),
                ))
                .with_children(|space| {
                    spawn_relation_edges(space, scene);
                    spawn_relation_subjects(space, scene);
                })
                .id();
            stage
                .spawn((text("", 12.0, theme::GRAY), ScrollHint(region)))
                .insert(Node {
                    height: px(16),
                    min_height: px(16),
                    flex_shrink: 0.0,
                    ..default()
                });
        });
}

fn spawn_relation_edges(space: &mut ChildSpawnerCommands, scene: &OrganizerScene) {
    let mut pairs = scene
        .relations
        .iter()
        .filter(|relation| relation.kind != RelationKind::BodyIncidence)
        .map(|relation| (relation.from, relation.to, relation.kind))
        .collect::<Vec<_>>();
    pairs.sort_unstable();
    pairs.dedup();
    for (from, to, kind) in pairs {
        space.spawn((
            Node {
                position_type: PositionType::Absolute,
                height: px(2),
                ..default()
            },
            BackgroundColor(relation_color(kind)),
            UiTransform::IDENTITY,
            Pickable::IGNORE,
            RelationEdge { from, to, kind },
        ));
    }
}

fn relation_color(kind: RelationKind) -> Color {
    match kind {
        RelationKind::Agreement => theme::YELLOW,
        RelationKind::RoutineContact => theme::BLUE,
        RelationKind::EarnedContact => theme::COPPER,
        RelationKind::BodyIncidence => theme::GRAY,
    }
}

fn relation_summary(kind: RelationKind, labels: &[&str]) -> String {
    if kind == RelationKind::EarnedContact {
        match labels {
            [only] => (*only).to_owned(),
            _ => format!("They met with us {} times lately", labels.len()),
        }
    } else {
        labels.join(" · ")
    }
}

fn relation_labels(
    parent: &mut ChildSpawnerCommands,
    scene: &OrganizerScene,
    subject: OrganizerSubject,
) {
    let mut kinds = scene
        .relations
        .iter()
        .filter(|relation| relation.to == subject)
        .map(|relation| relation.kind)
        .collect::<Vec<_>>();
    kinds.sort_unstable();
    kinds.dedup();
    if kinds.is_empty() {
        return;
    }
    parent
        .spawn(Node {
            row_gap: px(3),
            ..column()
        })
        .with_children(|group| {
            for kind in kinds {
                let labels = scene
                    .relations
                    .iter()
                    .filter(|relation| relation.to == subject && relation.kind == kind)
                    .map(|relation| relation.label.as_str())
                    .collect::<Vec<_>>();
                group
                    .spawn(Node {
                        column_gap: px(6),
                        ..row()
                    })
                    .with_children(|line| {
                        // The swatch is the line's own color, so the words beside it are its key.
                        line.spawn((
                            Node {
                                min_width: px(20),
                                height: px(4),
                                align_self: AlignSelf::Center,
                                ..default()
                            },
                            BackgroundColor(relation_color(kind)),
                            Pickable::IGNORE,
                        ));
                        line.spawn((
                            text(relation_summary(kind, &labels), 12.0, theme::PAPER),
                            Pickable::IGNORE,
                        ))
                        .insert(Node {
                            flex_grow: 1.0,
                            flex_shrink: 1.0,
                            min_width: px(0),
                            ..default()
                        });
                    });
            }
        });
}

fn spawn_relation_subjects(space: &mut ChildSpawnerCommands, scene: &OrganizerScene) {
    let mut members = scene.body_members.clone();
    if members.is_empty() {
        if let Some(node) = scene
            .nodes
            .iter()
            .find(|node| matches!(node.subject, OrganizerSubject::Collective(_)))
        {
            members.push(node.subject);
        }
    }
    let radius = match scene.body_shape {
        Some(BodyShape::Halo) => percent(50),
        Some(BodyShape::Capsule) => px(45),
        Some(BodyShape::Membrane) => px(20),
        None => px(0),
    };
    space
        .spawn((
            Node {
                width: percent(38),
                flex_shrink: 0.0,
                align_self: AlignSelf::FlexStart,
                padding: UiRect::all(px(12)),
                row_gap: px(8),
                border: UiRect::all(px(if scene.body_shape.is_some() { 2 } else { 0 })),
                border_radius: BorderRadius::all(radius),
                ..column()
            },
            BorderColor::all(theme::YELLOW),
            RelationBody,
        ))
        .with_children(|body| {
            for member in &members {
                if let Some(node) = scene.nodes.iter().find(|node| node.subject == *member) {
                    relation_subject(body, node);
                    relation_labels(body, scene, node.subject);
                }
            }
        });
    space
        .spawn(Node {
            width: percent(42),
            flex_shrink: 0.0,
            align_self: AlignSelf::FlexStart,
            row_gap: px(12),
            ..column()
        })
        .with_children(|others| {
            for node in &scene.nodes {
                if !members.contains(&node.subject) {
                    relation_subject(others, node);
                    relation_labels(others, scene, node.subject);
                }
            }
        });
}

fn position_relations(
    stage: Query<(&ComputedNode, &UiGlobalTransform), With<RelationStage>>,
    subjects: Query<(&RelationSubject, &ComputedNode, &UiGlobalTransform)>,
    mut edges: Query<(&RelationEdge, &mut Node, &mut UiTransform)>,
) {
    let Ok((computed, stage_transform)) = stage.single() else {
        return;
    };
    let matrix = stage_transform.affine();
    if !matrix.is_finite() || matrix.matrix2.determinant().abs() <= f32::EPSILON {
        return;
    }
    let inverse = matrix.inverse();
    let point = |subject| {
        subjects
            .iter()
            .find(|(node, _, _)| node.0 == subject)
            .map(|(_, size, transform)| {
                let scale = computed.inverse_scale_factor();
                (
                    (inverse.transform_point2(transform.affine().translation)
                        + computed.size() * 0.5
                        + computed.scroll_position)
                        * scale,
                    size.size() * scale * 0.5,
                )
            })
    };
    for (edge, mut node, mut transform) in &mut edges {
        let (Some((from, from_half)), Some((to, to_half))) = (point(edge.from), point(edge.to))
        else {
            continue;
        };
        let delta = to - from;
        let distance = delta.length();
        if !distance.is_finite() || distance <= f32::EPSILON {
            continue;
        }
        let direction = delta / distance;
        let boundary = |half: Vec2| (half.x / direction.x.abs()).min(half.y / direction.y.abs());
        let start = from + direction * boundary(from_half);
        let end = to - direction * boundary(to_half);
        let length = (end - start).dot(direction).max(0.0);
        let parallel = match edge.kind {
            RelationKind::Agreement | RelationKind::BodyIncidence => 0.0,
            RelationKind::RoutineContact => -3.0,
            RelationKind::EarnedContact => 3.0,
        };
        let center = start + direction * (length * 0.5) + direction.perp() * parallel;
        if !center.is_finite() || !length.is_finite() {
            continue;
        }
        let mut next = node.clone();
        next.left = px(center.x - length * 0.5);
        next.top = px(center.y - 1.0);
        next.width = px(length);
        transform.set_if_neq(UiTransform::from_rotation(Rot2::radians(
            delta.y.atan2(delta.x),
        )));
        node.set_if_neq(next);
    }
}

pub(super) fn spawn_scrolling_reading(
    parent: &mut ChildSpawnerCommands,
    region: ReadingRegion,
    contents: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let reading = parent
        .spawn((
            Node {
                flex_grow: 1.0,
                min_height: px(0),
                row_gap: px(10),
                overflow: Overflow::scroll_y(),
                ..column()
            },
            region,
            NavigationFocus::Reading(region),
            ObserverFocusTarget::reading(None),
        ))
        .with_children(contents)
        .id();
    parent
        .spawn((text("", 12.0, theme::GRAY), ScrollHint(reading)))
        .insert(Node {
            height: px(16),
            min_height: px(16),
            flex_shrink: 0.0,
            ..default()
        });
}

fn scroll_hint(computed: &ComputedNode) -> &'static str {
    let Some(maximum) = crate::observer_focus::scroll_max(computed) else {
        return "";
    };
    if maximum.y <= 1.0 {
        return "";
    }
    let position = computed.scroll_position.y * computed.inverse_scale_factor;
    match (position > 1.0, maximum.y - position > 1.0) {
        (true, true) => "More above and below · scroll this panel",
        (true, false) => "More above · scroll this panel",
        (false, true) => "More below · scroll this panel",
        (false, false) => "",
    }
}

fn paint_scroll_hints(regions: Query<&ComputedNode>, mut hints: Query<(&ScrollHint, &mut Text)>) {
    for (hint, mut text) in &mut hints {
        let label = regions.get(hint.0).map_or("", scroll_hint);
        if text.0 != label {
            text.0 = label.into();
        }
    }
}

/// A practice as a ticket: what it is called, what it costs and whether it can be taken up now.
pub(super) fn spawn_approach(cards: &mut ChildSpawnerCommands, choice: OrganizerChoice) {
    cards
        .spawn((
            ui::pressable(),
            PracticeTicket::default(),
            ActionButton(OrganizerAction::Choose(choice)),
            ObserverFocusTarget::action(None),
            Node {
                width: px(430),
                flex_grow: 1.0,
                flex_shrink: 0.0,
                padding: UiRect::axes(px(26), px(20)),
                row_gap: px(5),
                ..column()
            },
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|card| {
            let mut head = row();
            head.align_items = AlignItems::Center;
            head.flex_wrap = FlexWrap::NoWrap;
            card.spawn(head).with_children(|head| {
                head.spawn(board::glyph(super::action_style::glyph(choice), 34.0));
                head.spawn(text(presentation::choice(choice), 22.0, theme::PRINT))
                    .insert(ObserverFontRole::Display);
            });
            if let Some(line) = presentation::practice_line(choice) {
                card.spawn(text(line, 12.0, theme::PRINT));
            }
            card.spawn((
                text("SELECT", 13.0, theme::PRINT),
                TextPart::ChoiceMarker(choice),
            ))
            .insert(ObserverFontRole::Display);
            card.spawn((text("", 14.0, theme::PRINT), TextPart::Approach(choice)));
        });
}

fn spawn_notes(body: &mut ChildSpawnerCommands) {
    body.spawn((column(), DetailControls(OrganizerInspector::Notes)))
        .with_children(|notes| {
            notes.spawn(text("Your notes and references stay with this draft. Editing them spends no time and submits no ruling.", 15.0, theme::GRAY));
            notes.spawn((
                ui::pressable(), NotesField, ObserverFocusTarget::text_input(None),
                Node { min_height: px(160), padding: UiRect::all(px(12)),
                    border: UiRect::all(px(1)), width: percent(100), flex_shrink: 0.0, ..default() },
                BackgroundColor(theme::PANEL), BorderColor::all(theme::GRAY),
                DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
            )).with_child((text("Click or Tab here to write notes.", 16.0, theme::PAPER), TextPart::Notes));
            notes.spawn(text("Ctrl+A selects all · arrows edit · Tab leaves the field", 12.0, theme::GRAY));
            notes.spawn((text("", 13.0, theme::GRAY), TextPart::ReferenceSummary));
            button(notes, "Open saved references", OrganizerAction::OpenReferences);
        });
}

/// Whether `choice` is offered by the organizer's current inspector.
fn choice_visible(
    choice: OrganizerChoice,
    client: &OrganizerClient,
    open: OrganizerInspector,
    session: &ObserverSession,
) -> bool {
    match open {
        OrganizerInspector::Practices => !matches!(
            choice,
            OrganizerChoice::InviteToHearing(_) | OrganizerChoice::DeclareDoctrine { .. }
        ),
        OrganizerInspector::Doctrine => super::doctrine::declares(choice, client, session),
        OrganizerInspector::Hearing => {
            matches!(choice, OrganizerChoice::InviteToHearing(_))
                && session.viewed_tick == session.durable_tick
                && client
                    .view
                    .as_ref()
                    .and_then(super::hearing::invitation)
                    .is_some()
        }
        OrganizerInspector::Direction => matches!(
            choice,
            OrganizerChoice::PauseStanding | OrganizerChoice::ResumeStanding
        ),
        OrganizerInspector::Closed => {
            workspace::comparison(client, session).is_some_and(|comparison| {
                comparison
                    .alternatives
                    .iter()
                    .any(|term| term.choice == choice)
            }) || super::next_move::offers(choice, client, session)
        }
        _ => false,
    }
}

pub(super) fn visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    position: NavigationSnapshot,
    view: Option<Workspace>,
) -> bool {
    if !session.organizer_enabled || !position.world_live() {
        return false;
    }
    let open = position.inspector();
    match action {
        OrganizerAction::Open => return !open.is_reading(),
        // The hours of our members are set on the sheet of everybody's day.
        OrganizerAction::MembersGive(_) => return view == Some(Workspace::Classes),
        _ => {}
    }
    let by_its_board = super::county::control_visible(action, client, open)
        .or_else(|| super::meeting::control_visible(action, client, session, open))
        .or_else(|| super::reading_entry::control_visible(action, client, session, open));
    if let Some(shown) = by_its_board {
        return view == Some(Workspace::Organizer) && shown;
    }
    if session.viewed_tick != session.durable_tick
        && matches!(
            action,
            OrganizerAction::Inspect(
                OrganizerInspector::Relationships
                    | OrganizerInspector::Direction
                    | OrganizerInspector::Review
                    | OrganizerInspector::Practices
            )
        )
    {
        return false;
    }
    if let OrganizerAction::Follow(link) = action {
        return view == Some(Workspace::Organizer)
            && matches!(
                open,
                OrganizerInspector::Closed | OrganizerInspector::Receipts
            )
            && link.current(session);
    }
    if let OrganizerAction::FocusAmount(field) = action {
        return view == Some(Workspace::Organizer)
            && !open.is_reading()
            && field.applies(client.choice())
            && session.viewed_tick == session.durable_tick;
    }
    if action == OrganizerAction::Inspect(OrganizerInspector::Hearing) {
        return view == Some(Workspace::Organizer)
            && open.lists_boards()
            && super::hearing::has_entry(client, session);
    }
    if action == OrganizerAction::DraftFromReport {
        return view == Some(Workspace::Organizer)
            && open == OrganizerInspector::Evidence
            && client.report_aid_choice(session).is_some();
    }
    if action == OrganizerAction::PreparePartnerOffer {
        return view == Some(Workspace::Organizer)
            && !open.is_reading()
            && session.viewed_tick == session.durable_tick
            && client.selected_aid_partner(session).is_some();
    }
    if let OrganizerAction::Choose(choice) = action {
        return view == Some(Workspace::Organizer) && choice_visible(choice, client, open, session);
    }
    // Each of these stands on one page alone.
    let its_page = match action {
        OrganizerAction::Confirm => Some(OrganizerInspector::Review),
        OrganizerAction::OpenReferences => Some(OrganizerInspector::Notes),
        OrganizerAction::Refresh => Some(OrganizerInspector::Direction),
        OrganizerAction::PreviousEvidence
        | OrganizerAction::NextEvidence
        | OrganizerAction::KeepEvidence
        | OrganizerAction::RemoveReference => Some(OrganizerInspector::Evidence),
        _ => None,
    };
    if let Some(page) = its_page {
        return view == Some(Workspace::Organizer) && open == page;
    }
    if matches!(action, OrganizerAction::ArchiveReport) {
        return open == OrganizerInspector::Evidence;
    }
    if matches!(
        action,
        OrganizerAction::ArchiveWorkplace | OrganizerAction::ArchiveSelection
    ) {
        return (view == Some(Workspace::Organizer) || open.is_reading()) && !is_a_board(open);
    }
    if matches!(action, OrganizerAction::CloseInspector) {
        return open.is_reading();
    }
    // The ways into the Archive belong to the readings of our own record, not under every board.
    if matches!(
        action,
        OrganizerAction::ArchiveOrganization | OrganizerAction::OpenOrganizationWiki
    ) {
        return open.is_reading() && !is_a_board(open);
    }
    if matches!(action, OrganizerAction::Inspect(reading) if board::lists(reading)) {
        return view == Some(Workspace::Organizer) && open.lists_boards();
    }
    // A tooltip link is followed from the board and from a reading alike.
    let from_a_reading_too = matches!(action, OrganizerAction::OpenWikiPage(_));
    view == Some(Workspace::Organizer) && (from_a_reading_too || !open.is_reading())
}

/// Whether `open` is a board, or the second page of one.
fn is_a_board(open: OrganizerInspector) -> bool {
    board::lists(open) || open == OrganizerInspector::PrisonRoll
}

fn link_enabled(link: DatedLink, client: &OrganizerClient, session: &ObserverSession) -> bool {
    client.campaign == Some(*session.campaign.as_uuid())
        && link.current(session)
        && match link.destination {
            Destination::Subject(subject) => {
                enabled(OrganizerAction::SelectSubject(subject), client, session)
            }
            Destination::Detail(DispatchDestination::Report(id)) => {
                client.lawful_evidence(id, session.viewed_tick).is_some()
            }
            Destination::Detail(DispatchDestination::Inspector(inspector)) => {
                enabled(OrganizerAction::Inspect(inspector), client, session)
            }
            Destination::Detail(DispatchDestination::ArchiveOrganization) => {
                enabled(OrganizerAction::ArchiveOrganization, client, session)
            }
            Destination::Detail(DispatchDestination::ArchiveWorkplace) => {
                enabled(OrganizerAction::ArchiveWorkplace, client, session)
            }
        }
}

#[allow(
    clippy::too_many_lines,
    reason = "one match arm per organizer control keeps every enabled rule in one place"
)]
pub(super) fn enabled(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> bool {
    match action {
        OrganizerAction::ShowAidPartners => client
            .scene_for(session)
            .is_some_and(|scene| scene.mapped_aid_partners > 1),
        OrganizerAction::PreparePartnerOffer => {
            client.selected_aid_partner(session).is_some_and(|partner| {
                client.draft_writable
                    && workspace::reviewable(client, session, partner_map::choice(partner.kind))
            })
        }
        OrganizerAction::Choose(choice) => workspace::reviewable(client, session, choice),
        OrganizerAction::RosterPage(_) | OrganizerAction::ChooseRosterSlot(_) => {
            super::county::control_enabled(action, client, session)
        }
        OrganizerAction::Contact(control) => {
            super::contact::control_enabled(control, client, session)
        }
        OrganizerAction::DraftFromReport => {
            client.report_aid_choice(session).is_some_and(|choice| {
                client.available(session)
                    && workspace::reviewable(client, session, choice)
                    && client.draft_writable
                    && (client
                        .selected_evidence_id(session.viewed_tick)
                        .is_some_and(|id| client.evidence_is_saved(id))
                        || client.can_keep_evidence(session).is_ok())
            })
        }
        OrganizerAction::FocusAmount(_) => amount_editor::editing_allowed(client, session),
        OrganizerAction::Review => {
            amount_editor::allocation(client).is_ok()
                && enabled(OrganizerAction::Choose(client.choice()), client, session)
        }
        OrganizerAction::Advance => {
            crate::observer_controls::campaign_availability(ObserverCommand::Step, session)
                == ControlAvailability::Enabled
        }
        OrganizerAction::KeepPlaying => {
            crate::observer_controls::campaign_availability(ObserverCommand::KeepPlaying, session)
                == ControlAvailability::Enabled
        }
        OrganizerAction::Confirm => {
            client.available(session)
                && client.choice_available(client.choice())
                && client.review_context.as_ref() == Some(&session.context())
                && client.preview.as_ref().is_some_and(|preview| {
                    preview.refusal.is_none() && preview.current_period == session.durable_tick
                })
                && client.reviewed_command.is_some()
                && match client.choice() {
                    choice @ (OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid) => {
                        presentation::aid_terms_attributed(client, choice)
                    }
                    _ => true,
                }
        }
        OrganizerAction::Withdraw => super::withdraw::enabled(client, session),
        OrganizerAction::InspectSubjectEvidence => client.selected_report_subject().is_some(),
        OrganizerAction::Inspect(OrganizerInspector::Hearing) => {
            super::hearing::has_entry(client, session)
        }
        OrganizerAction::Inspect(OrganizerInspector::Meeting) => {
            super::meeting::has_entry(client, session)
        }
        OrganizerAction::MeetingAnswer(..)
        | OrganizerAction::DetentionAnswer(..)
        | OrganizerAction::Train(_)
        | OrganizerAction::Job(_) => super::meeting::control_enabled(action, client, session),
        OrganizerAction::MembersGive(asked) => {
            super::members_hours::enabled(client, session, asked)
        }
        OrganizerAction::Inspect(reading) => {
            super::reading_entry::has_entry(reading, client, session)
                .unwrap_or(client.view.is_some())
        }
        OrganizerAction::OpenReferences => client.view.is_some(),
        OrganizerAction::PreviousEvidence => client
            .evidence_neighbor(false, session.viewed_tick)
            .is_some(),
        OrganizerAction::NextEvidence => client
            .evidence_neighbor(true, session.viewed_tick)
            .is_some(),
        OrganizerAction::KeepEvidence => client.can_keep_evidence(session).is_ok(),
        OrganizerAction::RemoveReference => client.can_remove_reference(session).is_ok(),
        OrganizerAction::Refresh => {
            client.pending.is_none() && !session.advance_pending() && !session.lifecycle_pending()
        }
        OrganizerAction::ArchiveReport => {
            archive_nav::report_archive_target(client, session.viewed_tick).is_some()
                && enabled(OrganizerAction::ArchiveWorkplace, client, session)
        }
        OrganizerAction::ArchiveWorkplace
        | OrganizerAction::ArchiveSelection
        | OrganizerAction::ArchiveOrganization
        | OrganizerAction::OpenOrganizationWiki
        | OrganizerAction::OpenWikiPage(_) => archive_nav::reachable(client, session),
        OrganizerAction::SetSceneMode(_) => client.scene_for(session).is_some(),
        OrganizerAction::SelectSubject(subject) => client
            .scene_for(session)
            .is_some_and(|scene| scene.nodes.iter().any(|node| node.subject == subject)),
        OrganizerAction::Follow(link) => link_enabled(link, client, session),
        OrganizerAction::Open | OrganizerAction::CloseInspector => true,
    }
}

#[derive(SystemParam)]
pub(super) struct Scope<'w> {
    atlas: Option<Res<'w, CountyAtlas>>,
    pub(super) client: Res<'w, OrganizerClient>,
    pub(super) session: Res<'w, ObserverSession>,
    pub(super) view: Navigation<'w>,
    pub(super) position: Navigation<'w>,
}

fn pointer_buttons(
    scope: Scope,
    buttons: Query<(&ActionButton, &Interaction), Changed<Interaction>>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    for (button, interaction) in &buttons {
        if *interaction == Interaction::Pressed
            && visible(
                button.0,
                &scope.client,
                &scope.session,
                scope.position.snapshot(),
                scope.view.workspace(),
            )
        {
            actions.write(button.0);
        }
    }
}

fn requested(event: On<OrganizerActionRequested>, mut actions: MessageWriter<OrganizerAction>) {
    actions.write(event.0);
}

fn keyboard_button(
    event: On<ObserverKeyboardActivate>,
    scope: Scope,
    buttons: Query<(&ActionButton, &ObserverFocusTarget)>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    if let Ok((button, target)) = buttons.get(event.entity) {
        if event.context == target.context
            && visible(
                button.0,
                &scope.client,
                &scope.session,
                scope.position.snapshot(),
                scope.view.workspace(),
            )
        {
            actions.write(button.0);
        }
    }
}

type FocusTargets<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut ObserverFocusTarget,
        Option<&'static ActionButton>,
        Option<&'static TextPart>,
        Option<&'static NotesField>,
    ),
>;

fn sync_targets(scope: Scope, mut targets: FocusTargets) {
    for (mut target, button, text, notes) in &mut targets {
        if button.is_none() && text.is_none() && notes.is_none() {
            continue;
        }
        let mut next = target.clone();
        next.context = Some(scope.session.context());
        next.available = if let Some(button) = button {
            visible(
                button.0,
                &scope.client,
                &scope.session,
                scope.position.snapshot(),
                scope.view.workspace(),
            ) && enabled(button.0, &scope.client, &scope.session)
        } else {
            let inspector = matches!(text, Some(TextPart::InspectorBody | TextPart::Review));
            scope.session.organizer_enabled
                && scope.position.world_live()
                && if notes.is_some() {
                    scope.view.workspace() == Some(Workspace::Organizer)
                        && scope.position.inspector() == OrganizerInspector::Notes
                } else if inspector {
                    !matches!(
                        scope.position.inspector(),
                        OrganizerInspector::Closed | OrganizerInspector::Notes
                    )
                } else {
                    scope.view.workspace() == Some(Workspace::Organizer)
                        && !scope.position.inspector().is_reading()
                }
        };
        next.available &= !scope.position.touring();
        target.set_if_neq(next);
    }
}

#[derive(SystemParam)]
pub(super) struct ActionState<'w> {
    pub(super) client: ResMut<'w, OrganizerClient>,
    pub(super) session: ResMut<'w, ObserverSession>,
    pub(super) focus: ResMut<'w, InputFocus>,
    pub(super) atlas: Res<'w, CountyAtlas>,
    pub(super) selected: ResMut<'w, Selection>,
    pub(super) time: Res<'w, Time>,
    pub(super) navigate: MessageWriter<'w, Navigate>,
    pub(super) position: Navigation<'w>,
    pub(super) history: Option<ResMut<'w, NavigationHistory>>,
}

fn route_link(
    action: OrganizerAction,
    client: &mut OrganizerClient,
    period: u64,
) -> Option<OrganizerAction> {
    let OrganizerAction::Follow(link) = action else {
        return Some(action);
    };
    Some(match link.destination {
        Destination::Subject(subject) => OrganizerAction::SelectSubject(subject),
        Destination::Detail(DispatchDestination::Report(id)) => client
            .open_evidence_report(id, period)
            .then_some(OrganizerAction::Inspect(OrganizerInspector::Evidence))?,
        Destination::Detail(DispatchDestination::Inspector(inspector)) => {
            OrganizerAction::Inspect(inspector)
        }
        Destination::Detail(DispatchDestination::ArchiveWorkplace) => {
            OrganizerAction::ArchiveWorkplace
        }
        Destination::Detail(DispatchDestination::ArchiveOrganization) => {
            OrganizerAction::ArchiveOrganization
        }
    })
}

fn feedback(action: OrganizerAction) -> Option<OrganizerFeedback> {
    match action {
        OrganizerAction::SetSceneMode(_)
        | OrganizerAction::SelectSubject(_)
        | OrganizerAction::RosterPage(_)
        | OrganizerAction::ChooseRosterSlot(_)
        | OrganizerAction::MeetingAnswer(..)
        | OrganizerAction::DetentionAnswer(..)
        | OrganizerAction::Train(_)
        | OrganizerAction::Job(_)
        | OrganizerAction::MembersGive(_)
        | OrganizerAction::Choose(_) => Some(OrganizerFeedback::Select),
        OrganizerAction::Inspect(_)
        | OrganizerAction::InspectSubjectEvidence
        | OrganizerAction::OpenReferences
        | OrganizerAction::Review => Some(OrganizerFeedback::Open),
        OrganizerAction::CloseInspector => Some(OrganizerFeedback::Back),
        _ => None,
    }
}

fn action_available(action: OrganizerAction, state: &mut ActionState, reach: Reach) -> bool {
    if state.position.touring() {
        return false;
    }
    // An earlier action of this frame may have moved the place.
    let snapshot = state.position.snapshot();
    let at = reach.place().map_or(snapshot, |place| snapshot.at(place));
    if !visible(action, &state.client, &state.session, at, reach.workspace()) {
        return false;
    }
    if enabled(action, &state.client, &state.session) {
        return true;
    }
    let allocation_error = (action == OrganizerAction::Review
        && state.client.available(&state.session))
    .then(|| amount_editor::allocation(&state.client).err())
    .flatten();
    state.client.message = allocation_error
        .unwrap_or_else(|| copy::unavailable_message(action, &state.client, &state.session).into());
    false
}

fn pauses_playback(action: OrganizerAction) -> bool {
    matches!(action, OrganizerAction::Inspect(inspector) if inspector != OrganizerInspector::Closed)
        || matches!(
            action,
            OrganizerAction::Review
                | OrganizerAction::FocusAmount(_)
                | OrganizerAction::DraftFromReport
                | OrganizerAction::OpenReferences
                | OrganizerAction::InspectSubjectEvidence
                | OrganizerAction::ArchiveSelection
                | OrganizerAction::ArchiveReport
                | OrganizerAction::ArchiveWorkplace
                | OrganizerAction::ArchiveOrganization
                | OrganizerAction::OpenOrganizationWiki
                | OrganizerAction::OpenWikiPage(_)
                | OrganizerAction::Refresh
        )
}

fn actions(
    mut events: MessageReader<OrganizerAction>,
    mut state: ActionState,
    fields: Query<(Entity, &AmountField)>,
    mut commands: Commands,
    mut observer_commands: MessageWriter<ObserverCommand>,
    mut wiki: Option<MessageWriter<WikiPageRequested>>,
    mut qualification: Option<ResMut<HandlerReceipt>>,
) {
    let mut reach = Reach::from(&state.position);
    for (&action, message_id) in events.read_with_id() {
        if !action_available(action, &mut state, reach) {
            if let Some(receipt) = qualification.as_deref_mut() {
                receipt.organizer_finished(message_id, false, &state.client);
            }
            continue;
        }
        let period = state.session.viewed_tick;
        let Some(action) = route_link(action, &mut state.client, period) else {
            continue;
        };
        if pauses_playback(action) {
            state.session.pause_playback();
        }
        if let Some(cue) = feedback(action) {
            commands.trigger(cue);
        }
        let performed = perform_action(
            action,
            &mut state,
            &mut reach,
            &fields,
            &mut commands,
            &mut observer_commands,
            &mut wiki,
        );
        reach.ask(&mut state.navigate);
        if !performed {
            continue;
        }
        if let Some(receipt) = qualification.as_deref_mut() {
            receipt.organizer_finished(message_id, true, &state.client);
        }
        if let Some(navigation) = state.history.as_deref_mut() {
            record_navigation(action, navigation);
        }
    }
}

fn record_navigation(action: OrganizerAction, navigation: &mut NavigationHistory) {
    if action == OrganizerAction::CloseInspector {
        navigation.closed_detail();
    } else if matches!(
        action,
        OrganizerAction::Open
            | OrganizerAction::SetSceneMode(_)
            | OrganizerAction::SelectSubject(_)
            | OrganizerAction::Review
            | OrganizerAction::Inspect(_)
            | OrganizerAction::OpenReferences
            | OrganizerAction::InspectSubjectEvidence
            | OrganizerAction::PreviousEvidence
            | OrganizerAction::NextEvidence
            | OrganizerAction::ArchiveWorkplace
            | OrganizerAction::ArchiveOrganization
            | OrganizerAction::ArchiveReport
            | OrganizerAction::ArchiveSelection
    ) {
        navigation.accepted();
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one match arm per organizer control keeps every action route in one place"
)]
fn perform_action(
    action: OrganizerAction,
    state: &mut ActionState,
    reach: &mut Reach,
    fields: &Query<(Entity, &AmountField)>,
    commands: &mut Commands,
    observer_commands: &mut MessageWriter<ObserverCommand>,
    wiki: &mut Option<MessageWriter<WikiPageRequested>>,
) -> bool {
    let ActionState {
        client,
        session,
        focus,
        atlas: _,
        selected,
        time,
        navigate,
        position,
        history: _,
    } = state;
    match action {
        OrganizerAction::Follow(_) => unreachable!("dated links were routed above"),
        OrganizerAction::Open => {
            open_organizer(reach, client, focus, selected);
            if position.world_live() {
                navigate.write(Navigate::ClosePopover);
            }
        }
        OrganizerAction::SetSceneMode(mode) => client.scene_mode = mode,
        OrganizerAction::SelectSubject(subject) => {
            select_subject(subject, client, selected, session, commands);
        }
        OrganizerAction::ShowAidPartners => {
            commands.trigger(crate::observer_map3d::FrameOrganizerCounties(
                client
                    .known_aid_partners(session)
                    .iter()
                    .filter_map(partner_map::county)
                    .collect(),
            ));
        }
        OrganizerAction::PreparePartnerOffer => {
            if let Some(partner) = client.selected_aid_partner(session) {
                let choice = partner_map::choice(partner.kind);
                choose_approach(client, reach, focus, time.elapsed_secs_f64(), choice);
            }
        }
        OrganizerAction::Choose(choice) => {
            choose_approach(client, reach, focus, time.elapsed_secs_f64(), choice);
        }
        OrganizerAction::RosterPage(_) | OrganizerAction::ChooseRosterSlot(_) => {
            let now = time.elapsed_secs_f64();
            return super::county::perform_control(action, client, |client, choice| {
                choose_approach(client, reach, focus, now, choice);
            });
        }
        OrganizerAction::MeetingAnswer(..)
        | OrganizerAction::DetentionAnswer(..)
        | OrganizerAction::Train(_)
        | OrganizerAction::Job(_) => {
            return super::meeting::perform(action, client, session);
        }
        OrganizerAction::MembersGive(asked) => {
            return super::members_hours::perform(client, session, asked);
        }
        OrganizerAction::Contact(control) => {
            let now = time.elapsed_secs_f64();
            return super::contact::perform(control, client, session, |client, choice| {
                choose_approach(client, reach, focus, now, choice);
            });
        }
        OrganizerAction::FocusAmount(field) => {
            if let Some((entity, _)) = fields.iter().find(|(_, value)| **value == field) {
                focus.set(entity, FocusCause::Navigated);
            }
        }
        OrganizerAction::DraftFromReport => {
            return draft_from_report(client, session, reach, focus, time.elapsed_secs_f64());
        }
        OrganizerAction::Review => {
            return review_approach(client, session, reach, focus);
        }
        OrganizerAction::Confirm => {
            confirm_approach(client, session);
            close_inspector(client, reach, focus);
        }
        OrganizerAction::Withdraw => super::withdraw::request(client, session),
        OrganizerAction::Advance => {
            observer_commands.write(ObserverCommand::Step);
        }
        OrganizerAction::KeepPlaying => {
            observer_commands.write(ObserverCommand::KeepPlaying);
        }
        OrganizerAction::Refresh => {
            client.status_due = true;
        }
        OrganizerAction::Inspect(_)
        | OrganizerAction::InspectSubjectEvidence
        | OrganizerAction::OpenReferences => {
            return perform_inspection(action, client, session, reach, focus);
        }
        OrganizerAction::PreviousEvidence
        | OrganizerAction::NextEvidence
        | OrganizerAction::KeepEvidence
        | OrganizerAction::RemoveReference => {
            change_evidence(action, client, session, time.elapsed_secs_f64());
        }
        OrganizerAction::ArchiveWorkplace
        | OrganizerAction::ArchiveOrganization
        | OrganizerAction::ArchiveReport
        | OrganizerAction::ArchiveSelection => {
            return archive_nav::open_archive(action, state, reach, commands);
        }
        OrganizerAction::OpenOrganizationWiki => {
            return archive_nav::open_organization_wiki(state, reach, commands, wiki);
        }
        OrganizerAction::OpenWikiPage(way_in) => {
            return archive_nav::open_wiki_page(way_in, state, reach, commands, wiki);
        }
        OrganizerAction::CloseInspector => {
            close_inspector(client, reach, focus);
        }
    }
    true
}

/// Opens the inspector an inspection action names; false when the subject has no report to show.
fn perform_inspection(
    action: OrganizerAction,
    client: &mut OrganizerClient,
    session: &ObserverSession,
    reach: &mut Reach,
    focus: &InputFocus,
) -> bool {
    match action {
        OrganizerAction::Inspect(inspector) => {
            inspect(client, reach, focus, inspector, session.viewed_tick);
        }
        OrganizerAction::InspectSubjectEvidence => {
            if !client.open_selected_subject_reports(session.viewed_tick) {
                return false;
            }
            client.return_focus = focus.get();
            reach.inspect(OrganizerInspector::Evidence);
        }
        OrganizerAction::OpenReferences => {
            if !reach.inspector().is_reading() {
                client.return_focus = focus.get();
            }
            reach.inspect(OrganizerInspector::Evidence);
            client.open_saved_references();
        }
        _ => unreachable!("only inspection actions are routed here"),
    }
    true
}

fn inspect(
    client: &mut OrganizerClient,
    reach: &mut Reach,
    focus: &InputFocus,
    inspector: OrganizerInspector,
    period: u64,
) {
    if !reach.inspector().is_reading() {
        client.return_focus = focus.get();
    }
    reach.inspect(inspector);
    if inspector == OrganizerInspector::Evidence {
        client.open_evidence_reports(period);
    }
}

fn draft_from_report(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    reach: &mut Reach,
    focus: &mut InputFocus,
    now: f64,
) -> bool {
    let Some(choice) = client.report_aid_choice(session) else {
        return false;
    };
    let Some(id) = client.selected_evidence_id(session.viewed_tick) else {
        return false;
    };
    if !client.evidence_is_saved(id) {
        if let Err(reason) = client.keep_evidence(session, now) {
            client.message = reason.into();
            return false;
        }
    }
    if let Some(draft) = client.draft.as_mut() {
        draft.selected_reference = Some(id);
    }
    close_inspector(client, reach, focus);
    choose_approach(client, reach, focus, now, choice);
    if client.message.is_empty() {
        client.message = "Report cited in your draft. Adjust the amounts before review.".into();
    } else {
        client.message.insert_str(0, "Report cited in your draft. ");
    }
    true
}

fn close_inspector(client: &mut OrganizerClient, reach: &mut Reach, focus: &mut InputFocus) {
    reach.inspect(OrganizerInspector::Closed);
    if let Some(entity) = client.return_focus.take() {
        focus.set(entity, FocusCause::Navigated);
    }
}

fn open_organizer(
    reach: &mut Reach,
    client: &mut OrganizerClient,
    focus: &mut InputFocus,
    selected: &mut Selection,
) {
    reach.show(Place::ORGANIZER);
    selected.stand_in(Some(read::wayne()));
    if let Some(entity) = client.return_focus.take() {
        focus.set(entity, FocusCause::Navigated);
    }
}

fn select_subject(
    subject: OrganizerSubject,
    client: &mut OrganizerClient,
    selected: &mut Selection,
    session: &ObserverSession,
    commands: &mut Commands,
) {
    client.selected_subject = Some(subject);
    let county = if let OrganizerSubject::AidPartner(_) = subject {
        client
            .selected_aid_partner(session)
            .and_then(partner_map::county)
    } else {
        Some(read::wayne())
    };
    selected.stand_in(county);
    if let OrganizerSubject::Workplace(_) = subject {
        // The one workplace among our groups is our own.
        if let Some(home) = OurCounty::of(client, session).and_then(OurCounty::home) {
            selected.pick(Thing::Site(crate::dossier::hex_bytes(home)), county);
        }
    }
    if let Some(county) = county {
        commands.trigger(crate::observer_map3d::FrameOrganizerCounties(vec![county]));
    }
}

fn choose_approach(
    client: &mut OrganizerClient,
    reach: &mut Reach,
    focus: &mut InputFocus,
    now: f64,
    choice: OrganizerChoice,
) {
    if let Some(draft) = &mut client.draft {
        draft.choice = choice;
    }
    client.clear_review();
    client.dirty(now);
    client.message = amount_editor::reconcile(client).err().unwrap_or_default();
    if super::reading_entry::closes_on_choice(reach.inspector()) {
        reach.inspect(OrganizerInspector::Closed);
        if let Some(entity) = client.return_focus.take() {
            focus.set(entity, FocusCause::Navigated);
        }
    }
}

fn review_approach(
    client: &mut OrganizerClient,
    session: &mut ObserverSession,
    reach: &mut Reach,
    focus: &InputFocus,
) -> bool {
    if let Err(reason) = amount_editor::reconcile(client) {
        client.message = reason;
        return false;
    }
    let Some(command) = client.make_command(session, client.choice()) else {
        client.message = "We can’t do that as things stand.".into();
        return false;
    };
    client.queue(session, RequestKind::Preview, Some(command));
    client.return_focus = focus.get();
    reach.inspect(OrganizerInspector::Review);
    client.message = "Checking that we have the hours and the say for this…".into();
    true
}

fn confirm_approach(client: &mut OrganizerClient, session: &mut ObserverSession) {
    if let Some(command) = client.reviewed_command.clone() {
        client.save_draft();
        client.queue(session, RequestKind::Submit, Some(command));
        client.message = "Setting the plan…".into();
    }
}

fn change_evidence(
    action: OrganizerAction,
    client: &mut OrganizerClient,
    session: &ObserverSession,
    now: f64,
) {
    match action {
        OrganizerAction::PreviousEvidence | OrganizerAction::NextEvidence => {
            client.move_evidence(
                matches!(action, OrganizerAction::NextEvidence),
                session.viewed_tick,
                now,
            );
        }
        OrganizerAction::KeepEvidence => {
            client.message = client.keep_evidence(session, now).map_or_else(str::to_owned, |()| "Report reference added to the personal draft. This does not submit or change a ruling.".into());
        }
        OrganizerAction::RemoveReference => {
            client.message = client.remove_reference(session, now).map_or_else(str::to_owned, |()| "Reference removed from the personal draft. The earned report remains available.".into());
        }
        _ => {}
    }
}

/// The shell state that opening the known workplaces changes.
#[derive(SystemParam)]
struct WorkplacesShell<'w> {
    position: Navigation<'w>,
    navigate: MessageWriter<'w, Navigate>,
    history: Option<ResMut<'w, NavigationHistory>>,
}

/// Opens the workplaces as the organization knows them: the county's, with what it knows of each
/// (ADR360). An organization that knows of none gets the production view, which says so.
fn open_known_workplaces(
    _event: On<KnownWorkplacesRequested>,
    mut client: ResMut<OrganizerClient>,
    focus: Res<InputFocus>,
    mut session: ResMut<ObserverSession>,
    mut shell: WorkplacesShell,
) {
    if shell.position.touring() {
        return;
    }
    if shell.position.world_live() {
        shell.navigate.write(Navigate::ClosePopover);
    }
    let mut reach = Reach::from(&shell.position);
    if super::organize_sites::has_entry(&client, &session) {
        session.pause_playback();
        let period = session.viewed_tick;
        inspect(
            &mut client,
            &mut reach,
            &focus,
            OrganizerInspector::OrganizeSites,
            period,
        );
    } else {
        reach.enter(Workspace::Production);
    }
    reach.ask(&mut shell.navigate);
    if let Some(history) = shell.history.as_deref_mut() {
        history.accepted();
    }
}

fn escape(
    keys: Res<ButtonInput<KeyCode>>,
    position: Navigation,
    mut claimed: ResMut<ObserverKeyboardClaim>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    if position.world_live()
        && position.workspace() == Some(Workspace::Organizer)
        && position.inspector().is_reading()
        && keys.just_pressed(KeyCode::Escape)
    {
        claimed.claim(KeyCode::Escape);
        actions.write(OrganizerAction::CloseInspector);
    }
}

#[derive(SystemParam)]
struct NotesInput<'w> {
    focus: Res<'w, InputFocus>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    client: ResMut<'w, OrganizerClient>,
    session: Res<'w, ObserverSession>,
    time: Res<'w, Time>,
    position: Navigation<'w>,
}

fn notes_input(
    mut event: On<FocusedInput<KeyboardInput>>,
    fields: Query<&ObserverFocusTarget, With<NotesField>>,
    input: NotesInput,
) {
    let NotesInput {
        focus,
        keys,
        mut client,
        session,
        time,
        position,
    } = input;
    let Some(entity) = focus.get() else {
        return;
    };
    let Ok(target) = fields.get(entity) else {
        return;
    };
    if position.touring()
        || !target.available
        || target.context != Some(session.context())
        || event.original_event_target() != entity
        || event.input.state != ButtonState::Pressed
        || event.input.key_code == KeyCode::Tab
    {
        return;
    }
    event.propagate(false);
    let Some(draft) = &mut client.draft else {
        return;
    };
    let before = draft.notes.text.clone();
    let control = keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight)
        || keys.pressed(KeyCode::SuperLeft)
        || keys.pressed(KeyCode::SuperRight);
    match event.input.key_code {
        KeyCode::KeyA if control => draft.notes.selected_all = true,
        KeyCode::ArrowLeft => draft.notes.left(),
        KeyCode::ArrowRight => draft.notes.right(),
        KeyCode::Home => draft.notes.home(),
        KeyCode::End => draft.notes.end(),
        KeyCode::Backspace => draft.notes.backspace(),
        KeyCode::Delete => draft.notes.delete(),
        KeyCode::Enter => draft.notes.insert("\n"),
        _ if !control => {
            if let Some(text) = &event.input.text {
                draft.notes.insert(text);
            } else if let Key::Character(text) = &event.input.logical_key {
                draft.notes.insert(text);
            }
        }
        _ => {}
    }
    if draft.notes.text != before {
        client.dirty(time.elapsed_secs_f64());
    }
}

type OrganizerRoots<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<OrganizerRoot>,
        Without<OrganizerInspectorRoot>,
        Without<ActionButton>,
        Without<InspectorShield>,
    ),
>;
type InspectorPanels<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<OrganizerInspectorRoot>,
        Without<OrganizerRoot>,
        Without<ActionButton>,
        Without<InspectorShield>,
    ),
>;
type PaintedButtons<'w, 's> = Query<
    'w,
    's,
    (
        &'static ActionButton,
        &'static mut Node,
        Option<&'static mut Block>,
        Option<&'static mut PracticeTicket>,
    ),
    (
        Without<ComparisonCard>,
        Without<OrganizerRoot>,
        Without<OrganizerInspectorRoot>,
        Without<InspectorShield>,
    ),
>;
type InspectorShields<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<InspectorShield>,
        Without<OrganizerRoot>,
        Without<OrganizerInspectorRoot>,
        Without<ActionButton>,
    ),
>;
type DetailPanels<'w, 's> = Query<
    'w,
    's,
    (&'static DetailControls, &'static mut Node),
    (
        Without<OrganizerRoot>,
        Without<OrganizerInspectorRoot>,
        Without<ActionButton>,
        Without<InspectorShield>,
    ),
>;

#[derive(SystemParam)]
struct Paint<'w, 's> {
    texts: Query<'w, 's, (&'static TextPart, &'static mut Text)>,
    roots: OrganizerRoots<'w, 's>,
    inspectors: InspectorPanels<'w, 's>,
    buttons: PaintedButtons<'w, 's>,
    shields: InspectorShields<'w, 's>,
    notes: Query<'w, 's, Entity, With<NotesField>>,
    detail_controls: DetailPanels<'w, 's>,
}

fn paint(
    scope: Scope,
    focus: Res<InputFocus>,
    classes: Option<Res<ClassGraphReading>>,
    dispatch: Option<Res<Dispatch>>,
    mut paint: Paint,
) {
    let primary = scope.view.workspace() == Some(Workspace::Organizer)
        && scope.session.organizer_enabled
        && scope.position.world_live();
    paint_layout(&scope, primary, &mut paint);
    if scope.client.is_changed()
        || scope.session.is_changed()
        || scope.view.is_changed()
        || focus.is_changed()
        || classes.as_ref().is_some_and(Res::is_changed)
        || dispatch.as_ref().is_some_and(Res::is_changed)
    {
        paint_text(
            &scope,
            &focus,
            classes.as_deref(),
            dispatch.as_deref(),
            &mut paint,
        );
    }
    paint_buttons(&scope, &mut paint.buttons);
}

fn paint_layout(scope: &Scope, primary: bool, paint: &mut Paint) {
    for (details, mut node) in &mut paint.detail_controls {
        let display = if primary && scope.position.inspector() == details.0 {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut node in &mut paint.roots {
        let next = if primary && !scope.position.inspector().is_reading() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != next {
            node.display = next;
        }
    }
    for mut node in &mut paint.inspectors {
        let next = if primary
            && (scope.session.viewed_tick == scope.session.durable_tick
                || super::reading_entry::in_history(scope.position.inspector()))
            && scope.position.inspector().is_reading()
        {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != next {
            node.display = next;
        }
    }
    for mut node in &mut paint.shields {
        let next = if primary
            && (scope.session.viewed_tick == scope.session.durable_tick
                || super::reading_entry::in_history(scope.position.inspector()))
            && scope.position.inspector().is_reading()
        {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != next {
            node.display = next;
        }
    }
}

/// The terms of one approach: the full terms and the draft's detail for the selected approach,
/// the compact terms for any other.
fn approach_text(
    scope: &Scope,
    comparison: Option<&ChoiceComparison>,
    choice: OrganizerChoice,
) -> String {
    let current = scope
        .client
        .view
        .as_ref()
        .filter(|view| view.period == scope.session.viewed_tick);
    let term = comparison.and_then(|comparison| {
        comparison
            .all_practices
            .iter()
            .find(|term| term.choice == choice)
    });
    let (Some(view), Some(term)) = (current, term) else {
        return if current.is_some() {
            String::new()
        } else {
            "Reading what we can do…".into()
        };
    };
    // The routine's own card says all there is to it: its approach only repeats the terms.
    let routine = matches!(
        choice,
        OrganizerChoice::Hold | OrganizerChoice::PauseStanding | OrganizerChoice::ResumeStanding
    );
    if choice == scope.client.plan() && routine {
        copy::terms(view, term)
    } else if choice == scope.client.plan() {
        format!(
            "{}\n\nMore on our plan\n{}",
            copy::terms(view, term),
            presentation::client_approach(&scope.client, view, choice)
        )
    } else {
        copy::compact_terms(view, term)
    }
}

fn paint_text(
    scope: &Scope,
    focus: &InputFocus,
    classes: Option<&ClassGraphReading>,
    dispatch: Option<&Dispatch>,
    paint: &mut Paint,
) {
    let historical = scope.session.viewed_tick != scope.session.durable_tick;
    let complete = scope.session.phase == SessionPhase::Complete;
    let (inspector_title, mut inspector_body) = presentation::inspector_text(
        &scope.client,
        scope.position.inspector(),
        &scope.session,
        (scope.position.perspective(), scope.position.god_mode()),
        classes,
    );
    if scope.position.inspector() == OrganizerInspector::Receipts {
        if let Some(brief) =
            dispatch.and_then(|report| report.for_inspector(&scope.session, &scope.client))
        {
            inspector_body.insert_str(0, &brief);
        }
    }
    let note_focused = focus
        .get()
        .is_some_and(|entity| paint.notes.contains(entity));
    let note_focus = if note_focused {
        FocusState::Focused
    } else {
        FocusState::Unfocused
    };
    let comparison = workspace::comparison(&scope.client, &scope.session);
    let roster = super::county::roster_lines(&scope.client, scope.position.inspector());
    for (part, mut text) in &mut paint.texts {
        let value = match part {
            TextPart::Title => scope.client.view.as_ref().map_or_else(|| "Wayne Organizing Collective".into(), |view| view.organization_label.clone()),
            TextPart::Situation => board::subject_reading(scope),
            TextPart::Means | TextPart::InspectorMeans | TextPart::Aftermath => continue,
            TextPart::Context => scope.client.view.as_ref().filter(|view| view.period == scope.session.viewed_tick).map_or_else(String::new, presentation::context),
            TextPart::ReviewAvailability if complete => presentation::closing_report(&scope.client, &scope.session),
            TextPart::ReviewAvailability => copy::review_reason(&scope.client, comparison.as_ref()),
            TextPart::ChoiceHeading => if complete { "Campaign complete".into() } else if historical { "Past commitments".into() } else { format!("Work for period {}", scope.session.viewed_tick.saturating_add(1)) },
            TextPart::Approach(_) if historical => String::new(),
            TextPart::Approach(choice) => {
                if complete {
                    "No further period remains. Inspect our practice history and retained reports."
                        .into()
                } else {
                    approach_text(scope, comparison.as_ref(), *choice)
                }
            }
            TextPart::ChoiceMarker(choice) => {
                if complete {
                    "CLOSED".into()
                } else if scope
                    .client
                    .commitment
                    .as_ref()
                    .is_some_and(|value| value.command.choice == *choice)
                {
                    "SET".into()
                } else if scope.client.plan() == *choice {
                    comparison
                        .as_ref()
                        .and_then(|v| v.all_practices.iter().find(|p| p.choice == *choice))
                        .map_or_else(
                            || "OUR PLAN · not known yet".into(),
                            |p| {
                                format!(
                                    "OUR PLAN · {}",
                                    copy::plan_standing(p.availability, p.choice)
                                )
                            },
                        )
                } else {
                    comparison
                        .as_ref()
                        .and_then(|v| v.all_practices.iter().find(|p| p.choice == *choice))
                        .map_or_else(
                            || "Unavailable".into(),
                            |p| copy::availability(p.availability),
                        )
                }
            }
            TextPart::Review => presentation::review(&scope.client, historical, complete, scope.session.phase == SessionPhase::Advancing),
            TextPart::ReferenceSummary => format!("{} report reference(s) in this personal draft. References help you review evidence; they never execute a practice.", scope.client.draft.as_ref().map_or(0, |draft| draft.references.len())),
            TextPart::DraftStatus => if !scope.client.draft_writable { "Your plan cannot be saved now. The last saved one is kept.".into() } else if scope.client.draft_dirty { "Saving your plan".into() } else { "Your plan is saved".into() },
            TextPart::Message => if let Some(error) = &scope.session.error {
                format!("Operation failed: {error}")
            } else if scope.session.advance_pending() {
                format!("Period {} is playing out.", scope.session.durable_tick.saturating_add(1))
            } else if scope.client.message.is_empty() {
                scope.client.commitment.as_ref().map_or_else(|| amount_editor::allocation(&scope.client).err().unwrap_or_else(|| copy::unconfirmed(comparison.as_ref()).into()), |ruling| format!("The plan is set. Advance to carry it out in period {}.", ruling.resolves_period))
            } else { scope.client.message.clone() },
            TextPart::Notes => scope.client.draft.as_ref().map_or_else(String::new, |draft| {
                if draft.notes.text.is_empty() && note_focus == FocusState::Unfocused { "Click or Tab here to write personal notes.".into() }
                else { draft.notes.display(note_focus) }
            }),
            TextPart::InspectorTitle => inspector_title.clone(), TextPart::InspectorBody => inspector_body.clone(),
            TextPart::RosterLine(slot) => roster.get(usize::from(*slot)).cloned().unwrap_or_default(),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

fn button_selected(action: OrganizerAction, client: &OrganizerClient) -> bool {
    match action {
        OrganizerAction::Choose(choice) => choice == client.plan(),
        OrganizerAction::SetSceneMode(mode) => mode == client.scene_mode,
        OrganizerAction::SelectSubject(subject) => Some(subject) == client.selected_subject,
        OrganizerAction::ChooseRosterSlot(slot) => super::county::slot_selected(client, slot),
        OrganizerAction::MeetingAnswer(..)
        | OrganizerAction::DetentionAnswer(..)
        | OrganizerAction::Train(_)
        | OrganizerAction::Job(_) => super::meeting::control_selected(action, client),
        OrganizerAction::Follow(link) => {
            matches!(link.destination, Destination::Subject(subject) if Some(subject) == client.selected_subject)
        }
        _ => false,
    }
}

fn paint_buttons(scope: &Scope, buttons: &mut PaintedButtons) {
    for (button, mut node, block, ticket) in &mut *buttons {
        if super::reading_entry::has_own_control(button.0)
            || matches!(
                button.0,
                OrganizerAction::FocusAmount(_)
                    | OrganizerAction::KeepPlaying
                    | OrganizerAction::DraftFromReport
                    | OrganizerAction::PreparePartnerOffer
                    | OrganizerAction::ArchiveWorkplace
                    | OrganizerAction::ArchiveOrganization
                    | OrganizerAction::OpenOrganizationWiki
                    | OrganizerAction::Choose(OrganizerChoice::InviteToHearing(_))
                    | OrganizerAction::RosterPage(_)
                    | OrganizerAction::ChooseRosterSlot(_)
                    | OrganizerAction::Contact(_)
            )
        {
            node.display = if visible(
                button.0,
                &scope.client,
                &scope.session,
                scope.position.snapshot(),
                scope.view.workspace(),
            ) {
                Display::Flex
            } else {
                Display::None
            };
        }
        let stands = match button.0 {
            OrganizerAction::Open => Some(scope.session.organizer_enabled),
            OrganizerAction::Choose(choice @ OrganizerChoice::Inquiry(_)) => {
                let view = scope.client.view.as_ref();
                Some(view.is_none_or(|view| workspace::offered(view, choice)))
            }
            _ => None,
        };
        if let Some(stands) = stands {
            let next = if stands { Display::Flex } else { Display::None };
            if node.display != next {
                node.display = next;
            }
        }
        let available = visible(
            button.0,
            &scope.client,
            &scope.session,
            scope.position.snapshot(),
            scope.view.workspace(),
        ) && enabled(button.0, &scope.client, &scope.session);
        let selected = button_selected(button.0, &scope.client);
        let next_action = available
            && match button.0 {
                OrganizerAction::Review => scope.client.preview.is_none(),
                OrganizerAction::Confirm => scope.client.preview.is_some(),
                OrganizerAction::Advance => scope.client.commitment.is_some(),
                OrganizerAction::KeepPlaying
                | OrganizerAction::Contact(ContactControl::Seal | ContactControl::Draft) => true,
                _ => false,
            };
        let stand = if !available {
            Stand::Shut
        } else if next_action {
            Stand::Next
        } else if selected {
            Stand::Chosen
        } else {
            Stand::Ready
        };
        if let Some(mut block) = block {
            let next = Block::new(super::action_style::accent(button.0)).standing(stand);
            block.set_if_neq(next);
        }
        if let Some(mut ticket) = ticket {
            ticket.set_if_neq(PracticeTicket(stand));
        }
    }
}

fn normalize_history_inspector(
    session: Res<ObserverSession>,
    mut client: ResMut<OrganizerClient>,
    mut focus: ResMut<InputFocus>,
    position: Navigation,
    mut navigate: MessageWriter<Navigate>,
) {
    let mut reach = Reach::from(&position);
    if session.viewed_tick != session.durable_tick
        && matches!(
            reach.inspector(),
            OrganizerInspector::Relationships
                | OrganizerInspector::Direction
                | OrganizerInspector::Review
                | OrganizerInspector::Practices
        )
    {
        reach.inspect(OrganizerInspector::Closed);
        reach.ask(&mut navigate);
        if let Some(entity) = client.return_focus.take() {
            focus.set(entity, FocusCause::Navigated);
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, partner_map::paint.in_set(ObserverSet::Paint));
    app.add_systems(
        Update,
        super::county::paint_labels.in_set(ObserverSet::Paint),
    );
    app.add_systems(
        Update,
        (
            (
                super::ending::open_when_decided,
                super::closing_report::open_when_complete,
                super::detention::open_when_detained,
            )
                .in_set(ObserverSet::Input)
                .before(actions),
            super::closing_report::paint_head.in_set(ObserverSet::Paint),
        ),
    );
    board::install(app);
    super::next_move::install(app);
    amount_editor::install(app);
    report_view::install(app);
    app.init_resource::<RenderedScene>()
        .add_systems(
            PreUpdate,
            super::navigation::sync_focus_keys.in_set(ObserverFocusSystems::Eligibility),
        )
        .add_message::<OrganizerAction>()
        .add_systems(Startup, spawn)
        .add_systems(
            PreUpdate,
            normalize_history_inspector.before(ObserverFocusSystems::Eligibility),
        )
        .add_systems(
            PreUpdate,
            sync_targets.in_set(ObserverFocusSystems::Eligibility),
        )
        .add_systems(
            Update,
            (pointer_buttons, escape, actions)
                .chain()
                .in_set(ObserverSet::Input),
        )
        .add_systems(Update, (paint, render_scene).in_set(ObserverSet::Paint))
        .add_systems(
            PostUpdate,
            (paint_scroll_hints, position_relations).after(UiSystems::Layout),
        )
        .add_observer(requested)
        .add_observer(keyboard_button)
        .add_observer(notes_input)
        .add_observer(open_known_workplaces);
}

#[cfg(test)]
#[path = "hearing_tests.rs"]
mod hearing_tests;

#[cfg(test)]
#[path = "meeting_tests.rs"]
mod meeting_tests;

#[cfg(test)]
#[path = "county_tests.rs"]
pub(in crate::organizer) mod county_tests;

#[cfg(test)]
#[path = "report_reading_tests.rs"]
mod report_reading_tests;

#[cfg(test)]
#[path = "render_geometry_tests.rs"]
mod render_geometry_tests;
#[cfg(test)]
#[path = "resource_header_tests.rs"]
mod resource_header_tests;

#[cfg(test)]
#[path = "hud_interaction_tests.rs"]
mod hud_interaction_tests;

#[cfg(test)]
#[path = "native_capture_tests.rs"]
mod native_capture_tests;

#[cfg(test)]
#[path = "closing_report_tests.rs"]
pub(super) mod closing_report_tests;
#[cfg(test)]
#[path = "historical_status_tests.rs"]
mod historical_status_tests;

#[cfg(test)]
#[path = "ui_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "reading_pause_tests.rs"]
mod reading_pause_tests;

#[cfg(test)]
#[path = "navigation_intent_tests.rs"]
mod navigation_intent_tests;
