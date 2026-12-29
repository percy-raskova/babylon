//! Φ, the sign of imperial rent: a horned iron Φ with fire behind it.
//!
//! It is an instrument. The iron's own circle is every hour worked, and it is always one size. The area of the light
//! is what the pay is worth in hours at the world's average pay, on the same scale: what burns past the iron is Φ, and
//! where people are paid less than they work the light is caught inside it. The iron cracks red with the share of Φ
//! that is lost.
//!
//! It alone may glow (ADR413). A number in words always stands beside it, because the light is read at a glance and
//! not to a figure.

use std::path::{Path, PathBuf};

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::{
    App, Asset, AssetServer, Assets, Bundle, Commands, Component, DetectChanges, Entity, Handle,
    Image, IntoScheduleConfigs, MaterialNode, Node, Query, Res, ResMut, Time, TypePath, UiMaterial,
    UiMaterialPlugin, Update, Val, Vec4, Without,
};
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::{Shader, ShaderRef};
use bevy::ui::ComputedNode;

use super::card_motion::Motion;

/// Where the sign's pictures live in the embedded asset tree.
const EMBEDDED_DIR: &str = "babylon_interface/imperial-rent";

macro_rules! piece {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/imperial-rent/",
                $name
            )) as &[u8],
        )
    };
}

const PIECES: [(&str, &[u8]); 10] = [
    piece!("sign.wesl"),
    piece!("grain.png"),
    piece!("iron-64.png"),
    piece!("heat-64.png"),
    piece!("iron-128.png"),
    piece!("heat-128.png"),
    piece!("iron-256.png"),
    piece!("heat-256.png"),
    piece!("iron-512.png"),
    piece!("heat-512.png"),
];

/// The sides of the cuts, in pixels: the two small ones are cut heavier.
const CUTS: [u16; 4] = [64, 128, 256, 512];

/// The most the light's area is drawn at: past it the light would leave the picture. The number beside it goes on.
const WIDEST: f64 = 4.0;

/// The least a light burns at while anything is paid.
const EMBER: f64 = 0.16;

/// How long the light takes to come most of the way to a new reading, in seconds.
const SETTLES: f32 = 0.45;

/// What the sign reads, all of it in hours of one period and one unit.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq)]
pub struct ImperialRent {
    /// V: every hour worked, on the clock and at home.
    pub worked: u64,
    /// W: what the pay is worth, in hours at the world's average pay. The class rules give it.
    pub worth: u64,
    /// The Φ that burns brightest: in the county, what the campaign opened with.
    pub brightest: u64,
    /// The share of Φ lost against the best of its last two years, from 0 to 1.
    pub lost: f32,
}

impl ImperialRent {
    /// Φ: what the pay is worth less every hour worked. It is less than nothing where the order takes.
    #[must_use]
    pub fn phi(&self) -> i128 {
        i128::from(self.worth) - i128::from(self.worked)
    }

    /// The light of the reading. With no hours there is nothing to scale it by, so the iron stands
    /// cold. Where the hours are not known, the screen draws no sign at all.
    fn light(&self) -> Light {
        if self.worked == 0 || self.worth == 0 {
            return Light::OUT;
        }
        let area = share(self.worth, self.worked).min(WIDEST);
        let bright = match u64::try_from(self.phi()) {
            Ok(phi) if self.brightest > 0 => share(phi, self.brightest).clamp(EMBER, 1.0),
            _ => EMBER,
        };
        Light {
            area: narrow(area),
            bright: narrow(bright),
            lost: if self.lost.is_finite() {
                self.lost.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a share for a drawing: hours past 2^53 lose less than a pixel"
)]
fn share(part: u64, whole: u64) -> f64 {
    part as f64 / whole as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a bounded share, drawn on a graphics card that takes no finer number"
)]
const fn narrow(value: f64) -> f32 {
    value as f32
}

/// How the sign burns.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Light {
    area: f32,
    bright: f32,
    lost: f32,
}

impl Light {
    const OUT: Self = Self {
        area: 0.0,
        bright: 0.0,
        lost: 0.0,
    };

    /// This light, `seconds` further on its way to `next`.
    fn toward(self, next: Self, seconds: f32) -> Self {
        let left = (-seconds.max(0.0) / SETTLES).exp();
        let step = |from: f32, to: f32| {
            let now = (from - to).mul_add(left, to);
            if (now - to).abs() < 0.000_5 {
                to
            } else {
                now
            }
        };
        Self {
            area: step(self.area, next.area),
            bright: step(self.bright, next.bright),
            lost: step(self.lost, next.lost),
        }
    }

    const fn laid(self, motion: Motion) -> Vec4 {
        let moves = match motion {
            Motion::Full => 1.0,
            Motion::Reduced => 0.0,
        };
        Vec4::new(self.area, self.bright, self.lost, moves)
    }
}

/// The light as it stands on the screen, and the cut of the iron it is laid on.
#[derive(Component)]
struct Burning {
    now: Light,
    cut: u16,
}

/// The shader's own material.
#[derive(AsBindGroup, Asset, Clone, Debug, TypePath)]
struct Fire {
    #[uniform(0)]
    light: Vec4,
    #[texture(1)]
    #[sampler(2)]
    iron: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    heat: Handle<Image>,
    #[texture(5)]
    #[sampler(6)]
    grain: Handle<Image>,
}

impl UiMaterial for Fire {
    fn fragment_shader() -> ShaderRef {
        "embedded://babylon_interface/imperial-rent/sign.wesl".into()
    }
}

/// The sign of `reading`, `side` pixels wide and high with its glow. The iron stands about seven eighths of that high.
#[must_use]
pub fn imperial_rent(reading: ImperialRent, side: f32) -> impl Bundle {
    (
        Node {
            width: Val::Px(side),
            height: Val::Px(side),
            flex_shrink: 0.0,
            ..Node::default()
        },
        reading,
    )
}

/// The cut whose pixels fall nearest the screen's, never one that would be shown larger than it is where a finer is made.
fn cut_for(pixels: f32) -> u16 {
    CUTS.into_iter()
        .find(|cut| f32::from(*cut) * 1.15 >= pixels)
        .unwrap_or(CUTS[CUTS.len() - 1])
}

fn picture(server: &AssetServer, name: &str, sampler: ImageSampler) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            settings.is_srgb = false;
            settings.sampler = sampler.clone();
        })
        .load(format!("embedded://{EMBEDDED_DIR}/{name}"))
}

fn iron(server: &AssetServer, cut: u16) -> (Handle<Image>, Handle<Image>) {
    let load = |what: &str| picture(server, &format!("{what}-{cut}.png"), ImageSampler::linear());
    (load("iron"), load("heat"))
}

/// Lights a sign that has just been laid. It opens at its reading: only a change is watched.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn kindle(
    mut commands: Commands,
    server: Res<AssetServer>,
    motion: Res<Motion>,
    mut fires: ResMut<Assets<Fire>>,
    signs: Query<(Entity, &ImperialRent), Without<Burning>>,
) {
    for (sign, reading) in &signs {
        let cut = CUTS[CUTS.len() - 1];
        let now = reading.light();
        let (iron, heat) = iron(&server, cut);
        let grain = picture(
            &server,
            "grain.png",
            ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            }),
        );
        let fire = fires.add(Fire {
            light: now.laid(*motion),
            iron,
            heat,
            grain,
        });
        commands
            .entity(sign)
            .insert((Burning { now, cut }, MaterialNode(fire)));
    }
}

/// Brings each light to its reading, and lays it on the cut that fits its size on the screen.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn burn(
    time: Res<Time>,
    server: Res<AssetServer>,
    motion: Res<Motion>,
    mut fires: ResMut<Assets<Fire>>,
    mut signs: Query<(
        &ImperialRent,
        &ComputedNode,
        &mut Burning,
        &MaterialNode<Fire>,
    )>,
) {
    for (reading, node, mut burning, fire) in &mut signs {
        let next = match *motion {
            Motion::Full => burning.now.toward(reading.light(), time.delta_secs()),
            Motion::Reduced => reading.light(),
        };
        let cut = if node.size.y > 0.0 {
            cut_for(node.size.y)
        } else {
            burning.cut
        };
        if next == burning.now && cut == burning.cut && !motion.is_changed() {
            continue;
        }
        let Some(mut laid) = fires.get_mut(&fire.0) else {
            continue;
        };
        laid.light = next.laid(*motion);
        if cut != burning.cut {
            (laid.iron, laid.heat) = iron(&server, cut);
        }
        burning.now = next;
        burning.cut = cut;
    }
}

/// Embeds the sign and lights it, where the app draws: an app with no asset server, or no shaders, keeps the bare node.
pub(super) fn install(app: &mut App) {
    if !app.world().contains_resource::<Assets<Shader>>() {
        return;
    }
    let Some(registry) = app.world().get_resource::<EmbeddedAssetRegistry>() else {
        return;
    };
    for (name, bytes) in PIECES {
        registry.insert_asset(
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/imperial-rent"
            ))
            .join(name),
            &Path::new(EMBEDDED_DIR).join(name),
            bytes,
        );
    }
    app.add_plugins(UiMaterialPlugin::<Fire>::default())
        .add_systems(Update, (kindle, burn).chain());
}

#[cfg(test)]
mod tests {
    use bevy::asset::uuid::Uuid;
    use bevy::asset::{AssetId, AssetPlugin};
    use bevy::prelude::{App, Assets, MinimalPlugins};
    use bevy::shader::{Shader, ShaderCache, ShaderCacheSource, ShaderRef};
    use bevy::ui_render::prelude::UiMaterial;

    use super::{cut_for, Fire, ImperialRent, Light, PIECES, WIDEST};

    const MILLION: u64 = 1_000_000;

    fn county(worked: u64, worth: u64, lost: f32) -> ImperialRent {
        ImperialRent {
            worked: worked * MILLION,
            worth: worth * MILLION,
            brightest: 220 * MILLION,
            lost,
        }
    }

    #[test]
    fn the_light_is_the_hours_the_pay_is_worth_on_the_scale_of_the_hours_worked() {
        let light = county(200, 420, 0.0).light();
        assert!((light.area - 2.1).abs() < 1e-6, "{light:?}");
        assert!((light.bright - 1.0).abs() < 1e-6, "{light:?}");
        // At no rent the light just fills the ring, and below it the light is caught inside.
        assert!((county(200, 200, 0.0).light().area - 1.0).abs() < 1e-6);
        assert!(county(200, 60, 0.0).light().area < 1.0);
    }

    #[test]
    fn it_dims_with_the_hours_of_rent_and_cracks_with_the_share_lost() {
        let light = county(180, 240, 0.73).light();
        assert!((light.bright - 60.0 / 220.0).abs() < 1e-6, "{light:?}");
        assert!((light.lost - 0.73).abs() < 1e-6, "{light:?}");
    }

    #[test]
    fn an_app_that_draws_nothing_keeps_the_bare_node() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        super::install(&mut app);
        assert!(!app.world().contains_resource::<Assets<Fire>>());
        app.update();
    }

    #[test]
    fn a_reading_that_cannot_be_scaled_leaves_the_iron_cold() {
        assert_eq!(ImperialRent::default().light(), Light::OUT);
        assert_eq!(county(0, 10, 0.0).light(), Light::OUT);
        assert!(county(200, 420, f32::NAN).light().lost.abs() < f32::EPSILON);
    }

    #[test]
    fn the_light_stays_in_its_picture() {
        let light = county(1, 1_000, 2.0).light();
        assert!(f64::from(light.area) <= WIDEST);
        assert!(light.lost <= 1.0 && light.bright <= 1.0, "{light:?}");
    }

    #[test]
    fn a_change_is_watched_and_ends_at_the_reading() {
        let from = county(200, 420, 0.0).light();
        let to = county(180, 240, 0.73).light();
        let mut now = from.toward(to, 0.2);
        assert!(now.area < from.area && now.area > to.area, "{now:?}");
        for _ in 0..40 {
            now = now.toward(to, 0.2);
        }
        assert_eq!(now, to);
    }

    #[test]
    fn a_small_sign_is_laid_on_a_heavier_cut() {
        assert_eq!(cut_for(32.0), 64);
        assert_eq!(cut_for(96.0), 128);
        assert_eq!(cut_for(224.0), 256);
        assert_eq!(cut_for(572.0), 512);
        assert_eq!(cut_for(4_000.0), 512);
    }

    #[test]
    fn the_shader_resolves_its_imports_through_the_games_shader_cache() {
        let ShaderRef::Path(path) = Fire::fragment_shader() else {
            panic!("the sign loads its embedded shader");
        };
        let name = path.path().file_name().and_then(|name| name.to_str());
        let (_, source) = PIECES
            .into_iter()
            .find(|(piece, _)| Some(*piece) == name)
            .expect("the shader is embedded under the name it is loaded by");
        let source = std::str::from_utf8(source).expect("the shader is text");
        let mut cache = ShaderCache::<String, ()>::new((), |(), source, _| match source {
            ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
            ShaderCacheSource::SpirV(_) => panic!("WESL resolves to WGSL"),
        });
        let id = |number| AssetId::Uuid {
            uuid: Uuid::from_u128(number),
        };
        for (number, body, at) in [
            (
                1,
                "struct UiVertexOutput { @location(0) uv: vec2<f32>, @location(3) size: vec2<f32>, };",
                "embedded://bevy_ui_render/ui_vertex_output.wesl",
            ),
            (
                2,
                "struct Globals { time: f32, };",
                "embedded://bevy_render/globals.wesl",
            ),
        ] {
            cache.set_shader(id(number), Shader::from_wesl(body, at));
        }
        cache.set_shader(id(3), Shader::from_wesl(source, path.to_string()));
        let compiled = cache
            .get(0, id(3), &[])
            .expect("the sign's shader resolves and compiles");
        assert!(compiled.contains("fn fragment"));
    }
}
