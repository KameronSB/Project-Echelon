//! Dense tactical faces use the stock Bevy UI pipeline. A face and its
//! annotations are atlas quads, in the exact order used by pointer resolution.
//! Only the three z-order roots participate in Bevy layout and extraction.
use super::*;
use crate::{selection::UnitSelection, session::SessionAppExt};
use bevy::{
    math::Affine2,
    render::{Extract, ExtractSchedule, RenderApp},
    ui::{ComputedStackIndex, ComputedUiTargetCamera},
    ui_render::{
        ExtractedGlyph, ExtractedUiItem, ExtractedUiNode, ExtractedUiNodes, RenderUiSystems,
        UiCameraMap,
    },
};

const SCALE: f32 = 2.;
const LAYERS: [i32; 3] = [8, 13, 14];
const SIZE: UVec2 = UVec2::new(2048, 768);
const CELL: UVec2 = UVec2::new(200, 76);
const COLUMNS: u32 = SIZE.x / CELL.x;

#[derive(Component)]
struct BatchLayer(usize);

pub(super) fn register(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render.add_systems(
        ExtractSchedule,
        extract.after(RenderUiSystems::ExtractInlineImages),
    );
    app.init_session_resource::<CounterBatch>()
        .add_session_systems(Startup, |mut commands: Commands| {
            for (i, z) in LAYERS.into_iter().enumerate() {
                commands.spawn((
                    BatchLayer(i),
                    GlobalZIndex(z),
                    absolute(0., 0., 1., 1.),
                    FocusPolicy::Pass,
                ));
            }
        });
}

/// The root has no background, text, image or other standard artwork. Bevy
/// invalidates the render entities when a root is changed or removed. Own
/// changes only replace the glyph list of the one node we allocate per layer.
fn extract(
    mut commands: Commands,
    mut nodes: ResMut<ExtractedUiNodes>,
    batch: Extract<Res<CounterBatch>>,
    layers: Extract<
        Query<(
            Entity,
            &BatchLayer,
            &ComputedStackIndex,
            &ComputedUiTargetCamera,
        )>,
    >,
    cameras: Extract<UiCameraMap>,
) {
    let mut cameras = cameras.get_mapper();
    for (entity, layer, stack, target) in layers.iter() {
        let main = entity.into();
        let glyphs = &batch.layers[layer.0];
        if glyphs.is_empty() {
            if let Some((_, entries)) = nodes.uinodes.remove(&main) {
                for (entity, _) in entries {
                    commands.entity(entity).despawn();
                }
            }
            continue;
        }
        let Some(camera) = cameras.map(target) else {
            continue;
        };
        let Some(image) = batch.atlas.as_ref() else {
            continue;
        };
        let (_, entries) = nodes
            .uinodes
            .entry(main)
            .or_insert_with(|| (camera, default()));
        if !entries.is_empty() && !batch.is_changed() {
            continue;
        }
        let id = entries
            .keys()
            .next()
            .copied()
            .unwrap_or_else(|| commands.spawn_empty().id());
        let node = entries.entry(id).or_insert_with(|| ExtractedUiNode {
            z_order: stack.0 as f32,
            image: image.id(),
            clip: None,
            transform: Affine2::IDENTITY,
            item: ExtractedUiItem::Glyphs { glyphs: Vec::new() },
        });
        node.transform = Affine2::from_scale(Vec2::splat(batch.scale * batch.dpi / SCALE));
        if let ExtractedUiItem::Glyphs { glyphs: current } = &mut node.item {
            current.clear();
            current.extend(glyphs.iter().map(|g| ExtractedGlyph {
                color: g.color,
                translation: g.translation,
                rect: g.rect,
            }));
        }
    }
}

#[derive(Default, Resource)]
pub(crate) struct CounterBatch {
    pub(crate) active: bool,
    layers: [Vec<ExtractedGlyph>; 3],
    atlas: Option<Handle<Image>>,
    tiles: BTreeMap<TemplateKey, Rect>,
    revision: Option<u64>,
    hovered: Option<usize>,
    scale: f32,
    dpi: f32,
    selection: UnitSelection,
    highlight: u64,
    pub(super) uploaded: bool,
}

impl CounterBatch {
    pub(crate) fn toggle(&mut self, active: bool) {
        self.active = active;
        self.revision = None;
        for layer in &mut self.layers {
            layer.clear();
        }
    }

    pub(crate) fn needs_update(
        &self,
        revision: u64,
        hovered: Option<usize>,
        scale: f32,
        dpi: f32,
        selection: &UnitSelection,
        highlight: u64,
    ) -> bool {
        self.revision != Some(revision)
            || self.hovered != hovered
            || self.scale != scale
            || self.dpi != dpi
            || &self.selection != selection
            || self.highlight != highlight
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin(
        &mut self,
        revision: u64,
        hovered: Option<usize>,
        scale: f32,
        dpi: f32,
        selection: &UnitSelection,
        highlight: u64,
        images: &mut Assets<Image>,
    ) {
        self.revision = Some(revision);
        self.hovered = hovered;
        self.scale = scale;
        self.dpi = dpi;
        self.selection.clone_from(selection);
        self.highlight = highlight;
        for layer in &mut self.layers {
            layer.clear();
        }
        self.atlas.get_or_insert_with(|| images.add(make_atlas()));
    }

    pub(super) fn uploaded_bytes(&self) -> u64 {
        if self.uploaded {
            u64::from(SIZE.x) * u64::from(SIZE.y) * 4
        } else {
            0
        }
    }

    pub(crate) fn push(
        &mut self,
        images: &mut Assets<Image>,
        content: &CounterContent,
        face: Rect,
        layer: i32,
        accent: Option<&Option<Color>>,
        hovered: bool,
    ) {
        let hq = content.symbol == CounterSymbol::Headquarters;
        let size = face.size().round();
        let key = TemplateKey {
            faction: content.faction,
            symbol: content.symbol,
            echelon: content.echelon,
            browser: false,
            overflow: false,
            width: size.x as u32,
            height: size.y as u32,
            operational: false,
            compact: false,
        };
        let slot = self.tiles.len() as u32;
        let rect = *self.tiles.entry(key).or_insert_with_key(|key| {
            self.uploaded = true;
            let origin = UVec2::new(
                (slot % COLUMNS) * CELL.x + 2,
                (slot / COLUMNS) * CELL.y + 80,
            );
            if let Some(mut image) = self
                .atlas
                .as_ref()
                .and_then(|handle| images.get_mut(handle))
            {
                paint_tile(&mut image, key, origin);
            }
            Rect::from_corners(origin.as_vec2(), origin.as_vec2() + size * SCALE)
        });
        let out = &mut self.layers[match layer {
            14 => 2,
            13 => 1,
            _ => 0,
        }];
        let min = face.min * SCALE;
        out.push(ExtractedGlyph {
            color: LinearRgba::WHITE,
            translation: face.center() * SCALE,
            rect,
        });
        let label = &content.count;
        let step = if hq && label.len() > 8 { 14. } else { 16. };
        let x = if hq {
            24.
        } else {
            100. - step * label.len() as f32 * 0.5
        };
        for (n, c) in label.bytes().enumerate() {
            if c != b' ' {
                letter(out, c, min + Vec2::new(x + n as f32 * step, 20.));
            }
        }
        if content.activity == "»" {
            // The tactical atlas uses one ASCII slot per mark. Reserve ':' for
            // the paired transport chevron instead of indexing its UTF-8 bytes.
            letter(out, b':', min + Vec2::new(size.x * SCALE - 18., 1.));
        } else if !hq && let Some(&mark) = content.activity.as_bytes().first() {
            letter(out, mark, min + Vec2::new(size.x * SCALE - 18., 1.));
        }
        if let Some((strength, organisation)) = content.bars.filter(|_| !hq) {
            for (f, y) in [(strength, 27.), (organisation, 31.)] {
                if f >= 1. {
                    continue;
                }
                let end = readiness_raster_endpoint(f, size.x) as f32 / 4. + 1.;
                solid(
                    out,
                    min,
                    Vec2::new(end, y),
                    Vec2::new(size.x - 4. - end, 2.),
                    Color::srgb_u8(TRACK[0], TRACK[1], TRACK[2]),
                );
            }
        }
        if accent.is_some() || hovered {
            let color = selection_outline(accent, hovered);
            for y in [0., size.y - 2.] {
                solid(out, min, Vec2::new(0., y), Vec2::new(size.x, 2.), color);
            }
            for x in [0., size.x - 2.] {
                solid(out, min, Vec2::new(x, 0.), Vec2::new(2., size.y), color);
            }
        }
    }
}

fn solid(out: &mut Vec<ExtractedGlyph>, origin: Vec2, offset: Vec2, size: Vec2, color: Color) {
    if size.min_element() <= 0. {
        return;
    }
    out.push(ExtractedGlyph {
        color: color.into(),
        translation: origin + (offset + size * 0.5) * SCALE,
        rect: Rect::from_corners(Vec2::splat(2.), Vec2::splat(2.) + size * SCALE),
    });
}

fn letter(out: &mut Vec<ExtractedGlyph>, c: u8, min: Vec2) {
    let rect = letter_rect(c);
    out.push(ExtractedGlyph {
        color: LinearRgba::WHITE,
        translation: min + rect.size() * 0.5,
        rect,
    });
}

fn letter_rect(c: u8) -> Rect {
    let offset = f32::from(c) * 16. + 210.;
    Rect::from_corners(Vec2::new(offset, 2.), Vec2::new(offset + 14., 22.))
}

fn make_atlas() -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SIZE.x,
            height: SIZE.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (SIZE.x * SIZE.y * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    // Untextured quads sample the white patch, including vertical borders.
    rectangle(&mut image, Vec2::ZERO, Vec2::new(51., 19.), [255; 4]);
    // Fixed small alphabet for military labels, stack counts and activity.
    let Some(data) = image.data.as_mut() else {
        return image;
    };
    for (letter, rows) in [
        (b'0', [14, 17, 19, 21, 25, 17, 14]),
        (b'1', [4, 12, 4, 4, 4, 4, 14]),
        (b'2', [14, 17, 1, 2, 4, 8, 31]),
        (b'3', [30, 1, 1, 14, 1, 1, 30]),
        (b'4', [2, 6, 10, 18, 31, 2, 2]),
        (b'5', [31, 16, 16, 30, 1, 1, 30]),
        (b'6', [14, 16, 16, 30, 17, 17, 14]),
        (b'7', [31, 1, 2, 4, 8, 8, 8]),
        (b'8', [14, 17, 17, 14, 17, 17, 14]),
        (b'9', [14, 17, 17, 15, 1, 1, 14]),
        (b'A', [14, 17, 17, 31, 17, 17, 17]),
        (b'B', [30, 17, 17, 30, 17, 17, 30]),
        (b'C', [14, 17, 16, 16, 16, 17, 14]),
        (b'D', [30, 17, 17, 17, 17, 17, 30]),
        (b'E', [31, 16, 16, 30, 16, 16, 31]),
        (b'G', [14, 17, 16, 23, 17, 17, 14]),
        (b'H', [17, 17, 17, 31, 17, 17, 17]),
        (b'I', [14, 4, 4, 4, 4, 4, 14]),
        (b'M', [17, 27, 21, 21, 17, 17, 17]),
        (b'O', [14, 17, 17, 17, 17, 17, 14]),
        (b'P', [30, 17, 17, 30, 16, 16, 16]),
        (b'Q', [14, 17, 17, 17, 21, 18, 13]),
        (b'R', [30, 17, 17, 30, 20, 18, 17]),
        (b'S', [15, 16, 16, 14, 1, 1, 30]),
        (b'V', [17, 17, 17, 17, 17, 10, 4]),
        (b'Y', [17, 17, 10, 4, 4, 4, 4]),
        (b'*', [0, 21, 14, 31, 14, 21, 0]),
        (b'>', [0, 8, 4, 2, 4, 8, 0]),
        (b':', [0, 20, 10, 5, 10, 20, 0]),
        (b'<', [0, 2, 4, 8, 4, 2, 0]),
        (b'!', [4, 4, 4, 4, 4, 0, 4]),
        (b'-', [0, 0, 0, 31, 0, 0, 0]),
    ] {
        let offset = letter_rect(letter).min.as_uvec2();
        for y in 0..20 {
            for x in 0..14 {
                if rows[(y * 7 / 20) as usize] & (16 >> (x * 5 / 14)) != 0 {
                    let i = ((offset.x + x + (offset.y + y) * SIZE.x) * 4) as usize;
                    data[i..i + 4].copy_from_slice(&INK_BYTES);
                }
            }
        }
    }
    image
}

fn paint_tile(image: &mut Image, key: &TemplateKey, origin: UVec2) {
    // Downsample the ordinary 4x artwork to the 2x shared atlas once per
    // distinct faction, symbol and grade. Bars and labels never add tiles.
    let mut source = template(key);
    if key.symbol != CounterSymbol::Headquarters {
        for (y, color) in METER_TOPS.into_iter().zip([STRENGTH, ORGANISATION]) {
            rectangle(
                &mut source,
                Vec2::new(3., y),
                Vec2::new(key.width as f32 - 5., y + METER_HEIGHT),
                color,
            );
        }
    }
    let (Some(src), Some(dst)) = (source.data.as_ref(), image.data.as_mut()) else {
        return;
    };
    let width = key.width * 2;
    let height = key.height * 2;
    let stride = source.width() * 4;
    for y in 0..height {
        for x in 0..width {
            let offset = ((origin.x + x + (origin.y + y) * SIZE.x) * 4) as usize;
            let pixel = &mut dst[offset..offset + 4];
            if x < 2 || y < 2 || x + 2 >= width || y + 2 >= height {
                pixel.copy_from_slice(&[20, 33, 43, 255]);
                continue;
            }
            let i = ((x - 2) * 8 + (y - 2) * 2 * stride) as usize;
            for (c, channel) in pixel.iter_mut().enumerate() {
                let j = i + c;
                let k = j + stride as usize;
                *channel = ((u16::from(src[j])
                    + u16::from(src[j + 4])
                    + u16::from(src[k])
                    + u16::from(src[k + 4]))
                    / 4) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_counter_atlas_reuses_art_across_pans_and_readiness_changes() {
        let mut batch = CounterBatch::default();
        batch.toggle(true);
        let mut images = Assets::default();
        let selection = UnitSelection::default();
        batch.begin(1, None, 1., 1., &selection, 0, &mut images);
        let mut content = CounterContent {
            echelon: Some("II"),
            symbol: CounterSymbol::Infantry,
            count: "1".to_string(),
            activity: "-",
            bars: Some((1., 1.)),
            ..default()
        };
        let face = Rect::from_center_size(Vec2::new(111.5, 60.), TACTICAL_SIZE);
        for _ in 0..8494 {
            batch.push(&mut images, &content, face, 8, None, false);
        }
        assert_eq!(batch.tiles.len(), 1);
        assert_eq!(images.len(), 1);
        assert_eq!(batch.layers[0].len(), 3 * 8494);
        assert_eq!(batch.layers[0][0].translation / SCALE, face.center());
        assert_eq!(batch.layers[0][0].rect.size() / SCALE, face.size());
        assert!(!batch.needs_update(1, None, 1., 1., &selection, 0));
        assert!(batch.needs_update(2, None, 1., 1., &selection, 0));
        assert!(batch.needs_update(1, None, 1., 1.25, &selection, 0));
        assert!(batch.needs_update(1, Some(2), 1., 1., &selection, 0));
        batch.uploaded = false;
        batch.begin(2, None, 1., 1., &selection, 0, &mut images);
        content.bars = Some((0.5, 0.2));
        batch.push(&mut images, &content, face, 14, Some(&None), false);
        assert_eq!(batch.uploaded_bytes(), 0);
        assert!(batch.layers[0].is_empty());
        assert_eq!(batch.layers[2].len(), 9);
        batch.toggle(false);
        assert!(batch.layers.iter().all(Vec::is_empty));
        assert!(batch.needs_update(2, None, 1., 1., &selection, 0));
    }
}
