//! The gallery: five pages that show every kit widget.
//!
//! `parts` shows the small parts, `menus` the plate and the card in each state
//! and a menu list, and `dialogs` a menu dialog and a critical statement dialog
//! over the `parts` page. `cards` shows a card of every kind, and `rent`
//! the sign of imperial rent. The example in `examples/gallery.rs` opens one.

mod cards;
mod dialogs;
mod menus;
mod options;
mod page;
mod parts;
mod rent;
mod shared;
#[cfg(test)]
mod test_support;

pub use dialogs::{
    swap_dialog, DialogKind, GalleryDialog, GalleryPlugin, StatementKey, STATEMENT_SAFE_LABEL,
};
pub use options::{parse_options, usage, Options};
pub use page::{replace, show, GalleryPage, PageRoot, UnknownPage};
pub use parts::CardRow;
