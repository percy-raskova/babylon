//! Opens the interface gallery in a window, with no database.
//!
//! `--theme observer` starts in the observer theme and `--exit-after <seconds>`
//! quits by itself. `T` switches the theme and `Escape` quits.
//!
//! `--tour` runs a scripted tour instead: it writes pointer and keyboard input
//! as Bevy messages (the operating system's pointer never moves), prints one
//! `tour: step <name>` line as each step starts and one `tour: seen <name> ...`
//! line as it ends, and exits with code 1 when a step did not see its state.
//! `--tour` and `--exit-after` cannot be combined.

#[path = "gallery/tour.rs"]
mod tour;
#[path = "gallery/viewer.rs"]
mod viewer;

use std::process;

use bevy::app::AppExit;

fn main() -> AppExit {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let options = match viewer::parse_options(&arguments) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("usage: gallery [--theme play|observer] [--exit-after <seconds> | --tour]");
            process::exit(2);
        }
    };
    viewer::build_app(&options).run()
}
