//! Household customers in the selected retailer’s disclosed production account.
use super::view;
use super::{
    accounting, navigation, readings, ProductionCommand, ProductionNavigation,
    ProductionObservation, ProductionReadingSection,
};
use crate::atlas::CountyAtlas;
use crate::cli;
use crate::navigation::Workspace;
use crate::navigation::{Navigation, NavigationSnapshot};
use crate::observer::ObservationContext;
use crate::observer_io::ObservationCache;
use crate::observer_map3d::money_map::household::{self, HouseholdRead};
use crate::observer_theme as theme;
use crate::observer_ui::ObserverUiState;
use crate::selection::Selection;
use crate::turn_on_screen::TurnOnScreen;
use crate::ui::Interaction;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::production_observation::ProductionSnapshot;
use babylon_persistence::{national_economy, ProductionHouseholdAccount};
use bevy::a11y::AccessibilityNode;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;

#[derive(Component)]
pub(super) struct Rows;

pub(super) fn served(
    snapshot: &ProductionSnapshot,
    retailer: &str,
    principal: FinalDemandPrincipalId,
    period: u64,
) -> bool {
    served_at(snapshot, retailer, principal, period, None)
}

pub(super) fn served_at(
    snapshot: &ProductionSnapshot,
    retailer: &str,
    principal: FinalDemandPrincipalId,
    period: u64,
    county: Option<&str>,
) -> bool {
    snapshot.household_accounts.iter().any(|row| {
        county.is_none_or(|fips| matches!(row.location, EconomicLocation::County(c) if c.geoid().as_str() == fips))
            && row.retailer_site_id == retailer
            && cli::identity_bytes(&row.demand_principal_id) == Some(principal.as_bytes())
            && row
                .completed
                .as_ref()
                .is_some_and(|done| done.period == period)
    })
}

#[derive(Component, Clone, PartialEq, Eq)]
pub(super) enum CustomerControl {
    Open {
        principal: FinalDemandPrincipalId,
        good: String,
        unit: String,
    },
    Back,
}

impl CustomerControl {
    fn open(principal: FinalDemandPrincipalId, row: &ProductionHouseholdAccount) -> Self {
        Self::Open {
            principal,
            good: row.good_id.clone(),
            unit: row.unit_id.clone(),
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct CustomerScope {
    context: ObservationContext,
    retailer: String,
    household: Option<FinalDemandPrincipalId>,
    authorized: bool,
}

#[derive(Default)]
pub(super) struct Controls {
    scope: Option<CustomerScope>,
    origin: Option<CustomerControl>,
}

impl Controls {
    fn focus_after(
        &mut self,
        next: Option<&CustomerScope>,
        current: Option<CustomerControl>,
        snapshot: Option<&ProductionSnapshot>,
    ) -> Option<CustomerControl> {
        let new = next.filter(|scope| scope.authorized)?;
        let old = self.scope.as_ref().filter(|scope| {
            scope.authorized
                && scope.retailer == new.retailer
                && scope.context.campaign == new.context.campaign
                && scope.context.perspective == new.context.perspective
        });
        let current = old.and(current);
        match (old.and_then(|scope| scope.household), new.household) {
            (None, Some(id)) => {
                self.origin = current
                    .filter(|target| matches!(target, CustomerControl::Open { principal, .. } if *principal == id))
                    .or_else(|| {
                        // The county warning opens this household's food row directly.
                        let food = national_economy::commodity_good_id("food").as_bytes();
                        let row = snapshot?.household_accounts.iter().find(|row| {
                            row.retailer_site_id == new.retailer
                                && cli::identity_bytes(&row.demand_principal_id) == Some(id.as_bytes())
                                && cli::identity_bytes(&row.good_id) == Some(food)
                        })?;
                        Some(CustomerControl::open(id, row))
                    });
                Some(CustomerControl::Back)
            }
            (Some(_), None) => self.origin.take(),
            _ => current,
        }
    }
}

pub(super) fn rebuild_rows(
    mut commands: Commands,
    roots: Query<Entity, With<Rows>>,
    (observation, view): (ProductionObservation, Navigation),
    (navigation, selected): (Res<ProductionNavigation>, Res<Selection>),
    controls: Query<(&CustomerControl, &Interaction)>,
    mut focus: Option<ResMut<InputFocus>>,
    mut previous: Local<Controls>,
) {
    if !view.is_changed()
        && !observation.frame.is_changed()
        && !observation.state.is_changed()
        && !navigation.is_changed()
        && !selected.is_changed()
    {
        return;
    }
    let Ok(root) = roots.single() else { return };
    let snapshot = observation
        .frame
        .for_session(&observation.state)
        .and_then(|frame| frame.production.as_ref());
    let next = selected
        .site()
        .filter(|_| {
            view.workspace() == Some(Workspace::Production)
                && snapshot.is_some()
                && view.shows_readings()
                && navigation.reading_section == ProductionReadingSection::Flow
        })
        .map(|site| CustomerScope {
            context: observation.state.context(),
            retailer: site.to_owned(),
            household: selected.household(),
            authorized: accounting::authorized(&observation.state),
        });
    if previous.scope == next && !observation.frame.is_changed() {
        return;
    }
    // A pointer press may start on a different row than the keyboard focus.
    let current = controls
        .iter()
        .find(|(_, interaction)| **interaction == Interaction::Pressed)
        .map(|(row, _)| row)
        .or_else(|| {
            focus
                .as_ref()?
                .get()
                .and_then(|entity| controls.get(entity).ok().map(|(row, _)| row))
        })
        .cloned();
    let restore = previous.focus_after(next.as_ref(), current, snapshot);
    previous.scope = next;
    let mut rows = commands.entity(root);
    rows.despawn_related::<Children>();
    if let Some((scope, snapshot)) = previous.scope.as_ref().zip(snapshot) {
        rows.with_children(|parent| {
            render_customers(parent, scope, snapshot, |target, entity| {
                if restore.as_ref() == Some(target) {
                    if let Some(focus) = focus.as_deref_mut() {
                        focus.set(entity, FocusCause::Navigated);
                    }
                }
            });
        });
    }
}

fn render_customers(
    parent: &mut ChildSpawnerCommands,
    scope: &CustomerScope,
    snapshot: &ProductionSnapshot,
    mut rendered: impl FnMut(&CustomerControl, Entity),
) {
    if scope.household.is_some() && scope.authorized {
        let entity = customer_button(
            parent,
            "Back to retailer".into(),
            ProductionCommand::Reading(ProductionReadingSection::Flow),
            CustomerControl::Back,
        );
        rendered(&CustomerControl::Back, entity);
        return;
    }
    for row in snapshot
        .household_accounts
        .iter()
        .filter(|row| row.retailer_site_id == scope.retailer)
    {
        let summary = readings::customer_summary(row);
        let principal =
            cli::identity_bytes(&row.demand_principal_id).map(FinalDemandPrincipalId::from_bytes);
        let admitted = scope.authorized
            && row
                .completed
                .as_ref()
                .is_some_and(|done| done.period == scope.context.tick);
        if let Some(principal) = principal.filter(|_| admitted) {
            let target = CustomerControl::open(principal, row);
            let entity = customer_button(
                parent,
                format!(
                    "Open household receipt · {}\n{summary}",
                    &row.demand_principal_id[..8]
                ),
                ProductionCommand::Household {
                    site_id: scope.retailer.clone(),
                    principal,
                    context: scope.context.clone(),
                },
                target.clone(),
            );
            rendered(&target, entity);
        } else {
            parent.spawn(view::text(summary, 15.0, theme::PAPER));
        }
    }
}

fn customer_button(
    parent: &mut ChildSpawnerCommands,
    label: String,
    command: ProductionCommand,
    target: CustomerControl,
) -> Entity {
    let mut entity = parent.spawn((view::button_node(command), target));
    entity.with_child(view::text(label.clone(), 15.0, theme::PAPER));
    entity
        .entry::<AccessibilityNode>()
        .and_modify(move |mut node| node.set_label(label));
    entity.id()
}

#[derive(Resource, Default)]
pub(crate) struct Receipt {
    request: Option<HouseholdRead>,
    text: Option<String>,
}
impl Receipt {
    pub(super) fn text(&self) -> &str {
        self.text
            .as_deref()
            .unwrap_or("Reading the household receipt…")
    }
}

fn request(
    observation: &ProductionObservation,
    navigation: &ProductionNavigation,
    selected: &Selection,
    position: NavigationSnapshot,
) -> Option<HouseholdRead> {
    let principal = selected.household()?;
    if !accounting::authorized(&observation.state)
        || navigation.reading_section != ProductionReadingSection::Flow
    {
        return None;
    }
    let frame = observation.frame.for_session(&observation.state)?;
    let snapshot = frame.production.as_ref()?;
    let site = selected.site()?;
    if !navigation::readings_panel_visible(position, Some(snapshot))
        || !served(snapshot, site, principal, frame.resolve_tick)
    {
        return None;
    }
    Some(HouseholdRead {
        turn: TurnOnScreen::of(&observation.state, &observation.frame)
            .filter(|turn| turn.closed().is_some())?,
        principal,
        retailer: Some(site.to_owned()),
    })
}

pub(super) fn update(
    observation: ProductionObservation,
    navigation: Res<ProductionNavigation>,
    selected: Res<Selection>,
    ui: Res<ObserverUiState>,
    position: Navigation,
    (cache, atlas): (Option<Res<ObservationCache>>, Res<CountyAtlas>),
    mut receipt: ResMut<Receipt>,
) {
    if !observation.frame.is_changed()
        && !observation.state.is_changed()
        && !navigation.is_changed()
        && !selected.is_changed()
        && !position.is_changed()
        && !ui.is_changed()
        && !position.is_changed()
    {
        return;
    }
    let current = request(&observation, &navigation, &selected, position.snapshot());
    if receipt.request != current {
        receipt.text = current.as_ref().map(|key| {
            let result = key.read(cache.as_deref(), &observation.state, &observation.frame);
            household::sections(Some(&result), &atlas).join("\n\n")
        });
        receipt.request = current;
    }
}
