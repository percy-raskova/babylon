//! The three font faces of the design system, embedded in the binary.

use std::path::{Path, PathBuf};

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::asset::{AssetServer, Handle};
use bevy::prelude::{App, Font, Resource};

use super::FontFamily;

/// Where this crate's faces live in the embedded asset tree. The client embeds
/// its own copies under `fonts/`; this folder keeps the two apart.
const EMBEDDED_DIR: &str = "babylon_interface/fonts";

const DISPLAY_FILE: &str = "BarlowCondensed-SemiBold.ttf";
const BODY_FILE: &str = "SourceSans3[wght].ttf";
const SCRIPT_FILE: &str = "PinyonScript-Regular.ttf";

const EMBEDDED_FONTS: [(&str, &[u8]); 3] = [
    (
        SCRIPT_FILE,
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/fonts/PinyonScript-Regular.ttf"
        )),
    ),
    (
        BODY_FILE,
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/fonts/SourceSans3[wght].ttf"
        )),
    ),
    (
        DISPLAY_FILE,
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/fonts/BarlowCondensed-SemiBold.ttf"
        )),
    ),
];

/// The font handles of the three families.
#[derive(Clone, Debug, Default, Resource)]
pub struct InterfaceFonts {
    /// Barlow Condensed semibold.
    pub display: Handle<Font>,
    /// Source Sans 3, a variable-weight face.
    pub body: Handle<Font>,
    /// Pinyon Script.
    pub script: Handle<Font>,
}

impl InterfaceFonts {
    /// The handle of a family.
    #[must_use]
    pub fn handle(&self, family: FontFamily) -> Handle<Font> {
        match family {
            FontFamily::Display => self.display.clone(),
            FontFamily::Body => self.body.clone(),
            FontFamily::Script => self.script.clone(),
        }
    }
}

/// Embeds the faces and inserts [`InterfaceFonts`]. An app without the asset
/// plugin gets default handles, so a headless app can still build text nodes.
pub(super) fn install(app: &mut App) {
    let loaded = load_embedded(app);
    app.insert_resource(loaded.unwrap_or_default());
}

fn load_embedded(app: &App) -> Option<InterfaceFonts> {
    let registry = app.world().get_resource::<EmbeddedAssetRegistry>()?;
    let server = app.world().get_resource::<AssetServer>()?;
    for (name, bytes) in EMBEDDED_FONTS {
        registry.insert_asset(
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/fonts"
            ))
            .join(name),
            &Path::new(EMBEDDED_DIR).join(name),
            bytes,
        );
    }
    let load = |name: &str| server.load(format!("embedded://{EMBEDDED_DIR}/{name}"));
    Some(InterfaceFonts {
        display: load(DISPLAY_FILE),
        body: load(BODY_FILE),
        script: load(SCRIPT_FILE),
    })
}
