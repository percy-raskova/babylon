//! The tour's writes: pointer and keyboard input as Bevy messages.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::ButtonState;
use bevy::input_focus::InputFocus;
use bevy::prelude::{Commands, Entity, MessageWriter, MouseButton, Query, Vec2, With, World};
use bevy::window::{CursorMoved, PrimaryWindow, WindowEvent};

use super::reader::{Presses, Reader};
use super::script::Op;

/// A pointer position that lies over no key and no row: the window's top left
/// corner. On the dialogs page it lies over the backdrop.
const OFF_TARGETS: Vec2 = Vec2::new(4.0, 4.0);

/// What the tour writes into the app.
#[derive(SystemParam)]
pub struct Outbox<'w, 's> {
    primary: Query<'w, 's, Entity, With<PrimaryWindow>>,
    windows: MessageWriter<'w, WindowEvent>,
    keyboard: MessageWriter<'w, KeyboardInput>,
    commands: Commands<'w, 's>,
}

impl Outbox<'_, '_> {
    /// Forgets the presses of the step that ended.
    pub fn forget_presses(&mut self) {
        self.commands.queue(|world: &mut World| {
            world.resource_mut::<Presses>().0.clear();
        });
    }

    /// Writes one op, or says why it could not.
    pub fn write(&mut self, op: Op, reader: &Reader) -> Result<(), String> {
        let window = self
            .primary
            .single()
            .map_err(|error| format!("there is no primary window: {error}"))?;
        match op {
            Op::MoveTo(target) => {
                let position = reader
                    .centre_of_target(target)
                    .ok_or_else(|| format!("{target:?} has no layout to move the pointer to"))?;
                self.move_to(window, position);
            }
            Op::MoveOff => self.move_to(window, OFF_TARGETS),
            Op::MouseDown => self.mouse(window, ButtonState::Pressed),
            Op::MouseUp => self.mouse(window, ButtonState::Released),
            Op::KeyDown(code) => self.key(window, code, ButtonState::Pressed),
            Op::KeyUp(code) => self.key(window, code, ButtonState::Released),
            Op::ClearFocus => self.commands.queue(|world: &mut World| {
                world.resource_mut::<InputFocus>().clear();
            }),
        }
        Ok(())
    }

    fn move_to(&mut self, window: Entity, position: Vec2) {
        self.windows.write(WindowEvent::CursorMoved(CursorMoved {
            window,
            position,
            delta: None,
        }));
    }

    fn mouse(&mut self, window: Entity, state: ButtonState) {
        self.windows
            .write(WindowEvent::MouseButtonInput(MouseButtonInput {
                button: MouseButton::Left,
                state,
                window,
            }));
    }

    fn key(&mut self, window: Entity, code: KeyCode, state: ButtonState) {
        self.keyboard.write(KeyboardInput {
            key_code: code,
            logical_key: logical_key(code),
            state,
            text: None,
            repeat: false,
            window,
        });
    }
}

/// The logical key of a key code the tour writes. It panics on a code no tour uses,
/// so a new tour key is mapped on purpose.
fn logical_key(code: KeyCode) -> Key {
    match code {
        KeyCode::Tab => Key::Tab,
        KeyCode::Escape => Key::Escape,
        KeyCode::ArrowDown => Key::ArrowDown,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::Enter => Key::Enter,
        other => panic!("the tour writes no logical key for {other:?}: map it in logical_key"),
    }
}
