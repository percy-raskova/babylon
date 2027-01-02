//! Observer navigation, scoped command admission, and production selection.

use super::ProductionReadingSection;
use crate::navigation::Workspace;
use crate::visit_history::NavigationHistory;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::production_observation::{ProductionSite, ProductionSnapshot};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::navigation::{Navigate, Navigation, NavigationSnapshot, Place, ProductionRail, Reach};
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverFocusWorld;
use crate::observer_ui::ObserverFrame;
use crate::selection::{Selection, Thing};

use super::{
    ProductionCommand, ProductionNavigation, ProductionObservation, ProductionPage, ProductionUi,
};
use crate::observer::Perspective;
use crate::production_brief;
use crate::production_freight;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::production_observation::ProductionProcess;
use std::collections::BTreeSet;

impl ProductionNavigation {
    /// Opens the county the player stands in. A workplace they picked there stays open. Any other workplace is let go, and
    /// a household group or the organization stays picked, as on every screen.
    fn open_county(
        &mut self,
        county: CountyGeoid,
        selected: &mut Selection,
        snapshot: Option<&ProductionSnapshot>,
        reach: &mut Reach,
    ) {
        self.begun_in = Some(county);
        let resume = snapshot.is_some_and(|snapshot| {
            snapshot
                .sites
                .iter()
                .any(|site| selected.is_site(&site.id) && site.is_in_county(county.as_str()))
        });
        if !resume {
            if selected.site().is_some() {
                selected.let_go();
            }
            self.open_list(reach);
        }
    }

    /// Lists the workplaces of the county the player stands in, or of the region abroad they picked.
    fn open_list(&mut self, reach: &mut Reach) {
        self.county_open = true;
        reach.close_readings();
        self.cohort_page = 0;
        self.history.clear();
    }

    fn open_resident_receipt(
        &mut self,
        site: &str,
        principal: FinalDemandPrincipalId,
        snapshot: Option<&ProductionSnapshot>,
        scene: &mut NavigationScene,
        reach: &mut Reach,
    ) {
        self.select_site(site, &mut scene.selected, snapshot);
        reach.show(Place::Production(ProductionRail::Readings));
        self.reading_section = ProductionReadingSection::Flow;
        scene.selected.follow(principal);
        scene.intents.write(Navigate::ClosePopover);
    }

    fn set_page(&mut self, kind: ProductionPage, page: usize) {
        let target = match kind {
            ProductionPage::Cohorts => &mut self.cohort_page,
            ProductionPage::Relationships => &mut self.relationship_page,
            ProductionPage::Competitors => &mut self.competitor_page,
        };
        *target = page;
    }

    /// Picks the workplace `id`, and keeps the one before it for the way back.
    fn select_site(
        &mut self,
        id: &str,
        selected: &mut Selection,
        snapshot: Option<&ProductionSnapshot>,
    ) {
        if let Some(previous) = selected.site().filter(|previous| *previous != id) {
            if self.history.len() == 128 {
                self.history.remove(0);
            }
            self.history.push(previous.to_owned());
        }
        pick_site(id, selected, snapshot);
        self.county_open = false;
        self.relationship_page = 0;
        self.competitor_page = 0;
        self.selected_process = None;
    }

    /// Goes one step back. Says whether that was to a workplace picked before.
    fn back(
        &mut self,
        available: &ProductionControlAvailability,
        selected: &mut Selection,
        snapshot: Option<&ProductionSnapshot>,
        reach: &mut Reach,
    ) -> bool {
        if selected.unfollow() {
            return false;
        }
        if let Some(index) = available.previous_index {
            pick_site(&self.history[index], selected, snapshot);
            self.history.truncate(index);
        } else if available.county_back {
            self.county_open = true;
            selected.let_go();
            reach.close_readings();
        }
        self.relationship_page = 0;
        self.competitor_page = 0;
        self.selected_process = None;
        available.previous_index.is_some()
    }

    pub(crate) fn process<'a>(&self, site: &'a ProductionSite) -> Option<&'a ProductionProcess> {
        site.processes
            .iter()
            .find(|process| self.selected_process.as_ref() == Some(&process.id))
            .or_else(|| site.processes.iter().min_by(|a, b| a.id.cmp(&b.id)))
    }
}

/// Whether `page` is one of the pages of what the player picked.
fn page_exists(
    selected: &Selection,
    snapshot: &ProductionSnapshot,
    kind: ProductionPage,
    page: usize,
) -> bool {
    let count = match kind {
        ProductionPage::Cohorts => cohorts_of(selected, snapshot).count(),
        ProductionPage::Relationships => selected
            .site()
            .and_then(|id| snapshot.sites.iter().find(|site| site.id == id))
            .map_or(0, |site| {
                production_brief::dependency_sites(site, snapshot)
                    .iter()
                    .map(|(_, site)| &site.id)
                    .collect::<BTreeSet<_>>()
                    .len()
            }),
        ProductionPage::Competitors => match selected
            .site()
            .map(|id| production_freight::competitor_sites(id, snapshot))
        {
            Some(Ok(sites)) => sites.len(),
            None => 0,
            Some(Err(_)) => return false,
        },
    };
    page < count.div_ceil(6).max(1)
}

/// The disclosed workplaces of the county the player stands in, or of the region abroad they picked.
pub(super) fn cohorts_of<'a>(
    selected: &Selection,
    snapshot: &'a ProductionSnapshot,
) -> impl Iterator<Item = &'a ProductionSite> {
    let (county, region) = (selected.county(), selected.region());
    snapshot
        .sites
        .iter()
        .filter(move |site| match (county, region) {
            (Some(county), _) => site.is_in_county(county.as_str()),
            (None, Some(region)) => site.location == EconomicLocation::Foreign(region),
            (None, None) => false,
        })
}

/// Picks the workplace `id` where it stands. One that the observation doesn't hold leaves the
/// player where they are.
pub(super) fn pick_site(id: &str, selected: &mut Selection, snapshot: Option<&ProductionSnapshot>) {
    let at = snapshot
        .and_then(|snapshot| snapshot.sites.iter().find(|site| site.id == id))
        .map_or_else(|| selected.county(), county_of);
    selected.pick(Thing::Site(id.to_owned()), at);
}

pub(super) struct ProductionControlAvailability {
    pub(super) scene: bool,
    pub(super) readings: bool,
    pub(super) previous_index: Option<usize>,
    pub(super) county_back: bool,
}

impl ProductionControlAvailability {
    pub(super) fn for_snapshot(
        snapshot: Option<&ProductionSnapshot>,
        navigation: &ProductionNavigation,
        selected: &Selection,
    ) -> Self {
        let scene = discloses_work(snapshot);
        Self {
            scene,
            readings: !navigation.county_open && scene,
            county_back: selected.site().is_some()
                && selected.county().is_some()
                && !navigation.county_open,
            previous_index: snapshot.and_then(|snapshot| {
                navigation.history.iter().rposition(|id| {
                    !selected.is_site(id) && snapshot.sites.iter().any(|site| site.id == *id)
                })
            }),
        }
    }

    pub(super) fn display(
        &self,
        command: &ProductionCommand,
        state: &ObserverSession,
    ) -> Option<Display> {
        let available = match command {
            ProductionCommand::Reading(
                ProductionReadingSection::Accounts
                | ProductionReadingSection::Investment
                | ProductionReadingSection::Orders,
            ) => self.readings && super::accounting::authorized(state),
            ProductionCommand::Back => self.previous_index.is_some() || self.county_back,
            ProductionCommand::Details | ProductionCommand::Reading(_) => self.readings,
            ProductionCommand::Flat => self.scene,
            _ => return None,
        };
        Some(if available {
            Display::Flex
        } else {
            Display::None
        })
    }

    pub(super) fn refusal(
        &self,
        command: &ProductionCommand,
        snapshot: Option<&ProductionSnapshot>,
        navigation: &ProductionNavigation,
        selected: &Selection,
        state: &ObserverSession,
        readings: bool,
    ) -> Option<&'static str> {
        match command {
            ProductionCommand::Reading(
                ProductionReadingSection::Accounts
                | ProductionReadingSection::Investment
                | ProductionReadingSection::Orders,
            ) if !super::accounting::authorized(state) => {
                Some("This reading requires the full observer.")
            }
            ProductionCommand::Back
                if selected.household().is_none()
                    && self.previous_index.is_none()
                    && !self.county_back =>
            {
                Some("There is no previous work view in this observation.")
            }
            ProductionCommand::Flat if !self.scene => {
                Some("Display controls need disclosed production relationships.")
            }
            ProductionCommand::Details | ProductionCommand::Reading(_)
                if navigation.county_open && !readings =>
            {
                Some("Choose a county cohort before opening its readings.")
            }
            ProductionCommand::Details if !self.scene && !readings => {
                Some("Exact readings need disclosed production relationships.")
            }
            ProductionCommand::Reading(_) if !self.scene => {
                Some("Exact readings need disclosed production relationships.")
            }
            ProductionCommand::ResidentReceipt {
                site_id,
                principal,
                context,
                county,
            } if !state.accepts(context)
                || !super::accounting::authorized(state)
                || !snapshot.is_some_and(|s| {
                    super::customers::served_at(s, site_id, *principal, context.tick, Some(county))
                }) =>
            {
                Some("This household receipt is unavailable for the selected retailer and period.")
            }
            ProductionCommand::Household {
                site_id,
                principal,
                context,
            } if !state.accepts(context)
                || !super::accounting::authorized(state)
                || !readings
                || navigation.reading_section != ProductionReadingSection::Flow
                || !selected.is_site(site_id)
                || !snapshot.is_some_and(|s| {
                    super::customers::served(s, site_id, *principal, context.tick)
                }) =>
            {
                Some("This household receipt is unavailable for the selected retailer and period.")
            }
            ProductionCommand::Page { context, .. }
            | ProductionCommand::Process { context, .. }
                if !state.accepts(context) || !self.scene =>
            {
                Some("This circuit control belongs to another observation.")
            }
            ProductionCommand::Process { process_id, .. }
                if !snapshot.is_some_and(|snapshot| {
                    snapshot.sites.iter().any(|site| {
                        selected.is_site(&site.id)
                            && site
                                .processes
                                .iter()
                                .any(|process| process.id == *process_id)
                    })
                }) =>
            {
                Some("This process is not disclosed for the selected owner.")
            }
            ProductionCommand::Page { kind, page, .. }
                if !snapshot
                    .is_some_and(|snapshot| page_exists(selected, snapshot, *kind, *page)) =>
            {
                Some("This page is unavailable in the current observation.")
            }
            ProductionCommand::Select { site_id, context }
            | ProductionCommand::Focus { site_id, context }
                if !state.accepts(context)
                    || !snapshot.is_some_and(|snapshot| {
                        snapshot.sites.iter().any(|site| site.id == *site_id)
                    }) =>
            {
                Some("This work relationship is unavailable in the current observation.")
            }
            _ => None,
        }
    }
}

/// Reuse the same snapshot/context capability for opt-in ordinary native controls.
pub(crate) fn command_enabled(
    command: &ProductionCommand,
    snapshot: Option<&ProductionSnapshot>,
    navigation: &ProductionNavigation,
    selected: &Selection,
    state: &ObserverSession,
    readings: bool,
) -> bool {
    ProductionControlAvailability::for_snapshot(snapshot, navigation, selected)
        .refusal(command, snapshot, navigation, selected, state, readings)
        .is_none()
}

/// Whether the observation holds any workplace.
fn discloses_work(snapshot: Option<&ProductionSnapshot>) -> bool {
    snapshot.is_some_and(|snapshot| !snapshot.sites.is_empty())
}

/// A disclosed inspector temporarily occupies the log's shared side panel.
pub(crate) fn readings_panel_visible(
    position: NavigationSnapshot,
    snapshot: Option<&ProductionSnapshot>,
) -> bool {
    position.shows_readings() && discloses_work(snapshot) && position.world_live()
}

#[derive(SystemParam)]
pub(crate) struct NavigationScene<'w> {
    selected: ResMut<'w, Selection>,
    intents: MessageWriter<'w, Navigate>,
    position: Navigation<'w>,
}

impl NavigationScene<'_> {
    fn resident_county_refusal(
        &self,
        command: &ProductionCommand,
        view: Option<Workspace>,
    ) -> Option<&'static str> {
        let ProductionCommand::ResidentReceipt { county, .. } = command else {
            return None;
        };
        let selected = self.selected.county();
        (view != Some(Workspace::Map) || selected.is_none_or(|place| place.as_str() != county))
            .then_some("Select this resident county on the map first.")
    }
}

/// The workspace a site command opens: the map for a focus and production for a selection.
fn site_workspace(event: &ProductionCommand) -> Workspace {
    if matches!(event, ProductionCommand::Focus { .. }) {
        Workspace::Map
    } else {
        Workspace::Production
    }
}

#[derive(SystemParam)]
pub(crate) struct NavigationOwners<'w> {
    navigation: ResMut<'w, ProductionNavigation>,
    shared_history: Option<ResMut<'w, NavigationHistory>>,
}

pub(crate) fn navigate(
    mut commands: Commands,
    mut events: MessageReader<ProductionCommand>,
    owners: NavigationOwners,
    observation: ProductionObservation,
    mut scene: NavigationScene,
    mut ui: ProductionUi,
) {
    let NavigationOwners {
        mut navigation,
        mut shared_history,
    } = owners;
    // The reducer applies an intent after this system, so the commands of one frame follow
    // the place in this value, and the last one is asked for once.
    let mut reach = Reach::from(&scene.position);
    let snapshot = observation
        .frame
        .for_session(&observation.state)
        .and_then(|frame| frame.production.as_ref());
    for event in events.read() {
        if !scene.position.world_takes_input() {
            continue;
        }
        // The organization knows its workplaces by a page of its own. This view stands on the books.
        if matches!(event, ProductionCommand::Open)
            && observation.state.organizer_enabled
            && scene.position.perspective() != Perspective::FullObserver
        {
            commands.trigger(crate::organizer::ui::KnownWorkplacesRequested);
            continue;
        }
        let available =
            ProductionControlAvailability::for_snapshot(snapshot, &navigation, &scene.selected);
        if let Some(reason) = available
            .refusal(
                event,
                snapshot,
                &navigation,
                &scene.selected,
                &observation.state,
                reach.shows_readings(),
            )
            .or_else(|| scene.resident_county_refusal(event, reach.workspace()))
        {
            ui.feedback.reject(reason, ui.time.elapsed_secs_f64());
            continue;
        }
        match event {
            ProductionCommand::Open => {
                reach.enter(Workspace::Production);
                scene.intents.write(Navigate::ClosePopover);
                if let Some(county) = scene.selected.county() {
                    navigation.open_county(county, &mut scene.selected, snapshot, &mut reach);
                } else if scene.selected.region().is_some() {
                    navigation.open_list(&mut reach);
                }
            }
            ProductionCommand::Map => {
                reach.enter(Workspace::Map);
                scene.intents.write(Navigate::ClosePopover);
            }
            ProductionCommand::Flat => navigation.flat = !navigation.flat,
            ProductionCommand::Details => {
                if reach.shows_readings() {
                    reach.close_readings();
                    scene.selected.unfollow();
                } else {
                    reach.open_readings();
                }
            }
            ProductionCommand::Reading(section) => {
                scene.selected.unfollow();
                navigation.reading_section = *section;
                reach.open_readings();
            }
            ProductionCommand::ResidentReceipt {
                site_id, principal, ..
            } => {
                navigation
                    .open_resident_receipt(site_id, *principal, snapshot, &mut scene, &mut reach);
            }
            ProductionCommand::Household { principal, .. } => {
                scene.selected.follow(*principal);
            }
            ProductionCommand::Page { kind, page, .. } => navigation.set_page(*kind, *page),
            ProductionCommand::Process { process_id, .. } => {
                navigation.selected_process = Some(process_id.clone());
                reach.open_history();
            }
            ProductionCommand::Back => {
                if navigation.back(&available, &mut scene.selected, snapshot, &mut reach) {
                    reach.enter(Workspace::Production);
                    scene.intents.write(Navigate::ClosePopover);
                }
            }
            ProductionCommand::Select { site_id: id, .. }
            | ProductionCommand::Focus { site_id: id, .. } => {
                navigation.select_site(id, &mut scene.selected, snapshot);
                reach.enter(site_workspace(event));
                reach.close_dossier();
                scene.intents.write(Navigate::ClosePopover);
            }
        }
        accepted_navigation(event, &mut commands, shared_history.as_deref_mut());
    }
    reach.ask(&mut scene.intents);
}

/// The county a workplace stands in. `None` for one abroad or in a territory.
/// The county a workplace is in. One abroad is in none.
pub(crate) fn county_of(site: &ProductionSite) -> Option<CountyGeoid> {
    match site.location {
        EconomicLocation::County(county) => Some(county.geoid()),
        _ => None,
    }
}

fn accepted_navigation(
    event: &ProductionCommand,
    commands: &mut Commands,
    history: Option<&mut NavigationHistory>,
) {
    if matches!(event, ProductionCommand::Open | ProductionCommand::Map) {
        commands.trigger(ObserverFocusWorld);
    }
    if let Some(history) = history {
        match event {
            ProductionCommand::Flat => {}
            ProductionCommand::Back => history.closed_detail(),
            _ => history.accepted(),
        }
    }
}

/// Begins Production's panel again when the player stands in another county on the map.
pub(super) fn sync_world_county(
    observation: ProductionObservation,
    view: Navigation,
    mut selected: ResMut<Selection>,
    mut navigation: ResMut<ProductionNavigation>,
) {
    if view.workspace() != Some(Workspace::Map) {
        return;
    }
    let snapshot = observation
        .frame
        .for_session(&observation.state)
        .and_then(|frame| frame.production.as_ref());
    if let (Some(snapshot), Some(county)) = (snapshot, selected.county()) {
        if navigation.begun_in != Some(county) {
            // On the map no readings show, so the reach has nothing to ask for.
            navigation.open_county(
                county,
                &mut selected,
                Some(snapshot),
                &mut Reach::at(view.place()),
            );
        }
    }
}

pub(super) fn invalidate_navigation(
    state: Res<ObserverSession>,
    frame: Res<ObserverFrame>,
    mut navigation: ResMut<ProductionNavigation>,
    mut selected: ResMut<Selection>,
    position: Navigation,
    mut navigate: MessageWriter<Navigate>,
    mut scope: Local<Option<(CampaignId, Perspective, Option<u64>)>>,
) {
    let current = (
        state.campaign,
        state.context().perspective,
        state.lifecycle_epoch(),
    );
    if scope.as_ref() != Some(&current) {
        // The full view has every workplace that the organization knows. The organization doesn't have every one that
        // the full view has, so the way back lets go.
        let opened = scope.is_some_and(|(campaign, view, _)| {
            campaign == current.0
                && (view, current.1) == (Perspective::PlayerKnowledge, Perspective::FullObserver)
        });
        if !opened {
            selected.let_go();
        }
        navigation.selected_process = None;
        navigation.county_open = false;
        navigation.begun_in = None;
        navigation.relationship_page = 0;
        navigation.competitor_page = 0;
        navigation.cohort_page = 0;
        let mut reach = Reach::from(&position);
        reach.close_readings();
        reach.ask(&mut navigate);
        navigation.history.clear();
        *scope = Some(current);
    }
    if frame.is_changed() {
        if let Some(snapshot) = frame
            .for_session(&state)
            .and_then(|frame| frame.production.as_ref())
        {
            navigation
                .history
                .retain(|id| snapshot.sites.iter().any(|site| site.id == *id));
            if selected
                .site()
                .is_some_and(|id| !snapshot.sites.iter().any(|site| site.id == id))
            {
                selected.let_go();
            }
            if selected
                .site()
                .zip(selected.household())
                .is_some_and(|(site, id)| {
                    !super::customers::served(snapshot, site, id, state.viewed_tick)
                })
            {
                selected.unfollow();
            }
        }
    }
}

/// Start with a visible dependency, then preserve the person's selection.
/// No subject can be chosen from an observation outside the current capability.
pub(super) fn focus_opening(
    state: Res<ObserverSession>,
    frame: Res<ObserverFrame>,
    view: Navigation,
    navigation: Res<ProductionNavigation>,
    mut selected: ResMut<Selection>,
) {
    if view.workspace() != Some(Workspace::Production)
        || selected.site().is_some()
        || navigation.county_open
    {
        return;
    }
    let Some(site) = frame
        .for_session(&state)
        .and_then(|frame| frame.production.as_ref())
        .and_then(production_brief::opening_site)
    else {
        return;
    };
    selected.pick(Thing::Site(site.id.clone()), county_of(site));
}
