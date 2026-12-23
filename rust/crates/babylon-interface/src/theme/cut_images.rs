//! Cut frames, cut shadows and cut tabs as nine-sliced images, painted from
//! tokens. Each is drawn over the border box of its node, not the content box.

use std::collections::HashMap;

use bevy::asset::{Assets, Handle, RenderAssetUsages};
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::lifecycle::Insert;
use bevy::image::{Image, ImageSampler};
use bevy::math::Vec2;
use bevy::prelude::{Component, ImageNode, On, Query, Ref, Res, ResMut, Resource, Without};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite::{BorderRect, SliceScaleMode, TextureSlicer};
use bevy::ui::widget::NodeImageMode;
use bevy::ui::VisualBox;

use super::cut_block::{self, CutBlockSpec};
use super::cut_frame::{self, CutImage, CutShadowSpec, CutSlice, CutTabSpec};
use super::{CutFrameSpec, Theme, ThemeId};

/// A cut frame, as a spec, painted as a nine-sliced image on the node's
/// [`ImageNode`], drawn over the node's border box. An observer paints it when the component is inserted; a system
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

/// A cut tab, as a spec, painted as an image on the node's [`ImageNode`]: a
/// chrome or flat tab with a cut top-left corner and a diagonal right end. The
/// node must be exactly as high as the spec, so the image is stretched sideways
/// only. Painted as [`ThemedCutFrame`] is.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(ImageNode)]
pub struct ThemedCutTab(pub CutTabSpec);

/// A block, as a spec, painted as a nine-sliced image on the node's [`ImageNode`], drawn over the node's
/// border box. Painted as [`ThemedCutFrame`] is.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(ImageNode)]
pub struct ThemedCutBlock(pub CutBlockSpec);

/// What an image in the cache is drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CutImageKey {
    Frame(CutFrameSpec),
    Shadow(CutShadowSpec),
    Tab(CutTabSpec),
    Block(CutBlockSpec),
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
        CutImageKey::Tab(spec) => cut_frame::draw_tab(spec, theme),
        CutImageKey::Block(spec) => cut_block::draw_block(spec, theme),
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

/// Sets how a cut image is drawn on `node`: nine-sliced with `mode`, over the
/// node's border box. Bevy draws an image in the content box by default, which
/// would inset it by the node's padding and border. Every cut image is set
/// here, at construction and at every paint.
fn place(node: &mut ImageNode, mode: NodeImageMode) {
    node.image_mode = mode;
    node.visual_box = VisualBox::BorderBox;
}

/// An image node that draws a cut image with `mode` over its whole node.
fn cut_node(mode: NodeImageMode) -> ImageNode {
    let mut node = ImageNode::default();
    place(&mut node, mode);
    node
}

/// The nine-slice mode with `border` pixels on every side.
fn sliced(border: u16) -> NodeImageMode {
    sliced_sides(CutSlice {
        left: border,
        right: border,
        top: border,
        bottom: border,
    })
}

/// The nine-slice mode with the given border on each side.
fn sliced_sides(slice: CutSlice) -> NodeImageMode {
    NodeImageMode::Sliced(TextureSlicer {
        border: BorderRect {
            min_inset: Vec2::new(f32::from(slice.left), f32::from(slice.top)),
            max_inset: Vec2::new(f32::from(slice.right), f32::from(slice.bottom)),
        },
        center_scale_mode: SliceScaleMode::Stretch,
        sides_scale_mode: SliceScaleMode::Stretch,
        max_corner_scale: 1.0,
    })
}

/// The image node of a cut frame, sliced for its spec. Its image is the
/// default one until [`paint_frame`] runs, at insertion.
fn frame_node(spec: CutFrameSpec) -> ImageNode {
    cut_node(sliced(spec.border()))
}

/// The image node of a cut shadow, sliced for its spec.
fn shadow_node(spec: CutShadowSpec) -> ImageNode {
    cut_node(sliced(spec.border()))
}

/// The image node of a cut tab, sliced sideways for its spec.
fn tab_node(spec: CutTabSpec) -> ImageNode {
    cut_node(sliced_sides(spec.slice()))
}

/// A cut frame for `spec`, with its component.
///
/// The image node carries the spec's slice border at once. The image is
/// painted when the component is inserted, by an observer the theme plugin
/// registers, so the node has its pixels before the next update. A spec changed
/// in place, or a [`Theme`] change, is painted by `apply_cut_images` in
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

/// A cut tab for `spec`, with its component; painted as [`frame`] is. The node
/// that carries it must be `spec.height()` pixels high.
#[must_use]
pub fn tab(spec: CutTabSpec) -> (ImageNode, ThemedCutTab) {
    (tab_node(spec), ThemedCutTab(spec))
}

/// A block for `spec`, with its component; painted as [`frame`] is.
#[must_use]
pub fn block(spec: CutBlockSpec) -> (ImageNode, ThemedCutBlock) {
    (cut_node(sliced(spec.border())), ThemedCutBlock(spec))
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
    place(node, sliced(spec.border()));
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
    place(node, sliced(spec.border()));
}

/// [`paint_frame`] for a cut tab.
fn paint_tab(
    theme: ThemeId,
    cache: &mut CutImages,
    images: &mut Assets<Image>,
    spec: CutTabSpec,
    node: &mut ImageNode,
) {
    node.image = cache.handle(images, CutImageKey::Tab(spec), theme);
    place(node, sliced_sides(spec.slice()));
}

/// [`paint_frame`] for a block.
fn paint_block(
    theme: ThemeId,
    cache: &mut CutImages,
    images: &mut Assets<Image>,
    spec: CutBlockSpec,
    node: &mut ImageNode,
) {
    node.image = cache.handle(images, CutImageKey::Block(spec), theme);
    place(node, sliced(spec.border()));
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

/// [`paint_frame_on_insert`] for a cut tab.
///
/// # Panics
///
/// Panics as [`paint_frame_on_insert`] does.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(crate) fn paint_tab_on_insert(
    event: On<Insert<ThemedCutTab>>,
    (theme, cache, images): PaintResources,
    mut tabs: Query<(&ThemedCutTab, &mut ImageNode)>,
) {
    let (theme, mut cache, mut images) = loaded(theme, cache, images);
    let (themed, mut node) = tabs
        .get_mut(event.entity)
        .expect("a cut tab requires an ImageNode, so the inserted entity has both");
    paint_tab(theme.id(), &mut cache, &mut images, themed.0, &mut node);
}

/// [`paint_frame_on_insert`] for a block.
///
/// # Panics
///
/// Panics as [`paint_frame_on_insert`] does.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(crate) fn paint_block_on_insert(
    event: On<Insert<ThemedCutBlock>>,
    (theme, cache, images): PaintResources,
    mut blocks: Query<(&ThemedCutBlock, &mut ImageNode)>,
) {
    let (theme, mut cache, mut images) = loaded(theme, cache, images);
    let (themed, mut node) = blocks
        .get_mut(event.entity)
        .expect("a block requires an ImageNode, so the inserted entity has both");
    paint_block(theme.id(), &mut cache, &mut images, themed.0, &mut node);
}

/// Paints every block whose spec was changed in place, and every one when the [`Theme`] changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(crate) fn apply_cut_blocks(
    theme: Res<Theme>,
    mut cache: ResMut<CutImages>,
    mut images: ResMut<Assets<Image>>,
    mut blocks: Query<(Ref<ThemedCutBlock>, &mut ImageNode)>,
) {
    for (themed, mut node) in &mut blocks {
        if theme.is_changed() || themed.is_changed() {
            paint_block(theme.id(), &mut cache, &mut images, themed.0, &mut node);
        }
    }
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

/// The cut frames, which are not shadows or tabs.
type FramesOnly<'w, 's> = Query<
    'w,
    's,
    (Ref<'static, ThemedCutFrame>, &'static mut ImageNode),
    (Without<ThemedCutShadow>, Without<ThemedCutTab>),
>;

/// The cut shadows, which are not frames or tabs.
type ShadowsOnly<'w, 's> = Query<
    'w,
    's,
    (Ref<'static, ThemedCutShadow>, &'static mut ImageNode),
    (Without<ThemedCutFrame>, Without<ThemedCutTab>),
>;

/// The cut tabs, which are not frames or shadows.
type TabsOnly<'w, 's> = Query<
    'w,
    's,
    (Ref<'static, ThemedCutTab>, &'static mut ImageNode),
    (Without<ThemedCutFrame>, Without<ThemedCutShadow>),
>;

/// Paints every cut frame, cut shadow and cut tab whose component was changed in place,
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
    mut frames: FramesOnly,
    mut shadows: ShadowsOnly,
    mut tabs: TabsOnly,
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
    for (themed, mut node) in &mut tabs {
        if changed || themed.is_changed() {
            paint_tab(theme.id(), &mut cache, &mut images, themed.0, &mut node);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::Assets;
    use bevy::image::Image;
    use bevy::math::Vec2;
    use bevy::prelude::{App, Entity, ImageNode};
    use bevy::sprite::BorderRect;
    use bevy::ui::widget::NodeImageMode;
    use bevy::ui::VisualBox;

    use super::cut_frame;
    use super::{CutImages, ThemedCutFrame, ThemedCutShadow, ThemedCutTab};
    use crate::theme::cut_images;
    use crate::theme::{
        ColorToken, CutFace, CutFrameSpec, CutShadowSpec, CutTabSpec, InterfaceThemePlugin, Theme,
        ThemeId, CUT_SM, STROKE_FRAME,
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
        let entity = app.world_mut().spawn(cut_images::frame(spec)).id();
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
        let entity = app.world_mut().spawn(cut_images::shadow(spec)).id();
        assert_eq!(
            image_bytes(&app, &node_of(&app, entity)),
            cut_frame::draw_shadow(spec, ThemeId::Play).into_rgba()
        );
    }

    #[test]
    fn inserting_another_spec_on_the_same_entity_repaints_at_once() {
        let mut app = plugin_app();
        let entity = app.world_mut().spawn(cut_images::frame(key_spec())).id();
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
        let first = app.world_mut().spawn(cut_images::frame(key_spec())).id();
        let second = app.world_mut().spawn(cut_images::frame(key_spec())).id();
        app.update();
        assert_eq!(node_of(&app, first).image, node_of(&app, second).image);
        assert_eq!(app.world().resource::<CutImages>().len(), 1);
    }

    #[test]
    fn a_theme_switch_gives_the_other_palettes_pixels() {
        let mut app = plugin_app();
        let framed = app.world_mut().spawn(cut_images::frame(key_spec())).id();
        let shadowed = app
            .world_mut()
            .spawn(cut_images::shadow(CutShadowSpec::new(CUT_SM)))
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

    fn tab_spec() -> CutTabSpec {
        CutTabSpec::new(28.0, 9.0, CutFace::Chrome)
    }

    #[test]
    fn a_tab_is_painted_at_insertion_and_sliced_sideways_only() {
        let mut app = plugin_app();
        let spec = tab_spec();
        let entity = app.world_mut().spawn(cut_images::tab(spec)).id();
        let node = node_of(&app, entity);
        assert_eq!(
            image_bytes(&app, &node),
            cut_frame::draw_tab(spec, ThemeId::Play).into_rgba()
        );
        match node.image_mode {
            NodeImageMode::Sliced(slicer) => {
                assert_eq!(slicer.border.min_inset, Vec2::new(9.0, 0.0));
                assert_eq!(slicer.border.max_inset, Vec2::new(28.0, 0.0));
            }
            other => panic!("the tab is not sliced: {other:?}"),
        }
    }

    #[test]
    fn a_tab_changed_in_place_and_a_theme_switch_repaint_in_one_update() {
        let mut app = plugin_app();
        let entity = app.world_mut().spawn(cut_images::tab(tab_spec())).id();
        app.update();
        let critical = CutTabSpec::new(28.0, 8.0, CutFace::Fill(ColorToken::CrimsonDeep));
        app.world_mut()
            .entity_mut(entity)
            .get_mut::<ThemedCutTab>()
            .expect("the tab has its component")
            .0 = critical;
        app.update();
        assert_eq!(
            image_bytes(&app, &node_of(&app, entity)),
            cut_frame::draw_tab(critical, ThemeId::Play).into_rgba()
        );
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        assert_eq!(
            image_bytes(&app, &node_of(&app, entity)),
            cut_frame::draw_tab(critical, ThemeId::Observer).into_rgba()
        );
    }

    #[test]
    fn every_cut_image_is_drawn_in_the_border_box_from_insertion_on() {
        let mut app = plugin_app();
        let framed = app.world_mut().spawn(cut_images::frame(key_spec())).id();
        let shadowed = app
            .world_mut()
            .spawn(cut_images::shadow(CutShadowSpec::new(CUT_SM)))
            .id();
        let tabbed = app.world_mut().spawn(cut_images::tab(tab_spec())).id();
        let alone_frame = app.world_mut().spawn(ThemedCutFrame(key_spec())).id();
        let alone_shadow = app
            .world_mut()
            .spawn(ThemedCutShadow(CutShadowSpec::new(CUT_SM)))
            .id();
        let alone_tab = app.world_mut().spawn(ThemedCutTab(tab_spec())).id();
        let all = [
            framed,
            shadowed,
            tabbed,
            alone_frame,
            alone_shadow,
            alone_tab,
        ];
        let boxes = |app: &App| -> Vec<VisualBox> {
            all.iter()
                .map(|entity| node_of(app, *entity).visual_box)
                .collect()
        };
        assert_eq!(boxes(&app), vec![VisualBox::BorderBox; 6], "at insertion");
        app.update();
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        assert_eq!(boxes(&app), vec![VisualBox::BorderBox; 6], "theme switch");
        app.world_mut()
            .entity_mut(framed)
            .get_mut::<ThemedCutFrame>()
            .expect("the frame has its component")
            .0 = CutFrameSpec::new(
            CUT_SM,
            STROKE_FRAME,
            ColorToken::Gold,
            ColorToken::Gold,
            CutFace::Fill(ColorToken::Plate),
        );
        app.world_mut()
            .entity_mut(tabbed)
            .get_mut::<ThemedCutTab>()
            .expect("the tab has its component")
            .0 = CutTabSpec::new(28.0, 8.0, CutFace::Fill(ColorToken::CrimsonDeep));
        app.update();
        assert_eq!(boxes(&app), vec![VisualBox::BorderBox; 6], "spec change");
    }
}
