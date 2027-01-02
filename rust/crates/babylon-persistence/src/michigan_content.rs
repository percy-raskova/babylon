//! Explicit Michigan control choices imported into the common captured catalog.

#[cfg(test)]
mod tests;

#[path = "michigan_content/preset.rs"]
mod preset;

pub use preset::{
    MichiganContentError, MichiganContentPreset, FIXED_SEED, MICHIGAN_CONTENT_PRESETS,
};
