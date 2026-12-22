//! The class hypergraph of the Classes workspace (ADR342): what the client reads of it.
//!
//! [`read`] holds the one read of the workspace. The scene draws what that read installs, and
//! the wiki page of a class composes its cards from it.

pub(crate) mod read;

#[cfg(test)]
mod page_tests;
