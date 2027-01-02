//! What stands in the field of Work while the workplaces of a place are listed and none of them is chosen.

use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{InterfaceFonts, Theme};
use bevy::prelude::*;

use crate::atlas::CountyAtlas;
use crate::classes::labels;
use crate::navigation::{Navigation, Workspace};
use crate::observer_ui::ObserverViewport;
use crate::production::view::{self, ProductionNavigation};
use crate::selection::Selection;

const WORDS: &str =
    "Choose a workplace at the right. What it buys, what it makes and who gets it show here.";

/// The words that stand in the field, and the place they are about.
#[derive(Component)]
pub(super) struct Begin(String);

/// Says what to do where the field would be dark. A workplace that is chosen takes the words away.
pub(super) fn begin(
    mut commands: Commands,
    (screen, navigation, selected): (Navigation, Res<ProductionNavigation>, Res<Selection>),
    atlas: Option<Res<CountyAtlas>>,
    (theme, fonts): (Option<Res<Theme>>, Option<Res<InterfaceFonts>>),
    (viewport, scale): (Res<ObserverViewport>, Option<Res<UiScale>>),
    mut shown: Query<(Entity, &Begin, &mut Node)>,
) {
    let lists = screen.workspace() == Some(Workspace::Production)
        && navigation.county_open
        && selected.site().is_none();
    let place = lists.then(|| {
        let listed = (selected.county(), selected.region());
        view::listed_name(atlas.as_deref(), listed)
    });
    let mut stands = false;
    for (words, begin, mut node) in &mut shown {
        if place.as_ref() != Some(&begin.0) {
            commands.entity(words).despawn();
            continue;
        }
        stands = true;
        if let Some(bounds) = viewport.0 {
            let scale = scale.as_ref().map_or(1.0, |scale| scale.0);
            labels::set_box(&mut node, bounds.min / scale, Some(bounds.size() / scale));
        }
    }
    let (Some(place), Some(theme), Some(fonts), false) = (place, theme, fonts, stands) else {
        return;
    };
    let mut field = lay_out::centred(lay_out::rank(0.0));
    field.position_type = PositionType::Absolute;
    let field = commands
        .spawn((Begin(place.clone()), field, Pickable::IGNORE))
        .id();
    labels::stand_in(&mut commands, field, *theme, &fonts, (&place, WORDS));
}
