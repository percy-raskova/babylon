//! What every company's shares sell for, and what moved them: a strip under the top bar, and a page.
//!
//! `read` brings the share market of one committed period from the save, for both of them. The papers print it, so
//! the organization's view reads it as well as the full one. `words` turns a reading into what is written, with
//! arithmetic alone. `strip` stands under the top bar of every workspace, `page` fills a workspace of its own,
//! and `plugin` holds the key and what a press opens. `company_page` is the page of one company, and `company` makes its
//! words. Both pages lay their parts with `hand`. `hour` sets what an hour's work gets beside the world's.
//!
//! The engine sets every price at the close of a period, so a number here changes once a turn and stands still
//! between two turns.

mod company;
mod company_page;
mod hand;
mod hour;
mod page;
mod plugin;
mod read;
mod strip;
pub(crate) mod words;

pub use plugin::MarketPlugin;
pub(crate) use plugin::{MarketCommand, OPEN_LABEL};
pub(crate) use read::Current;
pub(crate) use strip::HEIGHT as STRIP_HEIGHT;

/// Test support: a world that has read a share market, and a small one to read.
#[cfg(test)]
pub(crate) use read::hold;
#[cfg(test)]
pub(crate) use words::support;
