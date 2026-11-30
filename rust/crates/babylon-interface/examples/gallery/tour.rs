//! The scripted tour of the gallery.
//!
//! The tour drives the page with input written inside the program as Bevy
//! messages: window messages for the pointer, keyboard messages for Tab and
//! Enter. Picking, the headless button and tab navigation then run as they do
//! for real input, and the operating system's pointer never moves. Each step
//! prints `tour: step <name>` when it starts and `tour: seen <name> ...` with the
//! key's real components when it ends, and the tour checks each step against
//! the state the step must reach.

use std::io::Write;
use std::num::NonZero;

use bevy::app::AppExit;
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::ButtonState;
use bevy::input_focus::InputFocus;
use bevy::picking::hover::Hovered;
use bevy::prelude::{
    App, ChildOf, Children, ComputedNode, Entity, Has, MessageWriter, MouseButton, On, Plugin,
    Query, Res, ResMut, Resource, Text, Time, Update, Vec2, With,
};
use bevy::ui::{InteractionDisabled, Pressed, UiGlobalTransform};
use bevy::ui_widgets::Activate;
use bevy::window::{CursorMoved, PrimaryWindow, WindowEvent};

use babylon_interface::kit::{Key as KitKey, KeyKind};
use babylon_interface::theme::ThemedOutline;

/// How long each step is held, in seconds.
const STEP_SECONDS: f32 = 1.2;
/// How long the page may take to lay out before the tour fails, in seconds.
const LAYOUT_SECONDS: f32 = 10.0;
/// How long a key stays down before its release, in seconds.
const KEY_DOWN_SECONDS: f32 = 0.15;
/// Seconds between two Tab presses of one step.
const TAB_GAP_SECONDS: f32 = 0.4;
/// A pointer position that lies over no key: the page's top left corner.
const OFF_KEYS: Vec2 = Vec2::new(4.0, 4.0);

/// What the tour writes into the app at one moment of a step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    /// Move the pointer to the centre of the key.
    MoveTo(Entity),
    /// Move the pointer to a place over no key.
    MoveOff,
    /// Press the left mouse button.
    MouseDown,
    /// Release the left mouse button.
    MouseUp,
    /// Press a keyboard key.
    KeyDown(KeyCode),
    /// Release a keyboard key.
    KeyUp(KeyCode),
    /// Drop keyboard focus, so a Tab starts from nothing.
    ClearFocus,
}

/// What a step must see in the key under test when it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// Not pressed, not focused and no ring.
    Idle,
    /// Hovered.
    Hovered,
    /// Hovered and pressed.
    Pressed,
    /// Focused with its ring painted.
    FocusedWithRing,
    /// Focused, and exactly one `Activate` since the step began, from this key.
    Activated,
}

/// One step of the tour.
struct Step {
    /// The step's name, as printed.
    name: String,
    /// The key whose components are read at the end of the step.
    under_test: Entity,
    /// What the step must see.
    expect: Expect,
    /// Timed writes: seconds after the step began, and the write.
    ops: Vec<(f32, Op)>,
}

/// The state of the running tour.
#[derive(Resource)]
pub struct Tour {
    /// The steps, once the page has been laid out.
    steps: Vec<Step>,
    /// The index of the running step.
    current: usize,
    /// Seconds into the running step.
    elapsed: f32,
    /// How many of the running step's ops have been written.
    written: usize,
    /// The label of every `Activate`, in order.
    activations: Vec<String>,
    /// How many activations had happened when the running step began.
    activations_at_start: usize,
    /// The names of the steps that did not see their state.
    failed: Vec<String>,
}

/// The tour's plugin.
pub struct TourPlugin;

impl Plugin for TourPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Tour {
            steps: Vec::new(),
            current: 0,
            elapsed: 0.0,
            written: 0,
            activations: Vec::new(),
            activations_at_start: 0,
            failed: Vec::new(),
        })
        .add_observer(record_activation)
        .add_systems(Update, drive);
    }
}

/// Prints and records every `Activate` a key sends.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
fn record_activation(activate: On<Activate>, page: Page, mut tour: ResMut<Tour>) {
    let label = page.label_of(activate.entity);
    println!("tour: activated {label}");
    flush();
    tour.activations.push(label);
}

fn flush() {
    std::io::stdout()
        .flush()
        .expect("standard output accepts a flush");
}

/// What the tour reads from the page.
#[derive(SystemParam)]
struct Page<'w, 's> {
    keys: Query<
        'w,
        's,
        (
            Entity,
            &'static KeyKind,
            &'static ChildOf,
            Has<InteractionDisabled>,
        ),
        With<KitKey>,
    >,
    children: Query<'w, 's, &'static Children>,
    texts: Query<'w, 's, &'static Text>,
    nodes: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    state: Query<'w, 's, (&'static Hovered, Has<Pressed>, Has<ThemedOutline>)>,
}

impl Page<'_, '_> {
    /// The text a key shows.
    fn label_of(&self, key: Entity) -> String {
        // The label is inside the key's frame node, the key's second child.
        self.children
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|child| self.children.get(*child).ok())
            .flatten()
            .find_map(|grandchild| self.texts.get(*grandchild).ok())
            .map_or_else(String::new, |text| text.0.clone())
    }

    /// The keys of the page in tab order: the row's children, in order.
    fn keys_in_tab_order(&self) -> Vec<(Entity, KeyKind, bool)> {
        let Some((_, _, row, _)) = self.keys.iter().next() else {
            return Vec::new();
        };
        self.children
            .get(row.parent())
            .into_iter()
            .flatten()
            .filter_map(|child| {
                self.keys
                    .get(*child)
                    .ok()
                    .map(|(entity, kind, _, disabled)| (entity, *kind, disabled))
            })
            .collect()
    }

    /// The centre of a key in logical window pixels, once it has a layout.
    fn centre_of(&self, key: Entity) -> Option<Vec2> {
        self.nodes
            .get(key)
            .ok()
            .map(|(node, transform)| transform.translation * node.inverse_scale_factor())
            .filter(|centre| centre.x > 0.0 && centre.y > 0.0)
    }
}

/// What the tour writes into the app.
#[derive(SystemParam)]
struct Outbox<'w, 's> {
    primary: Query<'w, 's, Entity, With<PrimaryWindow>>,
    windows: MessageWriter<'w, WindowEvent>,
    keyboard: MessageWriter<'w, KeyboardInput>,
    focus: ResMut<'w, InputFocus>,
}

impl Outbox<'_, '_> {
    fn write(&mut self, op: Op, page: &Page) {
        let Ok(window) = self.primary.single() else {
            return;
        };
        match op {
            Op::MoveTo(key) => {
                if let Some(position) = page.centre_of(key) {
                    self.move_to(window, position);
                }
            }
            Op::MoveOff => self.move_to(window, OFF_KEYS),
            Op::MouseDown => self.mouse(window, ButtonState::Pressed),
            Op::MouseUp => self.mouse(window, ButtonState::Released),
            Op::KeyDown(code) => self.key(window, code, ButtonState::Pressed),
            Op::KeyUp(code) => self.key(window, code, ButtonState::Released),
            Op::ClearFocus => self.focus.clear(),
        }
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

fn logical_key(code: KeyCode) -> Key {
    match code {
        KeyCode::Tab => Key::Tab,
        _ => Key::Enter,
    }
}

fn kind_name(kind: KeyKind) -> &'static str {
    match kind {
        KeyKind::Plain => "plain",
        KeyKind::Primary => "primary",
        KeyKind::Chrome => "chrome",
    }
}

/// A key press written at `at` seconds, released a moment later.
fn tap(at: f32, key: KeyCode) -> Vec<(f32, Op)> {
    vec![
        (at, Op::KeyDown(key)),
        (at + KEY_DOWN_SECONDS, Op::KeyUp(key)),
    ]
}

/// The steps that move the pointer over each enabled key and press it.
fn pointer_steps(enabled: &[(Entity, KeyKind)]) -> Vec<Step> {
    let mut steps = Vec::new();
    for (index, &(key, kind)) in enabled.iter().enumerate() {
        let name = kind_name(kind);
        // The previous key's press ends before the pointer moves on.
        let release = (index > 0).then_some((0.0, Op::MouseUp));
        steps.push(Step {
            name: format!("hover-{name}"),
            under_test: key,
            expect: Expect::Hovered,
            ops: release
                .into_iter()
                .chain([(0.0, Op::MoveTo(key))])
                .collect(),
        });
        steps.push(Step {
            name: format!("press-{name}"),
            under_test: key,
            expect: Expect::Pressed,
            ops: vec![(0.0, Op::MouseDown)],
        });
    }
    steps
}

/// Builds the steps from the keys of the page, in the order the tour runs.
fn build_steps(order: &[(Entity, KeyKind, bool)]) -> Vec<Step> {
    let enabled: Vec<(Entity, KeyKind)> = order
        .iter()
        .filter(|(_, _, disabled)| !disabled)
        .map(|(entity, kind, _)| (*entity, *kind))
        .collect();
    let first_disabled = order.iter().position(|(_, _, disabled)| *disabled);
    let (Some(&(first, _)), Some(&(second, _)), Some(disabled_at)) =
        (enabled.first(), enabled.get(1), first_disabled)
    else {
        return Vec::new();
    };
    let mut steps = vec![Step {
        name: "rest".to_owned(),
        under_test: first,
        expect: Expect::Idle,
        ops: vec![(0.0, Op::MoveOff)],
    }];
    steps.extend(pointer_steps(&enabled));
    let mut focus_one = vec![
        (0.0, Op::MouseUp),
        (0.0, Op::MoveOff),
        (0.0, Op::ClearFocus),
    ];
    focus_one.extend(tap(0.1, KeyCode::Tab));
    steps.push(Step {
        name: "focus-1".to_owned(),
        under_test: first,
        expect: Expect::FocusedWithRing,
        ops: focus_one,
    });
    steps.push(Step {
        name: "focus-2".to_owned(),
        under_test: second,
        expect: Expect::FocusedWithRing,
        ops: tap(0.1, KeyCode::Tab),
    });
    steps.push(Step {
        name: "activate".to_owned(),
        under_test: second,
        expect: Expect::Activated,
        ops: tap(0.1, KeyCode::Enter),
    });
    // Focus sits on the second key; each Tab moves it one place along the row.
    let mut walk = Vec::new();
    let mut at = 0.1;
    for _ in 1..disabled_at {
        walk.extend(tap(at, KeyCode::Tab));
        at += TAB_GAP_SECONDS;
    }
    steps.push(Step {
        name: "focus-disabled".to_owned(),
        under_test: order[disabled_at].0,
        expect: Expect::FocusedWithRing,
        ops: walk,
    });
    steps
}

/// What the tour reads from a key at the end of a step.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the four facts the tour prints on each `seen` line"
)]
struct Seen {
    hovered: bool,
    pressed: bool,
    focused: bool,
    ring: bool,
}

impl Seen {
    fn satisfies(&self, expect: Expect, since: &[String], label: &str) -> bool {
        match expect {
            Expect::Idle => !self.pressed && !self.focused && !self.ring,
            Expect::Hovered => self.hovered,
            Expect::Pressed => self.hovered && self.pressed,
            Expect::FocusedWithRing => self.focused && self.ring,
            Expect::Activated => self.focused && since == [label.to_owned()],
        }
    }
}

/// Runs the tour: starts it once the page is laid out, writes each step's ops
/// at their moments, checks each step at its end, and exits after the last.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn drive(
    time: Res<Time>,
    mut tour: ResMut<Tour>,
    page: Page,
    mut outbox: Outbox,
    mut exits: MessageWriter<AppExit>,
) {
    if tour.steps.is_empty() {
        let order = page.keys_in_tab_order();
        if order.is_empty()
            || order
                .iter()
                .any(|(key, _, _)| page.centre_of(*key).is_none())
        {
            if time.elapsed_secs() >= LAYOUT_SECONDS {
                println!(
                    "tour: FAILED layout the page did not lay out in {LAYOUT_SECONDS} seconds"
                );
                flush();
                exits.write(AppExit::error());
            }
            return;
        }
        tour.steps = build_steps(&order);
        if tour.steps.is_empty() {
            eprintln!("tour: the page has too few keys to tour");
            exits.write(AppExit::error());
            return;
        }
        begin_step(&mut tour);
    }
    tour.elapsed += time.delta_secs();
    write_due_ops(&mut tour, &page, &mut outbox);
    if tour.elapsed < STEP_SECONDS {
        return;
    }
    end_step(&mut tour, &page, &outbox.focus);
    if tour.current + 1 >= tour.steps.len() {
        exits.write(finish(&tour));
        return;
    }
    tour.current += 1;
    begin_step(&mut tour);
}

fn begin_step(tour: &mut Tour) {
    tour.elapsed = 0.0;
    tour.written = 0;
    tour.activations_at_start = tour.activations.len();
    println!("tour: step {}", tour.steps[tour.current].name);
    flush();
}

/// Writes every op of the running step whose moment has come.
fn write_due_ops(tour: &mut Tour, page: &Page, outbox: &mut Outbox) {
    let step = &tour.steps[tour.current];
    let due: Vec<Op> = step.ops[tour.written..]
        .iter()
        .take_while(|(at, _)| *at <= tour.elapsed)
        .map(|(_, op)| *op)
        .collect();
    tour.written += due.len();
    for op in due {
        outbox.write(op, page);
    }
}

/// Reads the key under test, prints what it shows and records a failure.
fn end_step(tour: &mut Tour, page: &Page, focus: &InputFocus) {
    let step = &tour.steps[tour.current];
    let key = step.under_test;
    let Ok((hovered, pressed, ring)) = page.state.get(key) else {
        println!("tour: FAILED {} the key is gone", step.name);
        tour.failed.push(step.name.clone());
        return;
    };
    let seen = Seen {
        hovered: hovered.get(),
        pressed,
        focused: focus.get() == Some(key),
        ring,
    };
    println!(
        "tour: seen {} hovered={} pressed={} focused={} ring={}",
        step.name, seen.hovered, seen.pressed, seen.focused, seen.ring
    );
    let since = &tour.activations[tour.activations_at_start..];
    if !seen.satisfies(step.expect, since, &page.label_of(key)) {
        println!("tour: FAILED {} wanted {:?}", step.name, step.expect);
        tour.failed.push(step.name.clone());
    }
    flush();
}

/// The exit code: success only when every step saw its state.
fn finish(tour: &Tour) -> AppExit {
    if tour.failed.is_empty() {
        println!("tour: passed {} steps", tour.steps.len());
        flush();
        AppExit::Success
    } else {
        println!("tour: failed {}", tour.failed.join(", "));
        flush();
        AppExit::Error(NonZero::<u8>::MIN)
    }
}
