//! Visible shared navigation and keyboard admission without gameplay commands.

use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;

use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_focus::{
    FocusTree, ObserverFocusPolicy, ObserverFocusTarget, ObserverKeyboardActivate,
    ObserverKeyboardClaim,
};
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::organizer::ui::OrganizerInspectorRoot;
use crate::ui::{self, Block, Stand};
use babylon_interface::theme::ColorToken;

use super::position::NavigationFocus;

/// Native controls and interface-tour replay use this same navigation request.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavigationAction {
    Back,
    Home,
}

#[derive(Component)]
pub(crate) struct NavigationButton(pub(crate) NavigationAction);

#[derive(Component)]
pub(crate) struct NavigationRegion;

pub(crate) fn spawn(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                column_gap: px(6),
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            Name::new("wayne.navigation"),
            NavigationRegion,
        ))
        .with_children(|bar| {
            button(bar, "Back", NavigationAction::Back);
            button(bar, "Organizing Home", NavigationAction::Home);
        });
}

pub(crate) fn button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: NavigationAction,
) -> Entity {
    parent
        .spawn((
            ui::block(ColorToken::Chrome3),
            Hovered::default(),
            NavigationButton(action),
            DeclaredSurface::new(SurfaceId::ObserverShell),
            match action {
                NavigationAction::Back => NavigationFocus::Back,
                NavigationAction::Home => NavigationFocus::Home,
            },
            ObserverFocusTarget::action(None),
            Node {
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(10), px(6)),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(theme::PAPER),
            ObserverFontRole::Body,
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .id()
}

#[derive(SystemParam)]
pub(super) struct ModalAdmission<'w, 's> {
    policy: Option<Res<'w, ObserverFocusPolicy>>,
    inspectors: Query<'w, 's, (), With<OrganizerInspectorRoot>>,
}

impl ModalAdmission<'_, '_> {
    pub(super) fn allows(&self) -> bool {
        self.policy
            .as_ref()
            .and_then(|policy| policy.modal)
            .is_none_or(|root| self.inspectors.contains(root))
    }
}

pub(super) fn sync_targets(
    session: Res<ObserverSession>,
    position: Navigation,
    modal: ModalAdmission,
    mut groups: Query<&mut Node, With<NavigationRegion>>,
    mut buttons: Query<&mut ObserverFocusTarget, With<NavigationButton>>,
) {
    let supported = session.organizer_enabled && position.world_live();
    for mut node in &mut groups {
        let display = if supported {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut target in &mut buttons {
        let mut next = target.clone();
        next.context = Some(session.context());
        next.available = supported && modal.allows();
        target.set_if_neq(next);
    }
}

pub(super) fn paint_buttons(
    mut buttons: Query<(&ObserverFocusTarget, &mut Block), With<NavigationButton>>,
) {
    for (target, mut block) in &mut buttons {
        let stand = if target.available {
            Stand::Ready
        } else {
            Stand::Shut
        };
        block.set_if_neq(Block::new(ColorToken::Chrome3).standing(stand));
    }
}

/// A pointer press on a visit-history button, held until the input set of the frame, where
/// the focus policy of that frame decides whether the button may act.
#[derive(Message, Clone, Copy)]
pub(super) struct ButtonPressed(Entity);

pub(super) fn pointer_press(
    event: On<PointerClick>,
    buttons: Query<(), With<NavigationButton>>,
    mut pressed: MessageWriter<ButtonPressed>,
) {
    if event.button == PointerButton::Primary && buttons.contains(event.entity) {
        pressed.write(ButtonPressed(event.entity));
    }
}

pub(super) fn pointer(
    mut pressed: MessageReader<ButtonPressed>,
    buttons: Query<&NavigationButton>,
    tree: FocusTree,
    policy: Res<ObserverFocusPolicy>,
    mut actions: MessageWriter<NavigationAction>,
) {
    for ButtonPressed(entity) in pressed.read() {
        if let Ok(button) = buttons.get(*entity) {
            if tree.tabbable(*entity, &policy) {
                actions.write(button.0);
            }
        }
    }
}

pub(super) fn keyboard_activate(
    event: On<ObserverKeyboardActivate>,
    buttons: Query<&NavigationButton>,
    tree: FocusTree,
    policy: Res<ObserverFocusPolicy>,
    mut actions: MessageWriter<NavigationAction>,
) {
    if event.context != policy.context || !tree.tabbable(event.entity, &policy) {
        return;
    }
    if let Ok(button) = buttons.get(event.entity) {
        actions.write(button.0);
    }
}

pub(super) fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut claimed: ResMut<ObserverKeyboardClaim>,
    session: Res<ObserverSession>,
    position: Navigation,
    modal: ModalAdmission,
    mut actions: MessageWriter<NavigationAction>,
) {
    if session.organizer_enabled
        && position.world_live()
        && modal.allows()
        && !claimed.claimed(KeyCode::ArrowLeft)
        && (keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight))
        && keys.just_pressed(KeyCode::ArrowLeft)
    {
        claimed.claim(KeyCode::ArrowLeft);
        actions.write(NavigationAction::Back);
    }
}
