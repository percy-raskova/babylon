//! The interface theme and kit of the Bevy client.
//!
//! This crate depends on Bevy only. The theme and the kit name no game subject;
//! the gallery page holds sample text only. It reads no database and depends on
//! no `babylon-*` crate. Its colours, sizes and type styles live
//! in [`theme`]; `theme/generated.rs` is generated from `tokens.json` by
//! `tools/generate_interface_theme.py` and is never edited by hand.

pub mod gallery;
pub mod kit;
pub mod theme;
