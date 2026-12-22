//! The stack of open tooltips as a pure step function of time and hover.
//!
//! Nothing here reads Bevy's world: the plugin gathers one [`Hover`] each
//! update, calls [`TooltipStack::step`], and applies the [`Change`]s it returns.
//! The rules follow Victoria 3's timer-or-action lock: a hovered anchor opens a
//! box after the open delay; a box locks when the pointer stays on it or its
//! anchor for the lock delay, or at once on the lock press; only a locked box
//! opens a box from an anchor inside it; a box closes when the pointer has been
//! off it, its anchor and every deeper box for the close delay.

use bevy::prelude::Entity;

use super::TooltipKey;

/// Slack for comparing elapsed time with a delay: a frame's time is a sum of
/// floating steps.
const SLACK: f64 = 1e-9;

/// Whether `delay` has passed between `since` and `now`.
fn elapsed(now: f64, since: f64, delay: f64) -> bool {
    now - since + SLACK >= delay
}

/// The delays and the depth of the stack, in seconds and layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipTiming {
    /// How long an anchor is hovered before its box opens.
    pub open_delay: f64,
    /// How long the pointer rests on a box or its anchor before the box locks.
    pub lock_delay: f64,
    /// How long the pointer is away from an unlocked box before it closes.
    pub close_delay: f64,
    /// How long the pointer is away from a locked box before it closes.
    pub unlock_delay: f64,
    /// The most boxes open at once. An anchor in the last box opens its page,
    /// not another box.
    pub max_layers: usize,
}

impl Default for TooltipTiming {
    /// Victoria 3's open and close delays (`NTooltip`), a half-second lock and
    /// three layers, as the Director ruled on 2026-12-14.
    fn default() -> Self {
        Self {
            open_delay: 0.3,
            lock_delay: 0.5,
            close_delay: 0.2,
            unlock_delay: 0.3,
            max_layers: 3,
        }
    }
}

/// Where a hovered anchor sits: on the screen, or inside the box of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorPlace {
    /// On a screen, outside every tooltip box.
    Screen,
    /// Inside the box of the layer with this index, counted from zero.
    InLayer(usize),
}

/// The hovered anchor this update, when there is one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoveredAnchor {
    /// The anchor entity.
    pub entity: Entity,
    /// The key of what it stands for.
    pub key: TooltipKey,
    /// Where it sits.
    pub place: AnchorPlace,
}

/// What the pointer is over this update.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hover {
    /// The deepest hovered anchor.
    pub anchor: Option<HoveredAnchor>,
    /// The layer indices whose boxes the pointer is over.
    pub boxes: Vec<usize>,
}

impl Hover {
    fn over_box(&self, layer: usize) -> bool {
        self.boxes.contains(&layer)
    }

    fn over_anchor(&self, entity: Entity) -> bool {
        self.anchor
            .as_ref()
            .is_some_and(|anchor| anchor.entity == entity)
    }
}

/// Whether an open box is locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerPhase {
    /// Open and following its anchor: it closes soon after the pointer leaves.
    Open,
    /// Locked in place: anchors inside it open the next box.
    Locked,
}

/// One open box.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The anchor that opened it.
    pub anchor: Entity,
    /// The key it shows.
    pub key: TooltipKey,
    /// Open or locked.
    pub phase: LayerPhase,
    /// Since when the pointer has rested on it or its anchor, while open.
    engaged_since: Option<f64>,
    /// Since when the pointer has been away from it, its anchor and every deeper box.
    away_since: Option<f64>,
}

/// An anchor waiting out the open delay.
#[derive(Clone, Debug, PartialEq)]
struct Pending {
    anchor: Entity,
    key: TooltipKey,
    layer: usize,
    since: f64,
}

/// What a step changed, in the order to apply it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Every box from this layer up closed.
    Closed {
        /// The lowest layer that closed.
        from: usize,
    },
    /// A box opened at this layer for the anchor and key.
    Opened {
        /// The layer index of the new box.
        layer: usize,
        /// The anchor that opened it.
        anchor: Entity,
        /// The key it shows.
        key: TooltipKey,
    },
    /// The box at this layer locked.
    Locked {
        /// The layer index that locked.
        layer: usize,
    },
}

/// The open boxes, lowest first, and the anchor waiting to open one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TooltipStack {
    layers: Vec<Layer>,
    pending: Option<Pending>,
}

impl TooltipStack {
    /// The open boxes, lowest first.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// The layer a hovered anchor would open, or `None` when it cannot open one:
    /// an anchor in an unlocked box, or in the last box the timing allows.
    #[must_use]
    pub fn layer_opened_from(&self, place: AnchorPlace, timing: &TooltipTiming) -> Option<usize> {
        let layer = match place {
            AnchorPlace::Screen => 0,
            AnchorPlace::InLayer(index) => {
                let host = self.layers.get(index)?;
                if host.phase != LayerPhase::Locked {
                    return None;
                }
                index + 1
            }
        };
        (layer < timing.max_layers).then_some(layer)
    }

    /// Closes every box, as Escape does.
    pub fn close_all(&mut self) -> Option<Change> {
        self.pending = None;
        if self.layers.is_empty() {
            return None;
        }
        self.layers.clear();
        Some(Change::Closed { from: 0 })
    }

    /// Advances the stack to `now` under `hover`. `lock_pressed` is the lock
    /// press of this update (the middle mouse button).
    pub fn step(
        &mut self,
        now: f64,
        hover: &Hover,
        lock_pressed: bool,
        timing: &TooltipTiming,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        self.close_abandoned(now, hover, timing, &mut changes);
        self.lock_engaged(now, hover, lock_pressed, timing, &mut changes);
        self.open_pending(now, hover, timing, &mut changes);
        changes
    }

    fn close_abandoned(
        &mut self,
        now: f64,
        hover: &Hover,
        timing: &TooltipTiming,
        changes: &mut Vec<Change>,
    ) {
        let depth = self.layers.len();
        let mut close_from = None;
        for (index, layer) in self.layers.iter_mut().enumerate() {
            let kept = hover.over_anchor(layer.anchor)
                || (index..depth).any(|deeper| hover.over_box(deeper));
            if kept {
                layer.away_since = None;
                continue;
            }
            let since = *layer.away_since.get_or_insert(now);
            let delay = match layer.phase {
                LayerPhase::Open => timing.close_delay,
                LayerPhase::Locked => timing.unlock_delay,
            };
            if elapsed(now, since, delay) {
                close_from = Some(index);
                break;
            }
        }
        if let Some(from) = close_from {
            self.layers.truncate(from);
            changes.push(Change::Closed { from });
        }
    }

    fn lock_engaged(
        &mut self,
        now: f64,
        hover: &Hover,
        lock_pressed: bool,
        timing: &TooltipTiming,
        changes: &mut Vec<Change>,
    ) {
        for (index, layer) in self.layers.iter_mut().enumerate() {
            if layer.phase == LayerPhase::Locked {
                continue;
            }
            let engaged = hover.over_anchor(layer.anchor) || hover.over_box(index);
            if !engaged {
                layer.engaged_since = None;
                continue;
            }
            let since = *layer.engaged_since.get_or_insert(now);
            if lock_pressed || elapsed(now, since, timing.lock_delay) {
                layer.phase = LayerPhase::Locked;
                layer.engaged_since = None;
                changes.push(Change::Locked { layer: index });
            }
        }
    }

    fn open_pending(
        &mut self,
        now: f64,
        hover: &Hover,
        timing: &TooltipTiming,
        changes: &mut Vec<Change>,
    ) {
        let target = hover.anchor.as_ref().and_then(|anchor| {
            let layer = self.layer_opened_from(anchor.place, timing)?;
            let already = self
                .layers
                .get(layer)
                .is_some_and(|open| open.anchor == anchor.entity);
            (!already).then_some((anchor, layer))
        });
        let Some((anchor, layer)) = target else {
            self.pending = None;
            return;
        };
        let pending = match self.pending.take() {
            Some(pending) if pending.anchor == anchor.entity && pending.layer == layer => pending,
            _ => Pending {
                anchor: anchor.entity,
                key: anchor.key.clone(),
                layer,
                since: now,
            },
        };
        if !elapsed(now, pending.since, timing.open_delay) {
            self.pending = Some(pending);
            return;
        }
        if self.layers.len() > layer {
            self.layers.truncate(layer);
            changes.push(Change::Closed { from: layer });
        }
        self.layers.push(Layer {
            anchor: pending.anchor,
            key: pending.key.clone(),
            phase: LayerPhase::Open,
            engaged_since: Some(now),
            away_since: None,
        });
        changes.push(Change::Opened {
            layer,
            anchor: pending.anchor,
            key: pending.key,
        });
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Entity;

    use super::{
        AnchorPlace, Change, Hover, HoveredAnchor, LayerPhase, TooltipStack, TooltipTiming,
    };
    use crate::kit::tooltip::TooltipKey;

    const TICK: f64 = 0.05;

    fn entity(index: u32) -> Entity {
        Entity::from_raw_u32(index).expect("a small index is a valid entity")
    }

    fn on_anchor(index: u32, key: &str, place: AnchorPlace) -> Hover {
        Hover {
            anchor: Some(HoveredAnchor {
                entity: entity(index),
                key: TooltipKey::new(key),
                place,
            }),
            boxes: Vec::new(),
        }
    }

    fn on_boxes(boxes: &[usize]) -> Hover {
        Hover {
            anchor: None,
            boxes: boxes.to_vec(),
        }
    }

    fn on_anchor_in_box(index: u32, key: &str, layer: usize) -> Hover {
        let mut hover = on_anchor(index, key, AnchorPlace::InLayer(layer));
        hover.boxes = (0..=layer).collect();
        hover
    }

    /// Steps from `from` to `to` under one hover and returns every change.
    fn run(
        stack: &mut TooltipStack,
        from: f64,
        to: f64,
        hover: &Hover,
        timing: &TooltipTiming,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut now = from;
        while now <= to + 1e-9 {
            changes.extend(stack.step(now, hover, false, timing));
            now += TICK;
        }
        changes
    }

    fn opened(changes: &[Change]) -> Vec<usize> {
        changes
            .iter()
            .filter_map(|change| match change {
                Change::Opened { layer, .. } => Some(*layer),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_box_opens_only_after_the_open_delay() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        let hover = on_anchor(1, "county:26163", AnchorPlace::Screen);
        assert_eq!(
            opened(&run(&mut stack, 0.0, 0.25, &hover, &timing)),
            Vec::<usize>::new()
        );
        let changes = run(&mut stack, 0.3, 0.3, &hover, &timing);
        assert_eq!(
            changes,
            vec![Change::Opened {
                layer: 0,
                anchor: entity(1),
                key: TooltipKey::new("county:26163"),
            }]
        );
    }

    #[test]
    fn a_passing_pointer_opens_nothing() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        run(
            &mut stack,
            0.0,
            0.2,
            &on_anchor(1, "a", AnchorPlace::Screen),
            &timing,
        );
        run(&mut stack, 0.25, 0.3, &Hover::default(), &timing);
        let changes = run(
            &mut stack,
            0.35,
            0.6,
            &on_anchor(2, "b", AnchorPlace::Screen),
            &timing,
        );
        assert!(
            opened(&changes).is_empty(),
            "the second anchor restarts the delay"
        );
        assert_eq!(stack.layers().len(), 0);
    }

    #[test]
    fn an_unlocked_box_closes_after_the_close_delay() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        run(
            &mut stack,
            0.0,
            0.3,
            &on_anchor(1, "a", AnchorPlace::Screen),
            &timing,
        );
        let changes = run(&mut stack, 0.35, 0.5, &Hover::default(), &timing);
        assert!(
            changes.is_empty(),
            "still inside the close delay: {changes:?}"
        );
        let changes = run(&mut stack, 0.55, 0.55, &Hover::default(), &timing);
        assert_eq!(changes, vec![Change::Closed { from: 0 }]);
    }

    #[test]
    fn resting_on_the_box_locks_it_after_the_lock_delay() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        run(
            &mut stack,
            0.0,
            0.3,
            &on_anchor(1, "a", AnchorPlace::Screen),
            &timing,
        );
        let changes = run(&mut stack, 0.35, 0.75, &on_boxes(&[0]), &timing);
        assert!(changes.is_empty(), "the box keeps the pointer: {changes:?}");
        let changes = run(&mut stack, 0.8, 0.85, &on_boxes(&[0]), &timing);
        assert_eq!(changes, vec![Change::Locked { layer: 0 }]);
        assert_eq!(stack.layers()[0].phase, LayerPhase::Locked);
    }

    #[test]
    fn the_lock_press_locks_the_engaged_box_at_once() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        let hover = on_anchor(1, "a", AnchorPlace::Screen);
        run(&mut stack, 0.0, 0.3, &hover, &timing);
        let changes = stack.step(0.35, &hover, true, &timing);
        assert_eq!(changes, vec![Change::Locked { layer: 0 }]);
    }

    #[test]
    fn only_a_locked_box_opens_the_next_layer() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        run(
            &mut stack,
            0.0,
            0.3,
            &on_anchor(1, "a", AnchorPlace::Screen),
            &timing,
        );
        assert_eq!(
            stack.layer_opened_from(AnchorPlace::InLayer(0), &timing),
            None
        );
        let inner = on_anchor_in_box(2, "b", 0);
        let changes = run(&mut stack, 0.35, 0.8, &inner, &timing);
        assert_eq!(changes, vec![Change::Locked { layer: 0 }]);
        let changes = run(&mut stack, 0.85, 1.2, &inner, &timing);
        assert_eq!(opened(&changes), vec![1]);
    }

    #[test]
    fn the_last_layer_opens_no_fourth_box() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        let mut now = 0.0;
        let mut hover = on_anchor(1, "a", AnchorPlace::Screen);
        for (layer, next_anchor) in (0..3).zip(2_u32..) {
            now += 0.35;
            assert_eq!(stack.step(now, &hover, false, &timing), Vec::new());
            now += 0.35;
            let changes = stack.step(now, &hover, false, &timing);
            assert_eq!(opened(&changes), vec![layer]);
            now += 0.05;
            assert_eq!(
                stack.step(now, &hover, true, &timing),
                vec![Change::Locked { layer }]
            );
            hover = on_anchor_in_box(next_anchor, "next", layer);
        }
        assert_eq!(stack.layers().len(), 3);
        assert_eq!(
            stack.layer_opened_from(AnchorPlace::InLayer(2), &timing),
            None
        );
        let changes = run(&mut stack, now + 0.05, now + 1.0, &hover, &timing);
        assert_eq!(opened(&changes), Vec::<usize>::new());
        assert_eq!(stack.layers().len(), 3);
    }

    #[test]
    fn leaving_a_nested_box_for_its_host_closes_only_the_nested_box() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        let screen = on_anchor(1, "a", AnchorPlace::Screen);
        run(&mut stack, 0.0, 0.3, &screen, &timing);
        stack.step(0.35, &screen, true, &timing);
        let inner = on_anchor_in_box(2, "b", 0);
        run(&mut stack, 0.4, 0.7, &inner, &timing);
        assert_eq!(stack.layers().len(), 2);
        let changes = run(&mut stack, 0.75, 1.2, &on_boxes(&[0]), &timing);
        assert_eq!(changes, vec![Change::Closed { from: 1 }]);
        assert_eq!(stack.layers().len(), 1);
    }

    #[test]
    fn a_locked_box_stays_while_the_pointer_is_in_a_deeper_box() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        let screen = on_anchor(1, "a", AnchorPlace::Screen);
        run(&mut stack, 0.0, 0.3, &screen, &timing);
        stack.step(0.35, &screen, true, &timing);
        run(&mut stack, 0.4, 0.7, &on_anchor_in_box(2, "b", 0), &timing);
        let changes = run(&mut stack, 0.75, 2.0, &on_boxes(&[1]), &timing);
        assert_eq!(changes, vec![Change::Locked { layer: 1 }]);
        assert_eq!(stack.layers().len(), 2);
    }

    #[test]
    fn hovering_a_second_screen_anchor_replaces_the_open_box() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        run(
            &mut stack,
            0.0,
            0.3,
            &on_anchor(1, "a", AnchorPlace::Screen),
            &timing,
        );
        let changes = run(
            &mut stack,
            0.35,
            0.65,
            &on_anchor(2, "b", AnchorPlace::Screen),
            &timing,
        );
        assert_eq!(changes.first(), Some(&Change::Closed { from: 0 }));
        assert_eq!(stack.layers().len(), 1);
        assert_eq!(stack.layers()[0].key, TooltipKey::new("b"));
    }

    #[test]
    fn close_all_empties_the_stack() {
        let timing = TooltipTiming::default();
        let mut stack = TooltipStack::default();
        run(
            &mut stack,
            0.0,
            0.3,
            &on_anchor(1, "a", AnchorPlace::Screen),
            &timing,
        );
        assert_eq!(stack.close_all(), Some(Change::Closed { from: 0 }));
        assert_eq!(stack.close_all(), None);
    }
}
