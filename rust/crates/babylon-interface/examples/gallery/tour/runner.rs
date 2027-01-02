//! Runs the tour: waits for the page, checks it fits, then steps through it.

use std::io::Write;
use std::num::NonZero;

use bevy::app::AppExit;
use bevy::picking::events::PointerPress;
use bevy::prelude::{App, MessageWriter, On, Plugin, Res, ResMut, Resource, Time, Update};
use bevy::ui_widgets::{Activate, RequestClose};

use babylon_interface::gallery::GalleryPage;

use super::outbox::Outbox;
use super::reader::{Presses, Reader};
use super::script::{Op, Step};
use super::{dialogs, menus, parts};

/// How long each step is held, in seconds.
const STEP_SECONDS: f32 = 1.2;
/// The first step starts no sooner than this many seconds after the window
/// opened: Bevy compiles the pipelines for gradients and nine-sliced images in
/// the background, and a capture of the first step must show the finished page.
const START_SECONDS: f32 = 1.5;
/// How long the page may take to lay out before the tour fails, in seconds.
const LAYOUT_SECONDS: f32 = 10.0;
/// How far the content may exceed the window before the page counts as cut off,
/// in logical pixels: layout rounds to whole physical pixels.
const FIT_SLACK: f32 = 0.5;

/// The state of the running tour.
#[derive(Resource)]
pub struct Tour {
    /// The page being toured.
    page: GalleryPage,
    /// The steps, once the page has been laid out.
    steps: Vec<Step>,
    /// The index of the running step.
    current: usize,
    /// Seconds into the running step.
    elapsed: f32,
    /// How many of the running step's ops have been written.
    written: usize,
    /// Every `activated <label>` and `dismissed` the tour saw, in order.
    log: Vec<String>,
    /// How many lines the log held when the running step began.
    log_at_start: usize,
    /// The names of the steps that did not see their state.
    failed: Vec<String>,
}

/// The tour's plugin.
pub struct TourPlugin {
    /// The page to tour.
    pub page: GalleryPage,
}

impl Plugin for TourPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Tour {
            page: self.page,
            steps: Vec::new(),
            current: 0,
            elapsed: 0.0,
            written: 0,
            log: Vec::new(),
            log_at_start: 0,
            failed: Vec::new(),
        })
        .add_observer(record_activation)
        .add_observer(record_dismissal)
        .add_observer(record_press)
        .init_resource::<Presses>()
        .add_systems(Update, drive);
    }
}

fn flush() {
    std::io::stdout()
        .flush()
        .expect("standard output accepts a flush");
}

/// Prints and records every `Activate` a key or a row sends.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
fn record_activation(activate: On<Activate>, reader: Reader, mut tour: ResMut<Tour>) {
    let label = reader.label_of(activate.entity);
    println!("tour: activated {label}");
    flush();
    tour.log.push(format!("activated {label}"));
}

/// Records the entity a pointer press was first delivered to, once for a step.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
fn record_press(press: On<PointerPress>, mut presses: ResMut<Presses>) {
    let target = press.original_event_target();
    if !presses.0.contains(&target) {
        presses.0.push(target);
    }
}

/// Prints and records every `RequestClose` a dialog sends.
fn record_dismissal(_close: On<RequestClose>, mut tour: ResMut<Tour>) {
    println!("tour: dismissed");
    flush();
    tour.log.push("dismissed".to_owned());
}

/// Where the tour is before its first step.
enum Start {
    /// Not yet: the window is young or the page has not been laid out.
    Wait,
    /// The page is laid out and fits; these are the steps.
    Ready(Vec<Step>),
    /// The tour cannot run, and says why.
    Failed(String),
}

/// Waits for the start moment and the layout, prints the page's size, checks it
/// fits the window and builds the steps of the page.
fn start(time: &Time, page: GalleryPage, reader: &Reader) -> Start {
    let late = time.elapsed_secs() >= LAYOUT_SECONDS;
    let Some(fit) = reader.fit() else {
        return if late {
            Start::Failed(format!(
                "layout the page did not lay out in {LAYOUT_SECONDS} seconds"
            ))
        } else {
            Start::Wait
        };
    };
    if time.elapsed_secs() < START_SECONDS {
        return Start::Wait;
    }
    let shown = format!(
        "{}x{} in window {}x{}",
        fit.content.x, fit.content.y, fit.window.x, fit.window.y
    );
    println!("tour: page {shown}");
    flush();
    if fit.content.x > fit.window.x + FIT_SLACK || fit.content.y > fit.window.y + FIT_SLACK {
        return Start::Failed(format!(
            "page {shown}: the content is larger than the window"
        ));
    }
    let steps = match page {
        GalleryPage::Parts => parts::steps(reader),
        GalleryPage::Menus => menus::steps(reader),
        GalleryPage::Dialogs => dialogs::steps(reader),
        // The cards and the sign hold no control, and what a row does its own tests press.
        GalleryPage::Cards | GalleryPage::Rent | GalleryPage::Tables => Vec::new(),
    };
    if steps.is_empty() {
        return Start::Failed(format!(
            "steps the {} page has too few parts to tour",
            page.name()
        ));
    }
    Start::Ready(steps)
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
    reader: Reader,
    mut outbox: Outbox,
    mut exits: MessageWriter<AppExit>,
) {
    if tour.steps.is_empty() {
        match start(&time, tour.page, &reader) {
            Start::Wait => return,
            Start::Failed(message) => {
                println!("tour: FAILED {message}");
                flush();
                exits.write(AppExit::error());
                return;
            }
            Start::Ready(steps) => {
                tour.steps = steps;
                begin_step(&mut tour, &mut outbox);
            }
        }
    }
    tour.elapsed += time.delta_secs();
    write_due_ops(&mut tour, &reader, &mut outbox);
    if tour.elapsed < STEP_SECONDS {
        return;
    }
    end_step(&mut tour, &reader);
    if tour.current + 1 >= tour.steps.len() {
        exits.write(finish(&tour));
        return;
    }
    tour.current += 1;
    begin_step(&mut tour, &mut outbox);
}

fn begin_step(tour: &mut Tour, outbox: &mut Outbox) {
    outbox.forget_presses();
    tour.elapsed = 0.0;
    tour.written = 0;
    tour.log_at_start = tour.log.len();
    println!("tour: step {}", tour.steps[tour.current].name);
    flush();
}

/// Writes every op of the running step whose moment has come. An op that cannot
/// be written fails the step.
fn write_due_ops(tour: &mut Tour, reader: &Reader, outbox: &mut Outbox) {
    let step = &tour.steps[tour.current];
    let due: Vec<Op> = step.ops[tour.written..]
        .iter()
        .take_while(|(at, _)| *at <= tour.elapsed)
        .map(|(_, op)| *op)
        .collect();
    tour.written += due.len();
    for op in due {
        if let Err(message) = outbox.write(op, reader) {
            let name = tour.steps[tour.current].name.clone();
            println!("tour: FAILED {name} {message}");
            flush();
            record_failure(tour, name);
        }
    }
}

/// Reads the page, prints what the step saw and records a failure.
fn end_step(tour: &mut Tour, reader: &Reader) {
    let step = &tour.steps[tour.current];
    let verdict = (step.check)(reader, &tour.log[tour.log_at_start..]);
    println!("tour: seen {} {}", step.name, verdict.seen);
    if !verdict.ok {
        println!("tour: FAILED {} did not reach its state", step.name);
        let name = step.name.clone();
        record_failure(tour, name);
    }
    flush();
}

/// Remembers that a step failed, once.
fn record_failure(tour: &mut Tour, name: String) {
    if !tour.failed.contains(&name) {
        tour.failed.push(name);
    }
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
