//! The tour of the `parts` page: the keys, by pointer and by keyboard.

use bevy::input::keyboard::KeyCode;
use bevy::prelude::Entity;

use babylon_interface::kit::KeyKind;

use super::reader::{KeySeen, Reader, Target};
use super::script::{self, Check, Op, Step, Verdict, TAB_GAP_SECONDS};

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

impl KeySeen {
    fn satisfies(&self, expect: Expect, since: &[String], label: &str) -> bool {
        match expect {
            Expect::Idle => !self.pressed && !self.focused && !self.ring,
            Expect::Hovered => self.hovered,
            Expect::Pressed => self.hovered && self.pressed,
            Expect::FocusedWithRing => self.focused && self.ring,
            Expect::Activated => self.focused && since == [format!("activated {label}")],
        }
    }
}

/// The check of a step that reads one key.
fn key_check(key: Entity, expect: Expect) -> Check {
    Box::new(move |reader, since| {
        let Some(seen) = reader.key_seen(key) else {
            return Verdict {
                seen: "the key is gone".to_owned(),
                ok: false,
            };
        };
        let ok = seen.satisfies(expect, since, &reader.label_of(key));
        Verdict {
            seen: format!(
                "hovered={} pressed={} focused={} ring={}",
                seen.hovered, seen.pressed, seen.focused, seen.ring
            ),
            ok,
        }
    })
}

fn kind_name(kind: KeyKind) -> &'static str {
    match kind {
        KeyKind::Plain => "plain",
        KeyKind::Primary => "primary",
        KeyKind::Chrome => "chrome",
    }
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
            ops: release
                .into_iter()
                .chain([(0.0, Op::MoveTo(Target::Entity(key)))])
                .collect(),
            check: key_check(key, Expect::Hovered),
        });
        steps.push(Step {
            name: format!("press-{name}"),
            ops: vec![(0.0, Op::MouseDown)],
            check: key_check(key, Expect::Pressed),
        });
    }
    steps
}

/// Builds the steps from the keys of the page, in the order the tour runs.
pub fn steps(reader: &Reader) -> Vec<Step> {
    let order = reader.keys_in_tab_order();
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
        ops: vec![(0.0, Op::MoveOff)],
        check: key_check(first, Expect::Idle),
    }];
    steps.extend(pointer_steps(&enabled));
    let mut focus_one = vec![
        (0.0, Op::MouseUp),
        (0.0, Op::MoveOff),
        (0.0, Op::ClearFocus),
    ];
    focus_one.extend(script::tap(0.1, KeyCode::Tab));
    steps.push(Step {
        name: "focus-1".to_owned(),
        ops: focus_one,
        check: key_check(first, Expect::FocusedWithRing),
    });
    steps.push(Step {
        name: "focus-2".to_owned(),
        ops: script::tap(0.1, KeyCode::Tab),
        check: key_check(second, Expect::FocusedWithRing),
    });
    steps.push(Step {
        name: "activate".to_owned(),
        ops: script::tap(0.1, KeyCode::Enter),
        check: key_check(second, Expect::Activated),
    });
    // Focus sits on the second key; each Tab moves it one place along the row.
    let mut walk = Vec::new();
    let mut at = 0.1;
    for _ in 1..disabled_at {
        walk.extend(script::tap(at, KeyCode::Tab));
        at += TAB_GAP_SECONDS;
    }
    steps.push(Step {
        name: "focus-disabled".to_owned(),
        ops: walk,
        check: key_check(order[disabled_at].0, Expect::FocusedWithRing),
    });
    steps
}
