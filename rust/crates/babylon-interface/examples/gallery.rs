//! Opens the interface gallery in a window, with no database.
//!
//! `--page parts|menus|dialogs|cards|rent|tables` opens a page (the default is `parts`), `--theme
//! observer` starts in the observer theme and `--exit-after <seconds>` quits by
//! itself. `T` switches the theme, `1` to `6` change the page, and on the
//! `dialogs` page `D` swaps the dialog. `Escape` quits, except while a dialog is
//! on screen, where it belongs to the dialog.
//!
//! `--tour` runs the scripted tour of the opened page instead: it writes pointer
//! and keyboard input as Bevy messages (the operating system's pointer never
//! moves), prints one `tour: step <name>` line as each step starts and one
//! `tour: seen <name> ...` line as it ends, and exits with code 1 when a step
//! did not see its state or the page does not fit the window. `--tour` and
//! `--exit-after` cannot be combined. An unknown argument or page ends with code 2.

#[path = "gallery/tour.rs"]
mod tour;
#[path = "gallery/viewer.rs"]
mod viewer;

use std::process;

use bevy::app::AppExit;

use babylon_interface::gallery;

fn main() -> AppExit {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let options = match gallery::parse_options(&arguments) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            eprintln!("{}", gallery::usage());
            process::exit(2);
        }
    };
    viewer::build_app(&options).run()
}
