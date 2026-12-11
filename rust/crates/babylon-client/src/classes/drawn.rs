//! Whether the renderer has drawn the parts of the scene since they first showed.
//!
//! Bevy compiles the drawing pipeline of a mesh and its material when a camera first sees
//! them, and it leaves the mesh out of each frame until the pipeline is ready. The first time
//! the workspace opens, the spheres and the rods are therefore absent for a moment. The
//! labels wait for them: a name over an empty place reads as a broken scene.
//!
//! The render world reports the end of each of its frames, and whether a pipeline was still
//! in the making. The main world counts the frames and the calm ones in a row. It notes the
//! count when the parts first show, and takes the parts as drawn once [`CALM_FRAMES`] calm
//! frames have passed. The wait is bounded by [`PATIENCE`], so a pipeline that never
//! compiles cannot hold the labels back for ever. Without a render world, as in a headless
//! run, the parts count as drawn at once.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};

use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};

use super::scene::{self, ClassesCamera, GraphRoot};

/// The frames in a row without a pipeline in the making that show the parts are drawn.
const CALM_FRAMES: u64 = 3;
/// The frames after which the labels show whatever the renderer reports.
const PATIENCE: u64 = 600;

/// What the render world has counted up to the last frame it reported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameCount {
    /// The frames the render world has ended.
    pub(crate) frames: u64,
    /// The last of those frames in a row that ended with no pipeline in the making.
    pub(crate) calm: u64,
}

impl FrameCount {
    /// The count with one more frame, calm or not.
    pub(crate) fn after(self, pipelines: Pipelines) -> Self {
        Self {
            frames: self.frames.saturating_add(1),
            calm: match pipelines {
                Pipelines::Ready => self.calm.saturating_add(1),
                Pipelines::Compiling => 0,
            },
        }
    }
}

/// The render world's end of the report: one message at the end of each of its frames.
#[derive(Resource)]
struct FrameEnds(Sender<Pipelines>);

/// The main world's end of the report, and the count of what it has received.
#[derive(Resource)]
pub(crate) struct RenderReport {
    ends: Mutex<Receiver<Pipelines>>,
    count: FrameCount,
}

impl RenderReport {
    /// Takes the frames the render world has ended since the last call.
    fn receive(&mut self) -> FrameCount {
        let ends = self.ends.get_mut().unwrap_or_else(PoisonError::into_inner);
        self.count = ends.try_iter().fold(self.count, FrameCount::after);
        self.count
    }
}

/// Whether a render frame ended with every queued pipeline ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pipelines {
    Ready,
    Compiling,
}

/// How far the parts of the scene are on their way to the screen.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PartsDrawn {
    /// No part has shown to the camera yet, or the workspace was left before one was drawn.
    #[default]
    Waiting,
    /// The parts show since the render frame of this count.
    Since(u64),
    /// The renderer has drawn the parts. Their pipelines stay compiled, so this holds.
    Drawn,
}

impl PartsDrawn {
    /// The next state, from whether the camera sees the parts now and from the render count.
    /// `None` is a run without a render world.
    pub(crate) fn after(self, seen: Seen, count: Option<FrameCount>) -> Self {
        let Some(count) = count else {
            return Self::Drawn;
        };
        match (self, seen) {
            (Self::Drawn, _) => Self::Drawn,
            (Self::Waiting | Self::Since(_), Seen::No) => Self::Waiting,
            (Self::Waiting, Seen::Yes) => Self::Since(count.frames),
            (Self::Since(start), Seen::Yes) => {
                let passed = count.frames.saturating_sub(start);
                if passed >= PATIENCE || passed.min(count.calm) >= CALM_FRAMES {
                    Self::Drawn
                } else {
                    Self::Since(start)
                }
            }
        }
    }
}

/// Whether the camera of the scene sees the parts of a graph in this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    Yes,
    No,
}

fn end_frame(cache: Option<Res<PipelineCache>>, ends: Res<FrameEnds>) {
    let Some(cache) = cache else {
        return;
    };
    let pipelines = if cache.waiting_pipelines().next().is_none() {
        Pipelines::Ready
    } else {
        Pipelines::Compiling
    };
    // The main world holds the other end for as long as the application runs.
    let _ = ends.0.send(pipelines);
}

/// Follows the parts of the scene on their way to the screen.
pub(crate) fn watch(
    report: Option<ResMut<RenderReport>>,
    cameras: Query<&Camera, With<ClassesCamera>>,
    roots: Query<(&Visibility, Has<Children>), With<GraphRoot>>,
    mut drawn: ResMut<PartsDrawn>,
) {
    let active = cameras.iter().any(|camera| camera.is_active);
    let shown = roots
        .iter()
        .any(|(shown, parts)| parts && *shown != Visibility::Hidden);
    let seen = if active && shown { Seen::Yes } else { Seen::No };
    let next = drawn.after(seen, report.map(|mut report| report.receive()));
    drawn.set_if_neq(next);
}

/// Registers the count of the render world, where one exists, and the system that reads it.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<PartsDrawn>()
        .add_systems(Update, watch.after(scene::ScenePose));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        let (sender, receiver) = mpsc::channel();
        render
            .insert_resource(FrameEnds(sender))
            .add_systems(Render, end_frame.in_set(RenderSystems::Cleanup));
        app.insert_resource(RenderReport {
            ends: Mutex::new(receiver),
            count: FrameCount::default(),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::sync::Mutex;

    use super::{FrameCount, PartsDrawn, Pipelines, RenderReport, Seen, CALM_FRAMES, PATIENCE};

    fn at(frames: u64, calm: u64) -> FrameCount {
        FrameCount { frames, calm }
    }

    #[test]
    fn a_run_without_a_render_world_counts_the_parts_as_drawn() {
        assert_eq!(PartsDrawn::Waiting.after(Seen::No, None), PartsDrawn::Drawn);
    }

    #[test]
    fn the_parts_are_drawn_after_calm_frames_that_followed_their_first_show() {
        let waiting = PartsDrawn::Waiting;
        assert_eq!(waiting.after(Seen::No, Some(at(40, 40))), waiting);
        let since = waiting.after(Seen::Yes, Some(at(40, 40)));
        assert_eq!(since, PartsDrawn::Since(40));
        // The frames before the parts showed were calm, and they prove nothing.
        assert_eq!(since.after(Seen::Yes, Some(at(41, 41))), since);
        // A pipeline is in the making.
        assert_eq!(since.after(Seen::Yes, Some(at(60, 0))), since);
        assert_eq!(since.after(Seen::Yes, Some(at(62, CALM_FRAMES - 1))), since);
        assert_eq!(
            since.after(Seen::Yes, Some(at(63, CALM_FRAMES))),
            PartsDrawn::Drawn
        );
        assert_eq!(
            since.after(Seen::Yes, Some(at(40 + CALM_FRAMES, 40 + CALM_FRAMES))),
            PartsDrawn::Drawn,
            "pipelines that were ready take the fewest frames"
        );
    }

    #[test]
    fn leaving_before_the_parts_are_drawn_starts_the_wait_again_and_drawn_holds() {
        let since = PartsDrawn::Since(40);
        assert_eq!(since.after(Seen::No, Some(at(90, 50))), PartsDrawn::Waiting);
        assert_eq!(
            PartsDrawn::Drawn.after(Seen::No, Some(at(90, 0))),
            PartsDrawn::Drawn
        );
    }

    #[test]
    fn the_wait_is_bounded() {
        let since = PartsDrawn::Since(40);
        assert_eq!(since.after(Seen::Yes, Some(at(39 + PATIENCE, 0))), since);
        assert_eq!(
            since.after(Seen::Yes, Some(at(40 + PATIENCE, 0))),
            PartsDrawn::Drawn
        );
    }

    #[test]
    fn the_report_counts_the_frames_it_receives_and_the_calm_ones_in_a_row() {
        let (sender, receiver) = mpsc::channel();
        let mut report = RenderReport {
            ends: Mutex::new(receiver),
            count: FrameCount::default(),
        };
        assert_eq!(report.receive(), at(0, 0));
        for pipelines in [Pipelines::Ready, Pipelines::Ready] {
            sender.send(pipelines).expect("the report listens");
        }
        assert_eq!(report.receive(), at(2, 2));
        sender
            .send(Pipelines::Compiling)
            .expect("the report listens");
        assert_eq!(report.receive(), at(3, 0));
        sender.send(Pipelines::Ready).expect("the report listens");
        assert_eq!(report.receive(), at(4, 1));
        assert_eq!(report.receive(), at(4, 1), "no frame ended since");
    }
}
