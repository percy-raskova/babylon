//! Period-bound money and labor queries with native connection selection.
use super::books::{self, Books, Worker as BooksWorker};
use super::company::{self, Accounts, Worker as CompanyWorker};
use super::compare::Periods;
use super::freight::{Command as FreightCommand, Freight, Source as FreightSource};
use super::geographic_legs::{self, Locations, Worker as LocationWorker};
use super::household::{self, Receipt as HouseholdReceipt};
use super::industry::{self, Sources as IndustrySources, Worker as IndustryWorker};
use super::publication::Publication;
use super::{freight, freight_plot, freight_rail, geometry, rail, sankey};
use crate::atlas::CountyAtlas;
use crate::map::{CountyMapScope, MapScopeSet};
use crate::map_economy_lens::MapLens;
use crate::navigation::Navigation;
use crate::navigation::Workspace;
use crate::observer::{ObservationContext, ObserverSession, Perspective};
use crate::observer_focus::ObserverKeyboardActivate;
use crate::observer_io::ObserverSet;
use crate::observer_performance::RenderMode;
use crate::observer_ui::{ObserverFrame, ObserverUiState};
use crate::selection::Selection;
use crate::ui::Interaction;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{
    FlowGroup, FlowPage, FlowQuery, FlowRow, JournalError, LaborAmount, LaborFlowPage,
    LaborFlowRow, PeriodWindow, ShareLineKind,
};
use babylon_persistence::observer_reader::ObserverEconomyReader;
use bevy::ecs::system::SystemParam;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::tasks::{self, AsyncComputeTaskPool, Task};
use std::task::Poll;
use std::time::Instant;

#[derive(Component)]
pub(crate) struct MoneyRail;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    PaidTo,
    ReceivedFrom,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ConnectionKey {
    pub(super) peer: Option<String>,
    pub(super) direction: Direction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Connection {
    pub(super) key: ConnectionKey,
    pub(super) quantity: Quantity,
    pub(super) label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Quantity {
    Money(String),
    Labor(LaborAmount),
}

impl Quantity {
    pub(super) fn micros(&self) -> &str {
        match self {
            Self::Money(value) => value,
            Self::Labor(amount) => &amount.recorded_micro_hours,
        }
    }
}

/// A chosen direction within a foundation and county survives period reevaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ChosenLink {
    campaign: CampaignId,
    foundation: String,
    home: String,
    group: FlowGroup,
    measure: Measure,
    key: ConnectionKey,
}
impl ChosenLink {
    fn for_scope(scope: &Scope, key: &ConnectionKey) -> Self {
        Self {
            campaign: scope.context.campaign,
            foundation: scope.foundation.clone(),
            home: scope.county.clone(),
            group: scope.group,
            measure: scope.measure,
            key: key.clone(),
        }
    }
    fn admitted(&self, observation: &Observation) -> bool {
        observation.active()
            && self.campaign == observation.session.campaign
            && observation.session.foundation_digest.as_deref() == Some(self.foundation.as_str())
            && observation
                .selected
                .county()
                .is_some_and(|county| county.as_str() == self.home)
    }
}

// The SQL page reports inflow and outflow from the counterparty's perspective.
pub(super) fn connections(groups: &[FlowRow]) -> Vec<Connection> {
    let mut rows = Vec::new();
    for peer in groups {
        let prior = peer.comparison.as_ref();
        for (direction, micros, before) in [
            (
                Direction::PaidTo,
                &peer.current.inflow_micros,
                prior.map(|p| &p.inflow_micros),
            ),
            (
                Direction::ReceivedFrom,
                &peer.current.outflow_micros,
                prior.map(|p| &p.outflow_micros),
            ),
            (
                Direction::Internal,
                &peer.current.internal_micros,
                prior.map(|p| &p.internal_micros),
            ),
        ] {
            if micros != "0" || before.is_some_and(|value| value != "0") {
                rows.push(Connection {
                    key: ConnectionKey {
                        peer: peer.key.clone(),
                        direction,
                    },
                    label: peer.label.clone(),
                    quantity: Quantity::Money(micros.clone()),
                });
            }
        }
    }
    rows
}

pub(super) fn labor_connections(groups: &[LaborFlowRow]) -> Vec<Connection> {
    let mut rows = Vec::new();
    for peer in groups {
        let prior = peer.comparison.as_ref();
        for (direction, amount, before) in [
            (
                Direction::PaidTo,
                &peer.current.inbound,
                prior.map(|p| &p.inbound),
            ),
            (
                Direction::ReceivedFrom,
                &peer.current.outbound,
                prior.map(|p| &p.outbound),
            ),
            (
                Direction::Internal,
                &peer.current.within,
                prior.map(|p| &p.within),
            ),
        ] {
            if amount.movement_count != "0"
                || before.is_some_and(|value| value.movement_count != "0")
            {
                rows.push(Connection {
                    key: ConnectionKey {
                        peer: peer.key.clone(),
                        direction,
                    },
                    label: peer.label.clone(),
                    quantity: Quantity::Labor(amount.clone()),
                });
            }
        }
    }
    rows
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Measure {
    #[default]
    Money,
    Labor,
}

pub(super) enum Page {
    Money(Box<FlowPage>),
    Labor(Box<LaborFlowPage>),
}

impl Page {
    pub(super) fn total_groups(&self) -> u64 {
        match self {
            Self::Money(p) => p.total.groups,
            Self::Labor(p) => p.total.groups,
        }
    }

    pub(super) fn connections(&self) -> Vec<Connection> {
        match self {
            Self::Money(p) => connections(&p.groups),
            Self::Labor(p) => labor_connections(&p.groups),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Scope {
    pub(super) periods: Periods,
    pub(super) group: FlowGroup,
    pub(super) measure: Measure,
    pub(super) context: ObservationContext,
    pub(super) county: String,
    pub(super) foundation: String,
    pub(super) tick_hash: Option<String>,
}

#[derive(SystemParam)]
pub(super) struct Observation<'w> {
    pub(super) session: Res<'w, ObserverSession>,
    pub(super) frame: Res<'w, ObserverFrame>,
    pub(super) primary: Navigation<'w>,
    pub(super) ui: Res<'w, ObserverUiState>,
    pub(super) position: Navigation<'w>,
    pub(super) atlas: Res<'w, CountyAtlas>,
    pub(super) selected: Res<'w, Selection>,
    pub(super) counties: Res<'w, CountyMapScope>,
}

impl Observation<'_> {
    pub(super) fn active(&self) -> bool {
        self.primary.workspace() == Some(Workspace::Map)
            && self.ui.lens == MapLens::Money
            && self.position.perspective() == Perspective::FullObserver
    }

    pub(super) fn interactive(&self) -> bool {
        self.active()
            && self.position.world_clear()
            && !self.position.shows_dossier()
            && !self.position.shows_history()
    }

    pub(super) fn followable_county(&self, key: &ConnectionKey) -> Option<CountyGeoid> {
        let county = key.peer.as_deref()?.strip_prefix("county:")?;
        let drawn = self.atlas.index_of_fips(county)?;
        let county = county.parse().ok()?;
        (self.counties.contains(drawn) && !self.selected.is_in(county)).then_some(county)
    }

    pub(super) fn scope(
        &self,
        measure: Measure,
        periods: Periods,
        group: FlowGroup,
    ) -> Option<Scope> {
        if !self.active() {
            return None;
        }
        let frame = self.frame.for_session(&self.session)?;
        let selected = self.selected.drawn(&self.atlas)?;
        Some(Scope {
            group,
            periods: periods.available(self.session.viewed_tick),
            measure,
            context: self.session.context(),
            county: selected.fips.to_owned(),
            foundation: frame.foundation_digest.clone(),
            tick_hash: frame.tick_content_hash.clone(),
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Status {
    #[default]
    Waiting,
    Opening,
    Loading,
    /// The period's records are still being written, and go up to this earlier one.
    Publishing(Option<u64>),
    Failed(JournalError),
    Ready,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Diagram {
    #[default]
    Map,
    Sankey,
}

#[derive(Resource, Default)]
pub(crate) struct MoneyView {
    pub(super) industry: IndustrySources,
    pub(super) freight: Freight,
    pub(super) books: Books,
    pub(super) company: Accounts,
    pub(super) household: HouseholdReceipt,
    pub(super) geography: Locations,
    pub(super) diagram: Diagram,
    pub(super) measure: Measure,
    pub(super) scope: Option<Scope>,
    pub(super) offset: u64,
    pub(super) page: Option<Page>,
    pub(super) rows: Vec<Connection>,
    pub(super) selected: Option<ChosenLink>,
    pub(super) status: Status,
}

impl MoneyView {
    fn clear_selection_details(&mut self) {
        self.industry = IndustrySources::default();
        self.company = Accounts::default();
        self.household = HouseholdReceipt::default();
        self.geography = Locations::default();
    }

    pub(crate) fn render_mode(&self) -> RenderMode {
        if self.scope.is_none() {
            return RenderMode::Map3d;
        }
        if self.freight.enabled {
            return if self.diagram == Diagram::Map {
                RenderMode::FreightMap
            } else {
                RenderMode::FreightNetwork
            };
        }
        if self.company.is_open() {
            return self.company.mode();
        }
        if self.books.offset.is_some() {
            return RenderMode::CountyAccounts;
        }
        match (self.measure, self.diagram) {
            (Measure::Money, Diagram::Map) => RenderMode::MoneyMap,
            (Measure::Money, Diagram::Sankey) => RenderMode::MoneySankey,
            (Measure::Labor, Diagram::Map) => RenderMode::LaborMap,
            (Measure::Labor, Diagram::Sankey) => RenderMode::LaborSankey,
        }
    }

    pub(crate) fn shows_sankey(&self) -> bool {
        self.diagram == Diagram::Sankey && self.scope.is_some()
    }

    pub(super) fn selected_row(&self) -> Option<&Connection> {
        let selected = self.selected.as_ref()?;
        let scope = self.scope.as_ref()?;
        if scope.group != selected.group
            || scope.measure != selected.measure
            || scope.county != selected.home
            || scope.foundation != selected.foundation
            || scope.context.campaign != selected.campaign
        {
            return None;
        }
        self.rows.iter().find(|row| row.key == selected.key)
    }
}

/// A flow report, or how far the records go while the period's own aren't written.
enum Report {
    Written(Page),
    Behind(Option<u64>),
}

fn read_report(scope: &Scope, offset: u64) -> Result<Report, JournalError> {
    match read_page(scope, &flow_query(scope, offset)) {
        Ok(page) => Ok(Report::Written(page)),
        Err(JournalError::CoverageAbsent) => ObserverEconomyReader::from_observer_env()
            .map_err(JournalError::Observer)?
            .newest_recorded_period(scope.context.campaign, scope.context.tick)
            .map(Report::Behind),
        Err(error) => Err(error),
    }
}

struct PendingPage {
    scope: Scope,
    offset: u64,
    task: Task<Result<Report, JournalError>>,
}

impl PendingPage {
    fn start(scope: &Scope, offset: u64) -> Self {
        let requested = scope.clone();
        let queued = Instant::now();
        let task = AsyncComputeTaskPool::get().spawn(async move {
            let started = Instant::now();
            let result = read_report(&requested, offset);
            bevy::log::info!(target: "babylon_client::timing",
                stage = "authenticated_flow_report", campaign = %requested.context.campaign.as_uuid(),
                tick = requested.context.tick, generation = requested.context.generation,
                measure = ?requested.measure, offset, queue_us = (started - queued).as_micros(),
                elapsed_us = started.elapsed().as_micros(), success = matches!(result, Ok(Report::Written(_))),
                "Frame-bound flow report read completed");
            result
        });
        Self {
            scope: scope.clone(),
            offset,
            task,
        }
    }
}

#[derive(Resource, Default)]
struct Loader {
    pending: Option<PendingPage>,
    publication: Publication,
    retry_at: f64,
    delay: f64,
}

pub(super) fn flow_query(scope: &Scope, offset: u64) -> FlowQuery {
    FlowQuery {
        group: scope.group,
        peer: None,
        focus_group: Some(FlowGroup::Location),
        focus: Some(format!("county:{}", scope.county)),
        window: PeriodWindow {
            first: scope.context.tick,
            last: scope.context.tick,
        },
        comparison: scope.periods.window(scope.context.tick),
        offset,
        viewport_4269: None,
    }
}
pub(super) fn read_page(scope: &Scope, query: &FlowQuery) -> Result<Page, JournalError> {
    let tick_hash = scope
        .tick_hash
        .as_deref()
        .ok_or(JournalError::SourceChanged)?;
    let reader = ObserverEconomyReader::from_observer_env().map_err(JournalError::Observer)?;
    match scope.measure {
        Measure::Money => reader
            .economic_payment_flows_for_frame(
                scope.context.campaign,
                query,
                &scope.foundation,
                tick_hash,
            )
            .map(|page| Page::Money(Box::new(page))),
        Measure::Labor => reader
            .recorded_labor_flows_for_frame(
                scope.context.campaign,
                query,
                &scope.foundation,
                tick_hash,
            )
            .map(|page| Page::Labor(Box::new(page))),
    }
}

fn refresh_scope(observation: &Observation, view: &mut MoneyView, loader: &mut Loader) {
    let mode = view
        .scope
        .as_ref()
        .map_or(Periods::Current, |scope| scope.periods);
    let group = view.scope.as_ref().map_or(FlowGroup::Location, |s| s.group);
    let scope = observation.scope(view.measure, mode, group);
    let selection_refused = view
        .selected
        .as_ref()
        .is_some_and(|selected| !selected.admitted(observation));
    if view.scope != scope || selection_refused {
        let selected = view.selected.take().filter(|s| s.admitted(observation));
        let diagram = if observation.active() {
            view.diagram
        } else {
            Diagram::Map
        };
        let freight = if observation.active()
            && scope
                .as_ref()
                .zip(view.scope.as_ref())
                .is_some_and(|(a, b)| {
                    a.foundation == b.foundation && a.context.campaign == b.context.campaign
                }) {
            view.freight.next_frame()
        } else {
            Freight::default()
        };
        *view = MoneyView {
            freight,
            diagram,
            measure: if observation.active() {
                view.measure
            } else {
                Measure::Money
            },
            scope,
            selected,
            ..default()
        };
        loader.retry_at = 0.0;
        loader.delay = 1.0;
    }
}

fn update(
    observation: Observation,
    time: Res<Time<Real>>,
    mut view: ResMut<MoneyView>,
    mut loader: ResMut<Loader>,
) {
    if observation.session.is_changed()
        || observation.frame.is_changed()
        || observation.selected.is_changed()
        || observation.primary.is_changed()
        || observation.ui.is_changed()
    {
        refresh_scope(&observation, &mut view, &mut loader);
    }
    if !matches!(view.status, Status::Publishing(_)) || view.freight.enabled {
        loader.publication = default();
    }
    if let Some(pending) = &mut loader.pending {
        // PostgreSQL reads block within a worker. Drain an obsolete read before launching its successor.
        let Some(result) =
            tasks::block_on(tasks::futures_lite::future::poll_once(&mut pending.task))
        else {
            return;
        };
        if let Some(PendingPage { scope, offset, .. }) = loader.pending.take() {
            if view.scope.as_ref() == Some(&scope) && view.offset == offset {
                match result {
                    Ok(Report::Written(page)) => {
                        view.rows = page.connections();
                        view.page = Some(page);
                        view.status = Status::Ready;
                        bevy::log::info!(target: "babylon_client::timing",
                            stage = "flow_report_installed", campaign = %scope.context.campaign.as_uuid(),
                            tick = scope.context.tick, generation = scope.context.generation,
                            measure = ?scope.measure, offset, "Frame-bound flow report applied");
                    }
                    Ok(Report::Behind(written)) => {
                        view.status = Status::Publishing(written);
                        loader.retry_at = time.elapsed_secs_f64() + loader.delay;
                        loader.delay = (loader.delay * 2.0).clamp(1.0, 8.0);
                    }
                    Err(error) => view.status = Status::Failed(error),
                }
            }
        }
    }
    let Some(scope) = &view.scope else {
        return;
    };
    if view.freight.enabled {
        return;
    }
    if scope.context.tick == 0 {
        if view.status != Status::Opening {
            view.status = Status::Opening;
        }
        return;
    }
    if matches!(view.status, Status::Publishing(_)) {
        match loader.publication.poll(scope) {
            Poll::Pending => return,
            Poll::Ready(false) if time.elapsed_secs_f64() < loader.retry_at => return,
            Poll::Ready(_) => {}
        }
    } else if view.status != Status::Waiting {
        return;
    }
    loader.pending = Some(PendingPage::start(scope, view.offset));
    if !matches!(view.status, Status::Publishing(_)) {
        view.status = Status::Loading;
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Action {
    IndustrySources,
    CompanyAccounts(bool),
    HouseholdReceipt(bool),
    CompanyConsolidated(bool),
    CompanyInvestment {
        company: CompanyId,
        open: bool,
    },
    Freight(FreightCommand),
    Group(FlowGroup),
    Geography(i8),
    Diagram(Diagram),
    Measure(Measure),
    Select(ConnectionKey),
    Books {
        from: Option<u64>,
        to: Option<u64>,
    },
    Site {
        offset: u64,
        site: SiteId,
    },
    Page(u64),
    Compare(Periods),
    Follow,
    FollowLeg {
        aggregate: ConnectionKey,
        leg: ConnectionKey,
    },
    Frame,
    Retry,
}
#[derive(Component)]
pub(super) struct Target {
    pub(super) scope: Scope,
    pub(super) offset: u64,
    pub(super) action: Action,
}

impl Target {
    fn admitted(&self, observed: &Observation, view: &MoneyView) -> bool {
        observed.interactive()
            && view.offset == self.offset
            && view.scope.as_ref() == Some(&self.scope)
            && observed
                .scope(self.scope.measure, self.scope.periods, self.scope.group)
                .as_ref()
                == Some(&self.scope)
    }

    pub(super) fn destination_county(
        &self,
        observed: &Observation,
        view: &MoneyView,
    ) -> Option<CountyGeoid> {
        let selected = &view.selected_row()?.key;
        let endpoint = match &self.action {
            Action::Follow => selected,
            Action::FollowLeg { aggregate, leg }
                if aggregate == selected
                    && view.geography.rows().iter().any(|row| &row.key == leg) =>
            {
                leg
            }
            _ => return None,
        };
        observed.followable_county(endpoint)
    }
}

impl MoneyView {
    /// Reads another scope from the start. Only the measure and the kind of picture stay.
    fn start_over(&mut self, scope: &Scope, change: impl FnOnce(&mut Scope)) {
        let mut scope = scope.clone();
        change(&mut scope);
        *self = Self {
            scope: Some(scope),
            diagram: self.diagram,
            measure: self.measure,
            ..default()
        };
    }
}

pub(super) fn activate(
    target: &Target,
    observed: &Observation,
    view: &mut MoneyView,
    commands: &mut Commands,
) -> bool {
    if !target.admitted(observed, view) {
        return false;
    }
    if let Action::Freight(command) = &target.action {
        return view.freight.apply(command, &target.scope);
    }
    if view.freight.enabled && !matches!(target.action, Action::Diagram(_) | Action::Frame) {
        return false;
    }
    match &target.action {
        Action::IndustrySources if industry::selected(view).is_some() => view.industry.toggle(),
        Action::HouseholdReceipt(open) => return household::set_open(view, *open, commands),
        Action::CompanyAccounts(open) => {
            let id = company::selected(view);
            let changed = view.company.set_open(id, *open);
            if let Some(company) = id.filter(|_| changed && *open) {
                let company = ShareLineKind::Company(company.as_bytes());
                commands.queue(move |world: &mut World| {
                    world
                        .resource_mut::<Selection>()
                        .pick_company(Some(company));
                });
            }
            return changed;
        }
        Action::CompanyInvestment { company, open } => {
            return company::selected(view) == Some(*company)
                && view.company.show_investment(*company, *open);
        }
        Action::CompanyConsolidated(next) => return view.company.show_consolidated(*next),
        Action::Books { from, to } if target.scope.measure == Measure::Money => {
            return view.books.navigate(*from, *to)
        }
        Action::Site { offset, site } if target.scope.measure == Measure::Money => {
            return view
                .books
                .open_site(*site, *offset, observed, &target.scope, commands)
        }
        Action::Compare(periods)
            if target.scope.context.tick > 1 && *periods != target.scope.periods =>
        {
            let selected = view.selected.take();
            view.start_over(&target.scope, |scope| scope.periods = *periods);
            view.selected = selected;
        }
        Action::Group(group) if *group != target.scope.group => {
            view.start_over(&target.scope, |scope| scope.group = *group);
        }
        Action::Geography(delta) => return view.geography.navigate(*delta),
        Action::Diagram(diagram) => view.diagram = *diagram,
        Action::Measure(measure) if *measure != target.scope.measure => {
            view.measure = *measure;
            view.start_over(&target.scope, |scope| scope.measure = *measure);
        }
        Action::Select(key) if view.rows.iter().any(|row| &row.key == key) => {
            let next = ChosenLink::for_scope(&target.scope, key);
            if view.selected.as_ref() != Some(&next) {
                view.clear_selection_details();
            }
            view.selected = Some(next);
        }
        Action::Page(offset)
            if view
                .page
                .as_ref()
                .is_some_and(|p| *offset < p.total_groups()) =>
        {
            view.clear_selection_details();
            view.offset = *offset;
            view.page = None;
            view.rows.clear();
            view.status = Status::Waiting;
        }
        Action::Frame => {
            commands.trigger(geometry::FrameConnections {
                scope: target.scope.clone(),
                offset: target.offset,
            });
        }
        Action::Follow | Action::FollowLeg { .. } => {
            let Some(county) = target.destination_county(observed, view) else {
                return false;
            };
            commands.queue(move |world: &mut World| {
                world.resource_mut::<Selection>().stand_in(Some(county));
            });
        }
        Action::Retry if matches!(view.status, Status::Failed(_)) => view.status = Status::Waiting,
        _ => return false,
    }
    true
}

// The rail uses the same UI interaction source as the observer shell buttons.
// Map geometry still resolves the actual mesh hit from its picking event.
pub(super) fn press_rail(
    rows: Query<(Entity, &Interaction, &Target), Changed<Interaction>>,
    observation: Observation,
    mut view: ResMut<MoneyView>,
    mut commands: Commands,
    mut focus: Option<ResMut<InputFocus>>,
) {
    for (entity, interaction, target) in &rows {
        if *interaction != Interaction::Pressed
            || !activate(target, &observation, &mut view, &mut commands)
        {
            continue;
        }
        if let Some(focus) = focus.as_deref_mut() {
            focus.set(entity, FocusCause::Pressed);
        }
    }
}

pub(super) fn pointer(
    event: On<PointerClick>,
    targets: Query<&Target>,
    obs: Observation,
    mut view: ResMut<MoneyView>,
    mut commands: Commands,
) {
    if event.button == PointerButton::Primary {
        if let Ok(target) = targets.get(event.entity) {
            activate(target, &obs, &mut view, &mut commands);
        }
    }
}
pub(super) fn keyboard(
    event: On<ObserverKeyboardActivate>,
    targets: Query<&Target>,
    obs: Observation,
    mut view: ResMut<MoneyView>,
    mut commands: Commands,
) {
    if let Ok(target) = targets.get(event.entity) {
        if event.context.as_ref() == Some(&target.scope.context) {
            activate(target, &obs, &mut view, &mut commands);
        }
    }
}

pub(in crate::observer_map3d) fn install(app: &mut App) {
    app.init_resource::<MoneyView>()
        .init_resource::<FreightSource>()
        .add_systems(
            Update,
            freight::update.after(update).before(ObserverSet::Paint),
        )
        .add_systems(Update, freight_plot::paint.in_set(ObserverSet::Paint))
        .add_systems(Update, freight_rail::detail.after(rail::paint))
        .add_systems(Update, company::paint_investment.after(rail::paint))
        .init_resource::<Loader>()
        .init_resource::<IndustryWorker>()
        .add_systems(
            Update,
            industry::update.after(update).before(ObserverSet::Paint),
        )
        .init_resource::<BooksWorker>()
        .init_resource::<LocationWorker>()
        .add_systems(
            Update,
            household::update.after(update).before(ObserverSet::Paint),
        )
        .init_resource::<CompanyWorker>()
        .add_systems(
            Update,
            company::update.after(update).before(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            geographic_legs::update
                .after(update)
                .before(ObserverSet::Paint),
        )
        .add_observer(geometry::frame_connections)
        .add_systems(
            Update,
            geometry::frame_freight_on_entry.after(super::super::sync_camera),
        )
        .add_systems(
            Update,
            books::update.after(update).before(ObserverSet::Paint),
        )
        .add_systems(Update, press_rail.in_set(ObserverSet::Input))
        .add_systems(Update, update.after(MapScopeSet).before(ObserverSet::Paint))
        .add_systems(
            Update,
            (rail::paint, geometry::render, sankey::paint).in_set(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            geographic_legs::draw_locations
                .after(rail::paint)
                .before(rail::highlight),
        )
        .add_systems(Update, rail::highlight.after(rail::paint));
}
