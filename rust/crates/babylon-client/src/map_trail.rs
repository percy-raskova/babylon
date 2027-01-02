//! The strip over the map: how close it stands, and the ways in and out.

use babylon_kernel::geography::CountyGeoid;
use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;

use super::{
    ObserverButton, ObserverButtonCaption, ObserverCommand, ObserverFontRole, ObserverUiState,
};
use crate::atlas::CountyAtlas;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::map::{CountyMapScope, HoveredCounty, UsState};
use crate::map_economy_lens::MapLens;
use crate::navigation::{Navigation, Workspace};
use crate::observer_layout::UNDER_THE_BARS;
use crate::observer_map3d::money_map::MoneyView;
use crate::observer_theme as theme;
use crate::selection::Selection;
use crate::ui;

/// The strip over the map that says how close it stands and leads back.
#[derive(Component)]
pub(super) struct MapTrail;

/// The words of the strip.
#[derive(Component, Clone, Copy)]
pub(super) enum TrailText {
    /// The land that shows.
    Place,
    /// What a press on the land does, or what it holds.
    Hint,
}

/// The strip over the top left of the map: the land that shows, and the ways in and out of it.
pub(super) fn spawn(commands: &mut Commands) {
    let mut strip = super::row();
    strip.position_type = PositionType::Absolute;
    strip.left = px(24);
    strip.top = px(UNDER_THE_BARS + 6.0);
    strip.padding = UiRect::axes(px(8), px(4));
    commands
        .spawn((
            strip,
            ui::glass(),
            ZIndex(6),
            Visibility::Hidden,
            MapTrail,
            crate::observer_map3d::symbols::MapObstruction,
            TabGroup::new(5),
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_children(|strip| {
            super::button(strip, "United States [Esc]", ObserverCommand::WholeCountry);
            strip.spawn((
                super::role_label("", 22.0, theme::PAPER, ObserverFontRole::Display),
                TrailText::Place,
            ));
            super::button(
                strip,
                "Open a state [O]",
                ObserverCommand::OpenSelectedState,
            );
            strip.spawn((super::label("", 14.0, theme::GRAY), TrailText::Hint));
        });
}

fn counted_counties(count: usize) -> String {
    format!("{count} {}", if count == 1 { "county" } else { "counties" })
}

/// What the strip over the map says: the land that shows, the hint beside it, and the name on the
/// control that opens the selected county's state.
#[derive(Debug, PartialEq, Eq)]
struct TrailWords {
    place: &'static str,
    hint: String,
    open: Option<String>,
}

impl TrailWords {
    fn new(
        open: Option<UsState>,
        pointed: Option<UsState>,
        selected: Option<UsState>,
        counties: impl Fn(UsState) -> usize,
    ) -> Self {
        let other = pointed.filter(|state| Some(*state) != open).map(|state| {
            format!(
                "Press to open {}, {}",
                state.name(),
                counted_counties(counties(state))
            )
        });
        match open {
            Some(state) => Self {
                place: state.name(),
                hint: other.unwrap_or_else(|| counted_counties(counties(state))),
                open: None,
            },
            None => Self {
                place: "United States",
                hint: other.unwrap_or_else(|| "Press a state to open it".into()),
                open: selected.map(|state| format!("Open {} [O]", state.name())),
            },
        }
    }
}

fn state_of(county: Option<CountyGeoid>) -> Option<UsState> {
    UsState::of_county(county?.as_str())
}

#[derive(SystemParam)]
pub(super) struct TrailView<'w> {
    position: Navigation<'w>,
    ui: Res<'w, ObserverUiState>,
    money: Option<Res<'w, MoneyView>>,
    atlas: Res<'w, CountyAtlas>,
    scope: Option<Res<'w, CountyMapScope>>,
    selected: Res<'w, Selection>,
    hovered: Res<'w, HoveredCounty>,
}

impl TrailView<'_> {
    /// Whether the land shows, with nothing drawn in its place.
    fn shows_land(&self) -> bool {
        self.position.workspace() == Some(Workspace::Map)
            && self.position.world_live()
            && !(self.ui.lens == MapLens::Money
                && self.money.as_deref().is_some_and(MoneyView::shows_sankey))
    }

    fn words(&self) -> TrailWords {
        TrailWords::new(
            self.position.open_state(),
            state_of(self.hovered.0),
            state_of(self.selected.county()),
            |state| {
                self.scope.as_ref().map_or(0, |scope| {
                    scope.counties_of(&self.atlas, Some(state)).count()
                })
            },
        )
    }
}

/// Shows the strip while the land shows, and writes what it says.
pub(super) fn paint(
    view: TrailView,
    mut strips: Query<&mut Visibility, With<MapTrail>>,
    mut words: Query<(&TrailText, &mut Text), Without<ObserverButtonCaption>>,
    mut captions: Query<(&ObserverButtonCaption, &mut Text), Without<TrailText>>,
    mut buttons: Query<(&ObserverButton, &mut Node)>,
) {
    let shows = view.shows_land();
    for mut visibility in &mut strips {
        visibility.set_if_neq(if shows {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    if !shows {
        return;
    }
    let trail = view.words();
    for (kind, mut text) in &mut words {
        let value = match kind {
            TrailText::Place => trail.place,
            TrailText::Hint => &trail.hint,
        };
        if text.0 != value {
            value.clone_into(&mut text.0);
        }
    }
    if let Some(open) = &trail.open {
        for (_, mut text) in captions
            .iter_mut()
            .filter(|(caption, _)| caption.0 == ObserverCommand::OpenSelectedState)
        {
            if text.0 != *open {
                text.0.clone_from(open);
            }
        }
    }
    for (button, mut node) in &mut buttons {
        let shows = match button.command {
            ObserverCommand::WholeCountry => view.position.open_state().is_some(),
            ObserverCommand::OpenSelectedState => trail.open.is_some(),
            _ => continue,
        };
        let display = if shows { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(county: &str) -> UsState {
        UsState::of_county(county).expect("a state")
    }

    fn words(open: Option<&str>, pointed: Option<&str>, selected: Option<&str>) -> TrailWords {
        TrailWords::new(
            open.map(state),
            pointed.map(state),
            selected.map(state),
            |held| if held == state("11001") { 1 } else { 83 },
        )
    }

    #[test]
    fn over_the_country_the_strip_says_how_to_go_in() {
        let trail = words(None, None, Some("26163"));
        assert_eq!(trail.place, "United States");
        assert_eq!(trail.hint, "Press a state to open it");
        assert_eq!(trail.open.as_deref(), Some("Open Michigan [O]"));
        assert_eq!(
            words(None, Some("26163"), None),
            TrailWords {
                place: "United States",
                hint: "Press to open Michigan, 83 counties".into(),
                open: None,
            }
        );
    }

    #[test]
    fn in_a_state_the_strip_names_it_and_counts_what_it_holds() {
        let trail = words(Some("26163"), Some("26161"), Some("26163"));
        assert_eq!(
            (trail.place, trail.hint.as_str()),
            ("Michigan", "83 counties")
        );
        assert_eq!(trail.open, None, "the state is open already");
        assert_eq!(
            words(Some("26163"), Some("11001"), None).hint,
            "Press to open District of Columbia, 1 county"
        );
    }
}
