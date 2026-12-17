//! The pressable control bundle the observer shell spawns.

use crate::ui::Interaction;
use bevy::ecs::bundle::Bundle;
use bevy::ui::FocusPolicy;
use bevy::ui_widgets::Button;

/// The bundle a pressable control needs while the shell runs the inherited
/// interaction state machine: Bevy 0.20's button marker contributes only
/// accessibility, so the interaction component and its blocking focus policy are
/// declared here explicitly (Bevy 0.18's `Button` required both).
pub(crate) fn pressable() -> impl Bundle {
    (Button, Interaction::default(), FocusPolicy::Block)
}

/// A primary pointer click on `entity`, as picking would deliver it.
#[cfg(test)]
pub(crate) fn primary_click(entity: bevy::prelude::Entity) -> bevy::prelude::PointerClick {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::backend::HitData;
    use bevy::picking::pointer::{Location, PointerButton, PointerId};
    use bevy::prelude::{Entity, Pointer, PointerClick, Vec2};
    use std::time::Duration;

    PointerClick {
        entity,
        pointer: Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 0,
                    height: 0,
                },
                position: Vec2::ZERO,
            },
        ),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        duration: Duration::ZERO,
        count: 1,
    }
}
