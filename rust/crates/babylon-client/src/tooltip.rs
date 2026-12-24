//! What every tooltip of the client shares: the lines a resolver composes, and how a box's
//! body is filled from them (ADR353).
//!
//! The kit opens a box and asks for its body by an opaque key. Each screen owns its keys and
//! its resolver, and composes a [`Composed`] from the snapshot it holds in memory. This module
//! spawns the body in the kit's look, and marks a link in the last box as a page link.

use crate::navigation::{Navigation, Place, Screen};
use babylon_interface::kit::{
    self, AnchorReach, TooltipAnchor, TooltipKey, TooltipState, TooltipSystems,
};
use babylon_interface::theme::{text, ColorToken, InterfaceFonts, Theme, TypeStyle};
use bevy::ecs::schedule::common_conditions;
use bevy::prelude::{
    App, Changed, Commands, Entity, IntoScheduleConfigs, Local, Plugin, Query, ResMut, State, Text,
    Update,
};

/// One piece of a tooltip line: words, or a link that anchors the tooltip of another key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    /// Plain words.
    Words(String),
    /// Words that anchor the tooltip of `key`; a click on them asks for its page.
    Link {
        /// What the link opens.
        key: TooltipKey,
        /// The words the link shows.
        words: String,
    },
}

/// A composed tooltip: its heading and its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Composed {
    /// The heading of the box.
    pub(crate) heading: String,
    /// The lines under it, each a row of spans.
    pub(crate) lines: Vec<Vec<Span>>,
}

/// `count` with the noun that agrees with it: "1 visit", "2 visits".
pub(crate) fn counted(count: u128, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        crate::human_numbers::grouped(count),
        if count == 1 { one } else { many }
    )
}

/// Fills the body of an opened box with `composed`.
pub(crate) fn spawn_body(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    body: Entity,
    composed: &Composed,
) {
    commands.entity(body).with_child(text::text(
        &theme,
        fonts,
        TypeStyle::BodyStrong,
        ColorToken::Ink,
        &composed.heading,
    ));
    for spans in &composed.lines {
        let row = kit::tooltip_line(commands);
        for span in spans {
            let shown = match span {
                Span::Words(words) => commands.spawn(text::text(
                    &theme,
                    fonts,
                    TypeStyle::BodySm,
                    ColorToken::InkMuted,
                    words,
                )),
                Span::Link { key, words } => commands.spawn((
                    text::text(
                        &theme,
                        fonts,
                        TypeStyle::BodySmStrong,
                        ColorToken::Gold,
                        words,
                    ),
                    TooltipAnchor(key.clone()),
                )),
            }
            .id();
            commands.entity(row).add_child(shown);
        }
        commands.entity(body).add_child(row);
    }
}

/// A link in the last box reads as a page link: the kit marks it, and the arrow says so.
fn mark_page_links(mut texts: Query<(&mut Text, &AnchorReach), Changed<AnchorReach>>) {
    for (mut shown, reach) in &mut texts {
        let arrow = " \u{203a}";
        let has = shown.0.ends_with(arrow);
        match reach {
            AnchorReach::Page if !has => shown.0.push_str(arrow),
            AnchorReach::NextBox if has => {
                let kept = shown.0.len() - arrow.len();
                shown.0.truncate(kept);
            }
            _ => {}
        }
    }
}

/// Closes every box when the player goes to another page. A box opened from a control stands
/// where the pointer is, so without this the click on that control leaves its box, with the
/// pointer resting in it, over the page the click opened.
fn close_with_the_page(
    mut commands: Commands,
    position: Navigation,
    mut state: ResMut<TooltipState>,
    mut shown: Local<Option<Place>>,
) {
    let place = position.place();
    if *shown != place {
        *shown = place;
        state.close_all(&mut commands);
    }
}

/// Marks page links and closes boxes left behind, for every screen's tooltips. A screen that fills tooltip bodies adds it
/// with [`install`].
struct ClientTooltipPlugin;

impl Plugin for ClientTooltipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                mark_page_links.after(TooltipSystems::Place),
                close_with_the_page
                    .before(TooltipSystems::Step)
                    .run_if(common_conditions::resource_exists::<State<Screen>>),
            ),
        );
    }
}

/// Adds what the client's tooltips share, once, whichever screen asks first.
pub(crate) fn install(app: &mut App) {
    if !app.is_plugin_added::<ClientTooltipPlugin>() {
        app.add_plugins(ClientTooltipPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::counted;

    #[test]
    fn a_count_agrees_with_its_noun() {
        assert_eq!(counted(0, "visit", "visits"), "0 visits");
        assert_eq!(counted(1, "visit", "visits"), "1 visit");
        assert_eq!(counted(2, "visit", "visits"), "2 visits");
        assert_eq!(counted(1200, "hour", "hours"), "1,200 hours");
    }
}
