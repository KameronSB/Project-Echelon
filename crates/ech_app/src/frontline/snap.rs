//! Query a world-space boundary index with a small screen-space rectangle.
//! Camera, window and DPI changes affect projection only, never the graph.
use super::*;

const BIN: f32 = 6.0;

/// Measure the local scale at the cursor. The floor allows imprecise clicks
/// at overview zoom and the ceiling prevents snapping across distant fronts.
pub(super) fn drawing_radius(
    camera: &Camera,
    transform: &GlobalTransform,
    cursor: Vec2,
    tolerance: f32,
) -> f32 {
    let ground = |p| {
        let ray = camera.viewport_to_world(transform, p).ok()?;
        (ray.direction.y.abs() > 1e-4).then(|| ray.get_point(-ray.origin.y / ray.direction.y))
    };
    let projected = ground(cursor)
        .zip(ground(cursor + Vec2::X * 8.0))
        .map(|(a, b)| 8.0 * 3.0 / a.distance(b))
        .filter(|pixels| pixels.is_finite())
        .unwrap_or(tolerance);
    (tolerance + 0.34 * projected).clamp(13.0, 36.0)
}
type Bin = (i32, i32);

fn key(p: Vec2) -> Bin {
    ((p.x / BIN).floor() as i32, (p.y / BIN).floor() as i32)
}

#[derive(Default)]
pub(super) struct BoundaryBins {
    bins: BTreeMap<Bin, Vec<(FrontLineEdge, FrontLineWorldEdge)>>,
    low: f32,
    high: f32,
}

impl BoundaryBins {
    pub(super) fn build(state: &ech_sim::GameState, faction: FactionId) -> Self {
        let mut index = Self {
            low: f32::INFINITY,
            high: f32::NEG_INFINITY,
            ..default()
        };
        let boundary = state.territorial_boundary(faction);
        let Some(segments) = front_line_world_chain(state, boundary.edges()) else {
            return index;
        };
        for (&edge, segment) in boundary.edges().iter().zip(segments) {
            index.low = index
                .low
                .min(segment.height.min(segment.end_height) + PREVIEW_CLEARANCE);
            index.high = index
                .high
                .max(segment.height.max(segment.end_height) + PREVIEW_CLEARANCE);
            let bin = key((segment.start + segment.end) * 0.5);
            index.bins.entry(bin).or_default().push((edge, segment));
        }
        index
    }

    pub(super) fn nearest(
        &self,
        camera: &Camera,
        transform: &GlobalTransform,
        cursor: Vec2,
        radius: f32,
    ) -> Option<FrontLineEdge> {
        if self.bins.is_empty() || !cursor.is_finite() {
            return None;
        }
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = Vec2::splat(f32::NEG_INFINITY);
        for dx in [-radius, radius] {
            for dy in [-radius, radius] {
                let ray = camera
                    .viewport_to_world(transform, cursor + Vec2::new(dx, dy))
                    .ok()?;
                if ray.direction.y.abs() < 1e-4 {
                    return None;
                }
                for height in [self.low, self.high] {
                    let p = ray
                        .get_point((height - ray.origin.y) / ray.direction.y)
                        .xz();
                    if !p.is_finite() {
                        return None;
                    }
                    min = min.min(p);
                    max = max.max(p);
                }
            }
        }
        // One bin of padding includes the midpoint of any touching 3 km side.
        let (x0, z0) = key(min - Vec2::splat(BIN));
        let (x1, z1) = key(max + Vec2::splat(BIN));
        if x1.abs_diff(x0) > 64 || z1.abs_diff(z0) > 64 {
            return None;
        }
        let mut best: Option<(f32, FrontLineEdge)> = None;
        for x in x0..=x1 {
            for (_, bucket) in self.bins.range((x, z0)..=(x, z1)) {
                for &(edge, segment) in bucket {
                    let (a, b) = segment.world_segment(PREVIEW_CLEARANCE);
                    let (Ok(a), Ok(b)) = (
                        camera.world_to_viewport(transform, a),
                        camera.world_to_viewport(transform, b),
                    ) else {
                        continue;
                    };
                    let distance = point_segment_distance(cursor, a, b);
                    if distance <= radius && best.is_none_or(|old| (distance, edge) < old) {
                        best = Some((distance, edge));
                    }
                }
            }
        }
        best.map(|(_, e)| e)
    }
}

/// The same raised endpoints drive both handle rendering and picking.
pub(super) fn handles(line: &[FrontLineWorldEdge]) -> Option<[Vec3; 2]> {
    let a = line.first()?.world_segment(PREVIEW_CLEARANCE);
    let b = line.last()?.world_segment(PREVIEW_CLEARANCE);
    if line.len() == 1 {
        return Some([a.0, b.1]);
    }
    let follows = line.get(1)?.world_segment(PREVIEW_CLEARANCE);
    let precedes = line.get(line.len() - 2)?.world_segment(PREVIEW_CLEARANCE);
    Some([
        if a.0 == follows.0 || a.0 == follows.1 {
            a.1
        } else {
            a.0
        },
        if b.1 == precedes.0 || b.1 == precedes.1 {
            b.0
        } else {
            b.1
        },
    ])
}

pub(super) fn handle_at(
    state: &ech_sim::GameState,
    preview: &[FrontLineEdge],
    camera: &Camera,
    global: &GlobalTransform,
    cursor: Vec2,
    radius: f32,
) -> Option<DraftAction> {
    let line = front_line_world_chain(state, preview)?;
    handles(&line)?
        .into_iter()
        .zip([DraftAction::Start, DraftAction::End])
        .filter_map(|(p, action)| {
            Some((
                camera.world_to_viewport(global, p).ok()?.distance(cursor),
                action,
            ))
        })
        .filter(|(d, _)| *d <= radius)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, action)| action)
}
