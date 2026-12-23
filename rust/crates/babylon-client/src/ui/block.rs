//! The one look of a control that can be pressed: a block that stands proud of its plate.
//!
//! A screen says how its control stands and what the control is for. How that looks, at rest and under the
//! pointer, is decided here for every screen: the block lifts under the pointer, goes down when it is
//! pressed, stays latched while it is the choice made, and lies flat while it is shut. The rise says the
//! state, so no state is told by colour alone.

use super::{self as ui, Interaction};
use crate::observer_theme as theme;
use babylon_interface::theme::{
    cut_images, ColorToken, CutBlockSpec, InterfaceSystems, Rise, ThemedCutBlock,
};
use bevy::prelude::*;
use bevy::ui::{UiTransform, Val2};

/// What a press on a control would do now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Stand {
    /// It acts.
    #[default]
    Ready,
    /// It is the choice already made.
    Chosen,
    /// It acts, and it is the step that moves the game on.
    Next,
    /// It does nothing now.
    Shut,
}

/// A control drawn as a block. A painter sets it; [`press_blocks`] draws it.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) stand: Stand,
    /// The colour of what the control is for.
    pub(crate) accent: ColorToken,
    /// The face it is cut from.
    pub(crate) face: ColorToken,
}

impl Block {
    pub(crate) const fn new(accent: ColorToken) -> Self {
        Self {
            stand: Stand::Ready,
            accent,
            face: ColorToken::PlateRaised,
        }
    }

    pub(crate) const fn standing(self, stand: Stand) -> Self {
        Self { stand, ..self }
    }

    /// The drawing of this block under `interaction`.
    pub(crate) const fn drawing(self, interaction: Interaction) -> CutBlockSpec {
        let quiet = matches!(self.accent, ColorToken::Chrome3);
        let (edge, face, wash, rise) = match (self.stand, interaction) {
            (Stand::Shut, _) => (ColorToken::Chrome4, ColorToken::Field, 0, Rise::Down),
            (_, Interaction::Pressed) => (self.accent, self.face, 44, Rise::Down),
            (Stand::Next, Interaction::Hovered) => (ColorToken::Ink, self.face, 64, Rise::Lifted),
            (Stand::Next, Interaction::None) => (self.accent, self.face, 46, Rise::Rest),
            (Stand::Chosen, Interaction::Hovered) => {
                (ColorToken::Ink, self.face, 32, Rise::Latched)
            }
            (Stand::Chosen, Interaction::None) => (self.accent, self.face, 32, Rise::Latched),
            (Stand::Ready, Interaction::Hovered) => (
                if quiet { ColorToken::Gold } else { self.accent },
                self.face,
                18,
                Rise::Lifted,
            ),
            (Stand::Ready, Interaction::None) => (self.accent, self.face, 0, Rise::Rest),
        };
        CutBlockSpec {
            edge,
            face,
            wash: (self.accent, wash),
            rise,
        }
    }
}

/// The words printed on a block: they fade while it is shut.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct BlockLabel;

/// The bundle of a control drawn as a block, for what `accent` says it is for.
pub(crate) fn block(accent: ColorToken) -> impl Bundle {
    let block = Block::new(accent);
    (
        ui::pressable(),
        block,
        cut_images::block(block.drawing(Interaction::None)),
    )
}

type Moved = Or<(
    Changed<Interaction>,
    Changed<Block>,
    Changed<Children>,
    Added<ThemedCutBlock>,
)>;

/// Draws every block as it stands, and moves what is printed on it with its face.
fn press_blocks(
    mut blocks: Query<(&Interaction, &Block, &mut ThemedCutBlock, Option<&Children>), Moved>,
    mut printed: Query<(
        &mut UiTransform,
        Option<&BlockLabel>,
        Option<&mut TextColor>,
    )>,
) {
    for (interaction, block, mut drawn, children) in &mut blocks {
        let next = block.drawing(*interaction);
        drawn.set_if_neq(ThemedCutBlock(next));
        let down = Val2::px(0.0, next.rise.drop_from_rest());
        for child in children.into_iter().flatten() {
            let Ok((mut transform, label, color)) = printed.get_mut(*child) else {
                continue;
            };
            if transform.translation != down {
                transform.translation = down;
            }
            if let (Some(_), Some(mut color)) = (label, color) {
                color.set_if_neq(TextColor(if block.stand == Stand::Shut {
                    theme::FAINT
                } else {
                    theme::PAPER
                }));
            }
        }
    }
}

/// Draws the blocks after every painter of the frame.
pub(crate) fn install(app: &mut App) {
    app.add_systems(PostUpdate, press_blocks.before(InterfaceSystems::Paint));
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENTS: [ColorToken; 3] = [ColorToken::Gold, ColorToken::Chrome3, ColorToken::Crimson];

    #[test]
    fn a_state_shows_in_the_rise_and_not_only_in_colour() {
        for accent in ACCENTS {
            let block = Block::new(accent);
            let rise = |stand, interaction| block.standing(stand).drawing(interaction).rise;
            assert_eq!(rise(Stand::Ready, Interaction::None), Rise::Rest);
            assert_eq!(rise(Stand::Ready, Interaction::Hovered), Rise::Lifted);
            assert_eq!(rise(Stand::Ready, Interaction::Pressed), Rise::Down);
            assert_eq!(rise(Stand::Chosen, Interaction::None), Rise::Latched);
        }
    }

    #[test]
    fn a_shut_block_answers_no_pointer() {
        let shut = Block::new(ColorToken::Gold).standing(Stand::Shut);
        let still = shut.drawing(Interaction::None);
        assert_eq!(still.rise, Rise::Down);
        assert_eq!(still, shut.drawing(Interaction::Hovered));
        assert_eq!(still, shut.drawing(Interaction::Pressed));
    }

    #[test]
    fn what_is_printed_on_a_block_goes_down_with_it() {
        let mut app = App::new();
        install(&mut app);
        let control = app.world_mut().spawn(block(ColorToken::Gold)).id();
        let label = app
            .world_mut()
            .spawn((Node::default(), ChildOf(control)))
            .id();
        app.update();
        let at = |app: &App| app.world().get::<UiTransform>(label).map(|t| t.translation);
        assert_eq!(at(&app), Some(Val2::ZERO));
        app.world_mut()
            .entity_mut(control)
            .insert(Interaction::Pressed);
        app.update();
        assert_eq!(at(&app), Some(Val2::px(0.0, 3.0)));
    }
}
