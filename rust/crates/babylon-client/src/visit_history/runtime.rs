//! Capture accepted visits and restore presentation through the current reader owners.

use crate::navigation::Workspace;
use bevy::ecs::system::SystemParam;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;
use controls::{ButtonPressed, ModalAdmission};

use crate::atlas::CountyAtlas;
use crate::circulation::Near;
use crate::classes::day::Level;
use crate::navigation::{MapLevel, MarketPlate, Navigate, Navigation, Place, PopoverKind, Reach};
use crate::observer::{ObserverSession, SessionPhase};
use crate::observer_focus::ObserverFocusSystems;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::MapOrbit;
use crate::observer_ui::{ObserverFeedback, ObserverFrame, ObserverUiState};
use crate::organizer::{OrganizerClient, OrganizerInspector};
use crate::production::ProductionNavigation;
use crate::selection::Selection;
use crate::ui::dossier_card::DossierRefresh;
use crate::ui::dossier_navigation::{ArchiveCapture, ArchiveDetails, ArchiveNavigation};

use super::controls;
use super::history::{ArchiveVisit, NavigationHistory, Panel, Route, ViewedPeriod, Visit};
use super::position::{self, PendingPosition, PositionCapture, SavedPosition};
use super::NavigationAction;

#[derive(SystemParam)]
struct Capture<'w, 's> {
    session: Res<'w, ObserverSession>,
    ui: Res<'w, ObserverUiState>,
    selected: Res<'w, Selection>,
    organizer: Res<'w, OrganizerClient>,
    production: Option<Res<'w, ProductionNavigation>>,
    orbit: Option<Res<'w, MapOrbit>>,
    day: Option<Res<'w, Level>>,
    near: Option<Res<'w, Near>>,
    archive: ArchiveCapture<'w>,
    position: PositionCapture<'w, 's>,
    at: Navigation<'w>,
}

impl Capture<'_, '_> {
    fn visit(&self) -> Visit {
        Visit {
            route: Route {
                period: ViewedPeriod::for_session(&self.session),
                primary: self.at.workspace(),
                classes: self.at.classes_plate(),
                market: self.at.market_plate(),
                map_level: self.at.map_level(),
                county: self.selected.county().map(|county| county.to_string()),
                organizer: (self.at.workspace() == Some(Workspace::Organizer)).then(|| {
                    // History is the route's own panel, not a reading of the organizer's route.
                    self.organizer
                        .navigation_route(self.session.viewed_tick, self.at.inspector().reading())
                }),
                production: self
                    .production
                    .as_ref()
                    .filter(|_| {
                        self.at.workspace() == Some(Workspace::Production)
                            || (self.at.workspace() == Some(Workspace::Map)
                                && self.selected.site().is_some())
                    })
                    .map(|navigation| {
                        navigation.navigation_route(&self.selected, self.at.shows_readings())
                    }),
                archive: if self.at.shows_dossier() {
                    ArchiveVisit::Open(self.archive.capture())
                } else {
                    ArchiveVisit::Closed
                },
                popover: self.at.popover().and_then(PopoverKind::of),
                history: Panel::showing(self.at.shows_history()),
                evidence: Panel::showing(self.ui.evidence_open),
                economic_details: Panel::showing(self.ui.economic_details_open),
            },
            picked: self.selected.clone(),
            day: self.day.as_deref().copied(),
            near: self.near.as_deref().copied(),
            lens: self.ui.lens.clone(),
            roads: self.ui.road_layer,
            sector: self.ui.network_sector,
            orbit: self.orbit.as_deref().cloned(),
            position: self.position.capture(),
        }
    }
}

fn capture_origin(
    capture: Capture,
    mut history: ResMut<NavigationHistory>,
    mut position: ResMut<PendingPosition>,
    mut commands: Commands,
) {
    if history.reconcile(&capture.session) {
        position.cancel();
        commands.queue(|world: &mut World| {
            if let Some(mut archive) = world.get_resource_mut::<ArchiveNavigation>() {
                archive.cancel();
            }
        });
    }
    if capture.session.organizer_enabled {
        history.capture_origin(capture.visit());
    }
}

fn settle(
    capture: Capture,
    mut history: ResMut<NavigationHistory>,
    mut position: ResMut<PendingPosition>,
    mut commands: Commands,
) {
    if history.has_accepted_route() {
        position.cancel();
        commands.queue(|world: &mut World| {
            if let Some(mut archive) = world.get_resource_mut::<ArchiveNavigation>() {
                archive.cancel();
            }
        });
    }
    history.settle(&capture.visit());
}

#[derive(SystemParam)]
struct Owners<'w> {
    session: ResMut<'w, ObserverSession>,
    ui: ResMut<'w, ObserverUiState>,
    client: ResMut<'w, OrganizerClient>,
    production: Option<ResMut<'w, ProductionNavigation>>,
    atlas: Res<'w, CountyAtlas>,
    selected: ResMut<'w, Selection>,
    frame: Option<Res<'w, ObserverFrame>>,
    refresh: Option<ResMut<'w, DossierRefresh>>,
    orbit: Option<ResMut<'w, MapOrbit>>,
    day: Option<ResMut<'w, Level>>,
    near: Option<ResMut<'w, Near>>,
    archive: Option<ResMut<'w, ArchiveNavigation>>,
    details: ArchiveDetails<'w>,
    feedback: Option<ResMut<'w, ObserverFeedback>>,
    focus: ResMut<'w, InputFocus>,
    time: Res<'w, Time>,
    tree: Tree<'w>,
}

/// The state tree: where the player is, and the intents that move the popover.
#[derive(SystemParam)]
struct Tree<'w> {
    position: Navigation<'w>,
    navigate: MessageWriter<'w, Navigate>,
}

impl Tree<'_> {
    /// The popover a control toggles, when one is open.
    fn popover(&self) -> Option<PopoverKind> {
        self.position.popover().and_then(PopoverKind::of)
    }

    /// Asks the reducer for the level the map had. A visit that names none leaves it as it is.
    fn restore_map_level(&mut self, target: Option<MapLevel>) {
        let Some(level) = target.filter(|_| self.position.map_level() != target) else {
            return;
        };
        self.navigate.write(match level {
            MapLevel::State(state) => Navigate::OpenState(state),
            MapLevel::Country => Navigate::CloseState,
        });
    }

    /// Asks the reducer for the side of the plate that showed. The share market opens on every company by itself.
    fn restore_plate(&mut self, route: &Route) {
        if let Some(side) = route.classes {
            self.navigate.write(Navigate::ShowPlate(side));
        }
        match route.market {
            Some(MarketPlate::Company) => {
                self.navigate.write(Navigate::ShowCompany);
            }
            Some(MarketPlate::Everybody) if self.position.market_plate().is_some() => {
                self.navigate.write(Navigate::ShowEveryCompany);
            }
            Some(MarketPlate::Everybody) | None => {}
        }
    }

    /// Asks the reducer for `target`. It applies the intent at its next point of this frame.
    fn restore_popover(&mut self, target: Option<PopoverKind>) {
        if self.popover() == target {
            return;
        }
        self.navigate.write(match target {
            Some(kind) => Navigate::TogglePopover(kind),
            None => Navigate::ClosePopover,
        });
    }
}

/// The place a visit falls back to when it cannot be restored. History stays as the visit
/// had it.
fn fallback(place: Place, visit: &Visit) -> Place {
    if visit.route.history.is_open() {
        place.with_history()
    } else {
        place
    }
}

impl Owners<'_> {
    /// Says `message` where the player will read it: in the organizer's workspace when
    /// `workspace` is that one, and in the shell's feedback line.
    fn status(&mut self, workspace: Option<Workspace>, message: &'static str) {
        if workspace == Some(Workspace::Organizer) {
            self.client.message = message.into();
        }
        if let Some(feedback) = self.feedback.as_deref_mut() {
            feedback.reject(message, self.time.elapsed_secs_f64());
        }
    }

    fn close_detail(&mut self, reach: &mut Reach) -> bool {
        if self.tree.position.workspace() == Some(Workspace::Organizer)
            && self.tree.position.inspector().is_reading()
        {
            self.client.close_navigation_detail(reach, &mut self.focus);
        } else if self.tree.popover().is_some() {
            self.tree.restore_popover(None);
        } else if self.tree.position.shows_dossier() && self.details.close_top() {
        } else if self.production.is_some() && self.tree.position.shows_readings() {
            reach.close_readings();
        } else if self.ui.economic_details_open {
            self.ui.economic_details_open = false;
        } else if self.ui.evidence_open {
            self.ui.evidence_open = false;
        } else if self.tree.position.shows_history() {
            reach.close_history();
        } else {
            return false;
        }
        true
    }

    fn is_home(&self) -> bool {
        self.tree.position.workspace() == Some(Workspace::Organizer)
            && self.session.viewed_tick == self.session.durable_tick
            && self.tree.position.inspector() == OrganizerInspector::Closed
            && self.tree.popover().is_none()
            && !self.ui.evidence_open
            && !self.ui.economic_details_open
    }

    /// Restores a visit. `reach` takes the workspace of the visit, with its rail closed,
    /// and then what the routes of the visit open in it. A visit holds one rail.
    fn restore(&mut self, visit: &Visit, reach: &mut Reach) -> bool {
        if let Some(workspace) = visit.route.primary {
            reach.show(Place::entering(workspace));
        }
        if matches!(visit.route.archive, ArchiveVisit::Open(_)) {
            reach.open_dossier();
        }
        self.tree.restore_popover(visit.route.popover);
        self.tree.restore_plate(&visit.route);
        self.tree.restore_map_level(visit.route.map_level);
        if visit.route.history.is_open() {
            reach.open_history();
        }
        self.ui.evidence_open = visit.route.evidence.is_open();
        self.ui.economic_details_open = visit.route.economic_details.is_open();
        self.ui.lens.clone_from(&visit.lens);
        self.ui.road_layer = visit.roads;
        self.ui.network_sector = visit.sector;
        let drawn = visit
            .route
            .county
            .as_deref()
            .filter(|county| self.atlas.index_of_fips(county).is_some());
        let county = drawn.and_then(|county| county.parse().ok());
        self.selected.clone_from(&visit.picked);
        self.selected.stand_in(county);
        if let (Some(level), Some(day)) = (self.day.as_deref_mut(), visit.day) {
            *level = day;
        }
        if let (Some(near), Some(stood)) = (self.near.as_deref_mut(), visit.near) {
            *near = stood;
        }
        if visit.route.county.is_some() && self.selected.county().is_none() {
            reach.show(fallback(Place::MAP, visit));
            self.status(
                Some(Workspace::Map),
                "That county is unavailable. Returned to World.",
            );
            return true;
        }
        let Some(period) = visit.route.period.resolve(&self.session) else {
            reach.show(fallback(Place::ORGANIZER, visit));
            self.client.organizing_home(reach);
            self.status(
                Some(Workspace::Organizer),
                "That period is unavailable. Returned to organizing.",
            );
            return true;
        };
        if self.session.viewed_tick != period {
            self.client.navigation_context_changed(reach);
            if matches!(
                self.session.phase,
                SessionPhase::Failed | SessionPhase::Closed
            ) {
                reach.show(fallback(Place::ORGANIZER, visit));
                self.client.organizing_home(reach);
                self.status(Some(Workspace::Organizer), "The previous period is unavailable until the campaign connection is reconciled.");
                return true;
            }
            if self.session.advance_pending() || self.session.lifecycle_pending() {
                self.status(
                    visit.route.primary,
                    "The previous period will reopen after the current operation finishes.",
                );
                return false;
            }
            self.session.inspect_tick(period);
            if let Some(refresh) = self.refresh.as_deref_mut() {
                refresh.bump();
            }
        }
        if let Some(route) = &visit.route.organizer {
            if self.session.phase == SessionPhase::Loading
                && self.client.body_for(&self.session).is_none()
            {
                return false;
            }
            self.client.restore_navigation(route, &self.session, reach);
        } else if visit.route.primary == Some(Workspace::Organizer) {
            self.client.organizing_home(reach);
        }
        if !self.restore_production(visit, reach) {
            return false;
        }
        if let (Some(orbit), Some(saved)) = (self.orbit.as_deref_mut(), &visit.orbit) {
            orbit.clone_from(saved);
        }
        if let (Some(archive), ArchiveVisit::Open(Some(route))) =
            (self.archive.as_deref_mut(), &visit.route.archive)
        {
            archive.begin(route.clone());
        }
        true
    }

    /// Restores what a visit had open in Production. Says no while its observation still loads.
    fn restore_production(&mut self, visit: &Visit, reach: &mut Reach) -> bool {
        if let (Some(navigation), Some(route)) =
            (self.production.as_deref_mut(), &visit.route.production)
        {
            let snapshot = self
                .frame
                .as_ref()
                .and_then(|frame| frame.for_session(&self.session))
                .and_then(|frame| frame.production.as_ref());
            if snapshot.is_none() && self.session.phase == SessionPhase::Loading {
                return false;
            }
            if let Some(message) = navigation.restore_navigation(
                route,
                &mut self.selected,
                snapshot,
                &self.session,
                reach,
            ) {
                self.status(visit.route.primary, message);
            }
        }
        true
    }
}

fn actions(
    mut requests: MessageReader<NavigationAction>,
    mut owners: Owners,
    mut history: ResMut<NavigationHistory>,
    mut position: ResMut<PendingPosition>,
    modal: ModalAdmission,
) {
    let mut reach = Reach::from(&owners.tree.position);
    for action in requests.read() {
        if !owners.session.organizer_enabled
            || !owners.tree.position.world_live()
            || !modal.allows()
        {
            continue;
        }
        owners.session.pause_playback();
        position.cancel();
        if let Some(archive) = owners.archive.as_deref_mut() {
            archive.cancel();
        }
        match action {
            NavigationAction::Back => {
                if owners.close_detail(&mut reach) {
                    history.closed_detail();
                } else if !history.can_go_back() {
                    let workspace = owners.tree.position.workspace();
                    owners.status(workspace, "There is no previous view in this campaign.");
                } else if let Some(visit) = history.back() {
                    history.restore = Some(visit);
                }
            }
            NavigationAction::Home => {
                // Home supersedes a historical return waiting for the current operation.
                history.restore = None;
                if owners.is_home() {
                    continue;
                }
                let Some(mut visit) = history.origin.clone() else {
                    continue;
                };
                history.home_origin();
                visit.route = Route {
                    period: ViewedPeriod::Live,
                    primary: Some(Workspace::Organizer),
                    classes: None,
                    market: None,
                    map_level: None,
                    county: Some("26163".into()),
                    organizer: None,
                    production: None,
                    archive: ArchiveVisit::Closed,
                    popover: None,
                    history: Panel::Closed,
                    evidence: Panel::Closed,
                    economic_details: Panel::Closed,
                };
                visit.position = SavedPosition::default();
                owners.client.organizing_home(&mut reach);
                history.restore = Some(visit);
            }
        }
    }
    resume(&mut owners, &mut history, &mut position, &mut reach);
    reach.ask(&mut owners.tree.navigate);
}

fn resume(
    owners: &mut Owners,
    history: &mut NavigationHistory,
    position: &mut PendingPosition,
    reach: &mut Reach,
) {
    let Some(visit) = history.restore.take() else {
        return;
    };
    history.restoring();
    if owners.restore(&visit, reach) {
        position.begin(visit.position);
    } else {
        history.restore = Some(visit);
    }
}

fn continue_restore(
    mut owners: Owners,
    mut history: ResMut<NavigationHistory>,
    mut position: ResMut<PendingPosition>,
) {
    if history.reconcile(&owners.session) {
        position.cancel();
        if let Some(archive) = owners.archive.as_deref_mut() {
            archive.cancel();
        }
        return;
    }
    let mut reach = Reach::from(&owners.tree.position);
    resume(&mut owners, &mut history, &mut position, &mut reach);
    reach.ask(&mut owners.tree.navigate);
}

pub(crate) struct VisitHistoryPlugin;

impl Plugin for VisitHistoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NavigationHistory>()
            .init_resource::<PendingPosition>()
            .add_message::<NavigationAction>()
            .add_message::<ButtonPressed>()
            .add_systems(
                PreUpdate,
                (controls::sync_targets, position::sync_readings)
                    .in_set(ObserverFocusSystems::Eligibility),
            )
            .add_systems(Update, capture_origin.before(ObserverSet::Input))
            .add_systems(
                Update,
                controls::keyboard
                    .before(crate::observer_ui::keyboard)
                    .before(ObserverSet::Input),
            )
            .add_systems(
                Update,
                (controls::pointer, actions)
                    .chain()
                    .in_set(ObserverSet::Input),
            )
            .add_systems(
                Update,
                continue_restore
                    .after(ObserverSet::Receive)
                    .before(ObserverSet::Install),
            )
            .add_systems(Update, settle.after(ObserverSet::Paint))
            .add_systems(Update, controls::paint_buttons.in_set(ObserverSet::Paint))
            .add_systems(Last, position::restore_position)
            .add_observer(controls::pointer_press)
            .add_observer(controls::keyboard_activate);
    }
}
