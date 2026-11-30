//! Cut frames and cut shadows as nine-sliced images, painted from tokens.

use std::collections::HashMap;

use bevy::asset::{Assets, Handle, RenderAssetUsages};
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::lifecycle::Insert;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::{Component, ImageNode, On, Query, Ref, Res, ResMut, Resource, Without};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite::{BorderRect, SliceScaleMode, TextureSlicer};
use bevy::ui::widget::NodeImageMode;

use super::cut_frame::{self, CutImage, CutShadowSpec};
use super::{CutFrameSpec, Theme, ThemeId};

/// A cut frame, as a spec, painted as a nine-sliced image on the node's
/// [`ImageNode`]. An observer paints it when the component is inserted; a system
/// repaints it when the spec changes in place or the [`Theme`] changes.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(ImageNode)]
pub struct ThemedCutFrame(pub CutFrameSpec);

/// A cut shadow, as a spec: the part's outline in the shadow colour. The node
/// sits behind its part, moved right and down by the shadow length, and the
/// pointer ignores it.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(ImageNode)]
pub struct ThemedCutShadow(pub CutShadowSpec);

/// What an image in the cache is drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CutImageKey {
    Frame(CutFrameSpec),
    Shadow(CutShadowSpec),
}

/// One image handle for each distinct spec and palette.
#[derive(Debug, Default, Resource)]
pub struct CutImages {
    handles: HashMap<(CutImageKey, ThemeId), Handle<Image>>,
}

impl CutImages {
    /// How many distinct images the cache holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.handles.len()
    }

    /// Whether the cache holds no image.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.handles.is_empty()
    }

    fn handle(
        &mut self,
        images: &mut Assets<Image>,
        key: CutImageKey,
        theme: ThemeId,
    ) -> Handle<Image> {
        self.handles
            .entry((key, theme))
            .or_insert_with(|| images.add(bevy_image(&draw(key, theme))))
            .clone()
    }
}

/// Draws a cached image's pixels.
///
/// # Panics
///
/// Panics with the drawing error when a chrome face does not fit its border: a
/// spec that cannot be drawn is a fault in the widget that made it.
fn draw(key: CutImageKey, theme: ThemeId) -> CutImage {
    match key {
        CutImageKey::Frame(spec) => cut_frame::draw_frame(spec, theme)
            .unwrap_or_else(|error| panic!("cannot draw the cut frame {spec:?}: {error}")),
        CutImageKey::Shadow(spec) => cut_frame::draw_shadow(spec, theme),
    }
}

/// The Bevy image of drawn pixels, with nearest sampling.
fn bevy_image(drawn: &CutImage) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: u32::from(drawn.width()),
            height: u32::from(drawn.height()),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        drawn.rgba().to_vec(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// The nine-slice mode with `border` pixels on every side.
fn sliced(border: u16) -> NodeImageMode {
    NodeImageMode::Sliced(TextureSlicer {
        border: BorderRect::all(f32::from(border)),
        center_scale_mode: SliceScaleMode::Stretch,
        sides_scale_mode: SliceScaleMode::Stretch,
        max_corner_scale: 1.0,
    })
}

/// The image node of a cut frame, sliced for its spec. Its image is the
/// default one until [`paint_frame`] runs, at insertion.
fn frame_node(spec: CutFrameSpec) -> ImageNode {
    ImageNode {
        image_mode: sliced(spec.border()),
        ..ImageNode::default()
    }
}

/// The image node of a cut shadow, sliced for its spec.
fn shadow_node(spec: CutShadowSpec) -> ImageNode {
    ImageNode {
        image_mode: sliced(spec.border()),
        ..ImageNode::default()
    }
}

/// A cut frame for `spec`, with its component.
///
/// The image node carries the spec's slice border at once. The image is
/// painted when the component is inserted, by an observer the theme plugin
/// registers, so the node has its pixels before the next update. A spec changed
/// in place, or a [`Theme`] change, is painted by [`apply_cut_images`] in
/// `InterfaceSystems::Paint`.
#[must_use]
pub fn frame(spec: CutFrameSpec) -> (ImageNode, ThemedCutFrame) {
    (frame_node(spec), ThemedCutFrame(spec))
}

/// A cut shadow for `spec`, with its component; painted as [`frame`] is.
#[must_use]
pub fn shadow(spec: CutShadowSpec) -> (ImageNode, ThemedCutShadow) {
    (shadow_node(spec), ThemedCutShadow(spec))
}

/// Sets `node` to the cached image of `spec` in `theme`, sliced for the spec,
/// drawing the image first when it is missing. The observer and the painting
/// system both call this, so they cannot differ.
fn paint_frame(
    theme: ThemeId,
    cache: &mut CutImages,
    images: &mut Assets<Image>,
    spec: CutFrameSpec,
    node: &mut ImageNode,
) {
    node.image = cache.handle(images, CutImageKey::Frame(spec), theme);
    node.image_mode = sliced(spec.border());
}

/// [`paint_frame`] for a cut shadow.
fn paint_shadow(
    theme: ThemeId,
    cache: &mut CutImages,
    images: &mut Assets<Image>,
    spec: CutShadowSpec,
    node: &mut ImageNode,
) {
    node.image = cache.handle(images, CutImageKey::Shadow(spec), theme);
    node.image_mode = sliced(spec.border());
}

/// The resources an insertion observer paints from. A missing one is a wrong
/// plugin order: the theme plugin must be added before a cut part is inserted.
type PaintResources<'a> = (
    Option<Res<'a, Theme>>,
    Option<ResMut<'a, CutImages>>,
    Option<ResMut<'a, Assets<Image>>>,
);

/// Paints a cut frame the moment its component is inserted, including an
/// insertion over an existing component with a new spec.
///
/// # Panics
///
/// Panics when the [`Theme`], the [`CutImages`] cache or `Assets<Image>` is
/// missing, or when the entity has no [`ImageNode`].
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(crate) fn paint_frame_on_insert(
    event: On<Insert<ThemedCutFrame>>,
    (theme, cache, images): PaintResources,
    mut frames: Query<(&ThemedCutFrame, &mut ImageNode)>,
) {
    let (theme, mut cache, mut images) = loaded(theme, cache, images);
    let (themed, mut node) = frames
        .get_mut(event.entity)
        .expect("a cut frame requires an ImageNode, so the inserted entity has both");
    paint_frame(theme.id(), &mut cache, &mut images, themed.0, &mut node);
}

/// [`paint_frame_on_insert`] for a cut shadow.
///
/// # Panics
///
/// Panics as [`paint_frame_on_insert`] does.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(crate) fn paint_shadow_on_insert(
    event: On<Insert<ThemedCutShadow>>,
    (theme, cache, images): PaintResources,
    mut shadows: Query<(&ThemedCutShadow, &mut ImageNode)>,
) {
    let (theme, mut cache, mut images) = loaded(theme, cache, images);
    let (themed, mut node) = shadows
        .get_mut(event.entity)
        .expect("a cut shadow requires an ImageNode, so the inserted entity has both");
    paint_shadow(theme.id(), &mut cache, &mut images, themed.0, &mut node);
}

/// The three resources, or a stop naming the wrong plugin order.
fn loaded<'a>(
    theme: Option<Res<'a, Theme>>,
    cache: Option<ResMut<'a, CutImages>>,
    images: Option<ResMut<'a, Assets<Image>>>,
) -> (
    Res<'a, Theme>,
    ResMut<'a, CutImages>,
    ResMut<'a, Assets<Image>>,
) {
    match (theme, cache, images) {
        (Some(theme), Some(cache), Some(images)) => (theme, cache, images),
        _ => panic!(
            "a cut part was inserted before InterfaceThemePlugin: the Theme, the CutImages \
             cache and Assets<Image> must exist, so add the plugin first"
        ),
    }
}

/// Paints every cut frame and cut shadow whose component was changed in place,
/// and every one when the [`Theme`] resource changes. Insertion is painted by
/// the observers; this system covers the two cases they do not see.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(crate) fn apply_cut_images(
    theme: Res<Theme>,
    mut cache: ResMut<CutImages>,
    mut images: ResMut<Assets<Image>>,
    mut frames: Query<(Ref<ThemedCutFrame>, &mut ImageNode), Without<ThemedCutShadow>>,
    mut shadows: Query<(Ref<ThemedCutShadow>, &mut ImageNode), Without<ThemedCutFrame>>,
) {
    let changed = theme.is_changed();
    for (themed, mut node) in &mut frames {
        if changed || themed.is_changed() {
            paint_frame(theme.id(), &mut cache, &mut images, themed.0, &mut node);
        }
    }
    for (themed, mut node) in &mut shadows {
        if changed || themed.is_changed() {
            paint_shadow(theme.id(), &mut cache, &mut images, themed.0, &mut node);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::Assets;
    use bevy::image::Image;
    use bevy::prelude::{App, Entity, ImageNode};
    use bevy::sprite::BorderRect;
    use bevy::ui::widget::NodeImageMode;

    use super::cut_frame;
    use super::{frame, shadow, CutImages, ThemedCutFrame, ThemedCutShadow};
    use crate::theme::{
        ColorToken, CutFace, CutFrameSpec, CutShadowSpec, InterfaceThemePlugin, Theme, ThemeId,
        CUT_SM, STROKE_FRAME,
    };

    fn key_spec() -> CutFrameSpec {
        CutFrameSpec::new(
            CUT_SM,
            STROKE_FRAME,
            ColorToken::Chrome1,
            ColorToken::Chrome3,
            CutFace::Fill(ColorToken::Plate),
        )
    }

    fn plugin_app() -> App {
        let mut app = App::new();
        app.add_plugins(InterfaceThemePlugin::headless());
        app
    }

    fn image_bytes(app: &App, node: &ImageNode) -> Vec<u8> {
        app.world()
            .resource::<Assets<Image>>()
            .get(&node.image)
            .and_then(|image| image.data.clone())
            .unwrap_or_default()
    }

    fn node_of(app: &App, entity: Entity) -> ImageNode {
        app.world()
            .entity(entity)
            .get::<ImageNode>()
            .cloned()
            .unwrap_or_default()
    }

    #[test]
    fn a_frame_spawned_alone_is_painted_after_one_update_with_its_border() {
        let mut app = plugin_app();
        let spec = key_spec();
        let entity = app.world_mut().spawn(ThemedCutFrame(spec)).id();
        app.update();
        let node = node_of(&app, entity);
        let expected = cut_frame::draw_frame(spec, ThemeId::Play).expect("a fill face always fits");
        assert_eq!(image_bytes(&app, &node), expected.into_rgba());
        match node.image_mode {
            NodeImageMode::Sliced(slicer) => {
                assert_eq!(slicer.border, BorderRect::all(f32::from(spec.border())));
            }
            other => panic!("the frame is not sliced: {other:?}"),
        }
    }

    #[test]
    fn a_shadow_spawned_alone_is_painted_after_one_update() {
        let mut app = plugin_app();
        let spec = CutShadowSpec::new(CUT_SM);
        let entity = app.world_mut().spawn(ThemedCutShadow(spec)).id();
        app.update();
        let node = node_of(&app, entity);
        assert_eq!(
            image_bytes(&app, &node),
            cut_frame::draw_shadow(spec, ThemeId::Play).into_rgba()
        );
    }

    #[test]
    fn a_frame_is_painted_at_insertion_with_no_update() {
        let mut app = plugin_app();
        let spec = key_spec();
        let entity = app.world_mut().spawn(frame(spec)).id();
        let node = node_of(&app, entity);
        let expected = cut_frame::draw_frame(spec, ThemeId::Play).expect("a fill face fits");
        assert_eq!(image_bytes(&app, &node), expected.into_rgba());
        match node.image_mode {
            NodeImageMode::Sliced(slicer) => {
                assert_eq!(slicer.border, BorderRect::all(f32::from(spec.border())));
            }
            other => panic!("the frame is not sliced: {other:?}"),
        }
    }

    #[test]
    fn a_shadow_is_painted_at_insertion_with_no_update() {
        let mut app = plugin_app();
        let spec = CutShadowSpec::new(CUT_SM);
        let entity = app.world_mut().spawn(shadow(spec)).id();
        assert_eq!(
            image_bytes(&app, &node_of(&app, entity)),
            cut_frame::draw_shadow(spec, ThemeId::Play).into_rgba()
        );
    }

    #[test]
    fn inserting_another_spec_on_the_same_entity_repaints_at_once() {
        let mut app = plugin_app();
        let entity = app.world_mut().spawn(frame(key_spec())).id();
        let other = CutFrameSpec::new(
            CUT_SM,
            STROKE_FRAME,
            ColorToken::Gold,
            ColorToken::Crimson,
            CutFace::Fill(ColorToken::Plate),
        );
        app.world_mut()
            .entity_mut(entity)
            .insert(ThemedCutFrame(other));
        let expected = cut_frame::draw_frame(other, ThemeId::Play).expect("a fill face fits");
        assert_eq!(
            image_bytes(&app, &node_of(&app, entity)),
            expected.into_rgba()
        );
    }

    #[test]
    fn equal_specs_share_one_image_handle() {
        let mut app = plugin_app();
        let first = app.world_mut().spawn(frame(key_spec())).id();
        let second = app.world_mut().spawn(frame(key_spec())).id();
        app.update();
        assert_eq!(node_of(&app, first).image, node_of(&app, second).image);
        assert_eq!(app.world().resource::<CutImages>().len(), 1);
    }

    #[test]
    fn a_theme_switch_gives_the_other_palettes_pixels() {
        let mut app = plugin_app();
        let framed = app.world_mut().spawn(frame(key_spec())).id();
        let shadowed = app
            .world_mut()
            .spawn(shadow(CutShadowSpec::new(CUT_SM)))
            .id();
        app.update();
        let play_frame = node_of(&app, framed).image;
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        let node = node_of(&app, framed);
        assert_ne!(node.image, play_frame);
        assert_eq!(
            image_bytes(&app, &node),
            cut_frame::draw_frame(key_spec(), ThemeId::Observer)
                .expect("a fill face always fits")
                .into_rgba()
        );
        assert_eq!(
            image_bytes(&app, &node_of(&app, shadowed)),
            cut_frame::draw_shadow(CutShadowSpec::new(CUT_SM), ThemeId::Observer).into_rgba()
        );
    }
}
