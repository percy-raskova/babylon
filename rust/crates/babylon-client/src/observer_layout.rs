//! Shared geometry: a large world and one mutually exclusive subject rail.

use bevy::prelude::*;

use crate::glance;
use crate::market::STRIP_HEIGHT;

/// Where a workspace begins: under the top bar and the strip of the share market below it.
pub(crate) const UNDER_THE_BARS: f32 = 106.0 + STRIP_HEIGHT;

#[derive(Component, Clone, Copy)]
pub(crate) enum ObserverRegion {
    World,
    Context,
    Log,
    History,
    Footer,
}

/// Whether the delivery-history drawer occupies its shared rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryDrawerState {
    /// The drawer is visible and shares the subject rail.
    Open,
    /// The drawer is hidden and the world keeps the full height.
    Closed,
}

/// Logical UI coordinates. Context, Archive, readings and delivery history
/// share the right rail; their existing visibility and focus gates select its owner.
pub(crate) struct ObserverLayout {
    pub world: Rect,
    subject: Rect,
    history: Rect,
    footer: Rect,
}

impl ObserverLayout {
    pub fn new(window_size: Vec2, scale: f32, history: HistoryDrawerState) -> Self {
        let size = window_size / scale;
        let sidebar_width = (size.x * 0.27).clamp(300.0, 380.0);
        let world_right = (size.x - sidebar_width - 32.0).max(200.0);
        // The bar that names what is picked stands under everything.
        let foot = size.y - glance::RISE;
        let world_bottom = foot - 64.0;
        let history_top = (world_bottom - 180.0).max(UNDER_THE_BARS + 56.0);
        Self {
            world: Rect::new(
                16.0,
                UNDER_THE_BARS,
                world_right,
                if history == HistoryDrawerState::Open {
                    history_top - 12.0
                } else {
                    world_bottom
                },
            ),
            subject: Rect::new(
                world_right + 16.0,
                UNDER_THE_BARS,
                size.x - 16.0,
                foot - 16.0,
            ),
            history: Rect::new(16.0, history_top, world_right, world_bottom),
            footer: Rect::new(16.0, foot - 52.0, world_right, foot - 12.0),
        }
    }

    pub fn region(&self, region: ObserverRegion) -> Rect {
        match region {
            ObserverRegion::World => self.world,
            ObserverRegion::Context | ObserverRegion::Log => self.subject,
            ObserverRegion::History => self.history,
            ObserverRegion::Footer => self.footer,
        }
    }

    /// The rectangle of the class hypergraph. Classes has no subject of its own for the right
    /// rail, so while History is closed the scene spans the rail too and stands in the middle of
    /// the window; while History is open the rail is History's and the scene keeps the world.
    pub fn classes_scene(&self, history: HistoryDrawerState) -> Rect {
        match history {
            HistoryDrawerState::Open => self.world,
            HistoryDrawerState::Closed => Rect::new(
                self.world.min.x,
                self.world.min.y,
                self.subject.max.x,
                self.world.max.y,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_class_scene_spans_the_empty_rail_and_yields_it_to_history() {
        for size in [Vec2::new(1366.0, 768.0), Vec2::new(1920.0, 1080.0)] {
            let closed = ObserverLayout::new(size, 1.0, HistoryDrawerState::Closed);
            let scene = closed.classes_scene(HistoryDrawerState::Closed);
            assert_eq!(scene.min, closed.world.min);
            assert_eq!(scene.max.y, closed.world.max.y);
            assert_eq!(scene.max.x, closed.region(ObserverRegion::Context).max.x);
            assert!((scene.center().x - size.x / 2.0).abs() <= 1.0);

            let open = ObserverLayout::new(size, 1.0, HistoryDrawerState::Open);
            let scene = open.classes_scene(HistoryDrawerState::Open);
            assert_eq!(scene, open.world);
            assert!(scene.max.x < open.region(ObserverRegion::Log).min.x);
        }
    }

    #[test]
    fn world_and_active_panels_remain_disjoint_at_supported_sizes_and_scales() {
        for (size, fitted) in [
            (Vec2::new(1366.0, 768.0), 1.0),
            (Vec2::new(1920.0, 1080.0), 1.25),
        ] {
            for scale in [fitted, fitted * 1.15] {
                for history in [HistoryDrawerState::Closed, HistoryDrawerState::Open] {
                    let layout = ObserverLayout::new(size, scale, history);
                    let subject = layout.region(ObserverRegion::Context);
                    assert_eq!(subject, layout.region(ObserverRegion::Log));
                    assert!(layout.world.width() > 600.0);
                    assert!(layout.world.height() > 200.0);
                    assert!(layout.world.max.x < subject.min.x);
                    assert!(layout.world.max.y < layout.footer.min.y);
                    assert!(subject.height() + glance::RISE > size.y / scale * 0.78);
                    if history == HistoryDrawerState::Open {
                        assert!(layout.world.max.y < layout.history.min.y);
                        assert!(layout.history.max.y < layout.footer.min.y);
                        assert!(layout.history.max.x < subject.min.x);
                    } else {
                        // The strip of the share market stands over it, and the bar of what is picked under it.
                        let bars = STRIP_HEIGHT + glance::RISE;
                        assert!(layout.world.height() + bars > size.y / scale * 0.74);
                    }
                    for region in [layout.world, subject, layout.history, layout.footer] {
                        assert!(region.min.x >= 0.0 && region.min.y >= 0.0);
                        assert!(region.max.x <= size.x / scale);
                        assert!(region.max.y <= size.y / scale - glance::RISE);
                    }
                }
            }
        }
    }

    #[test]
    fn history_only_borrows_world_height_and_does_not_shift_the_selected_subject() {
        let size = Vec2::new(1366.0, 768.0);
        let closed = ObserverLayout::new(size, 1.15, HistoryDrawerState::Closed);
        let open = ObserverLayout::new(size, 1.15, HistoryDrawerState::Open);
        assert_eq!(closed.subject, open.subject);
        assert_eq!(closed.footer, open.footer);
        assert_eq!(closed.world.min, open.world.min);
        assert!(closed.world.height() > open.world.height());
    }
}
