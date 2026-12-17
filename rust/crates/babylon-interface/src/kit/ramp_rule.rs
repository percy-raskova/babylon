//! The ramp rule.

use bevy::prelude::{Commands, Component, Entity, Node, Val};

use crate::theme::{themed, Theme, STROKE_HEAVY};

/// A thin rule of five hard bands from crimson to gold.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct RampRule;

/// Spawns a ramp rule across its parent and returns its entity.
pub fn ramp_rule(commands: &mut Commands, theme: &Theme) -> Entity {
    commands
        .spawn((
            RampRule,
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(STROKE_HEAVY),
                ..Node::default()
            },
            themed::ramp(theme),
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{App, Node, Val};
    use bevy::ui::{BackgroundGradient, Gradient};

    use super::RampRule;
    use crate::kit::ramp_rule;
    use crate::kit::test_support;
    use crate::theme::{ColorToken, Theme, ThemedRamp, STROKE_HEAVY};

    #[test]
    fn a_ramp_rule_is_a_4px_bar_of_five_hard_bands_and_repaints() {
        let mut app = test_support::kit_app();
        let entity = test_support::spawn_with(&mut app, |commands, theme, _| {
            ramp_rule::ramp_rule(commands, theme)
        });
        let node = app.world().entity(entity);
        assert!(node.contains::<RampRule>());
        assert!(node.contains::<ThemedRamp>());
        assert_eq!(
            node.get::<Node>().map(|n| n.height),
            Some(Val::Px(STROKE_HEAVY))
        );
        let colors = |app: &App| match app
            .world()
            .entity(entity)
            .get::<BackgroundGradient>()
            .and_then(|g| g.0.first())
        {
            Some(Gradient::Linear(linear)) => {
                linear.stops.iter().map(|s| s.color).collect::<Vec<_>>()
            }
            _ => Vec::new(),
        };
        let play = Theme::play();
        let before = colors(&app);
        assert_eq!(before.len(), 10);
        assert_eq!(before[0], play.color(ColorToken::Crimson));
        assert_eq!(before[9], play.color(ColorToken::Gold));
        assert_eq!(
            before,
            play.ramp_bands()
                .iter()
                .flat_map(|c| [*c, *c])
                .collect::<Vec<_>>()
        );
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        assert_eq!(
            colors(&app)[0],
            Theme::observer().color(ColorToken::Crimson)
        );
        test_support::assert_every_node_square(&mut app);
    }
}
