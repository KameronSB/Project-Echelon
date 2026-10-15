//! Physical-pixel geometry shared by retained input and visibility probes.

use bevy::{prelude::*, ui::CalculatedClip, ui_render::clipping::clip_polygon};

pub(crate) fn contains_point(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>,
    point: Vec2,
) -> bool {
    computed.contains_point(*transform, point) && clip.is_none_or(|clip| clip.contains_point(point))
}

/// Bounds of the positive-area intersection with every inherited clip.
/// All geometry remains in physical pixels until a caller converts display units.
pub(crate) fn visible_bounds(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>,
) -> Option<Rect> {
    let vertices = corners(computed, transform)?.map(|point| (point, ()));
    // Reuse the renderer's transformed clip-stack intersection, including
    // unbounded overflow axes and FullyClipped, instead of pairwise AABB tests.
    let polygon = clip_polygon(clip, &vertices, |(), (), _| ());
    let &(origin, ()) = polygon.first()?;
    let twice_area = polygon
        .iter()
        .zip(polygon.iter().skip(1))
        .map(|((a, ()), (b, ()))| (*a - origin).perp_dot(*b - origin))
        .sum::<f32>()
        .abs();
    if !twice_area.is_finite() || twice_area <= 0.0 {
        return None;
    }
    let (min, max) = polygon
        .iter()
        .fold((origin, origin), |(min, max), (point, ())| {
            (min.min(*point), max.max(*point))
        });
    (min.is_finite() && max.is_finite()).then_some(Rect { min, max })
}

/// Full-corner visibility proof for capture probes. The inherited-clip tolerance
/// retains their existing half-physical-pixel allowance at boundary edges.
pub(crate) fn fully_visible(
    computed: &ComputedNode,
    transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>,
    viewport: Vec2,
) -> bool {
    let Some(corners) = corners(computed, transform) else {
        return false;
    };
    if !viewport.is_finite() || viewport.min_element() <= 0.0 {
        return false;
    }
    corners.into_iter().all(|point| {
        point.cmpge(Vec2::ZERO).all()
            && point.cmple(viewport).all()
            && clip.is_none_or(|clip| contains_with_probe_tolerance(clip, point))
    })
}

fn corners(computed: &ComputedNode, transform: &UiGlobalTransform) -> Option<[Vec2; 4]> {
    let size = computed.size();
    if !size.is_finite() || size.min_element() <= 0.0 {
        return None;
    }
    let affine = transform.affine();
    let determinant = affine.matrix2.determinant();
    if !determinant.is_finite() || determinant == 0.0 {
        return None;
    }
    let half = size * 0.5;
    let corners = [
        -half,
        Vec2::new(half.x, -half.y),
        half,
        Vec2::new(-half.x, half.y),
    ]
    .map(|point| affine.transform_point2(point));
    corners
        .iter()
        .all(|point| point.is_finite())
        .then_some(corners)
}

fn contains_with_probe_tolerance(clip: &CalculatedClip, point: Vec2) -> bool {
    let Some(rects) = clip.rects() else {
        return false;
    };
    rects.iter().all(|region| {
        let affine = region.world_to_clip_local;
        let local = affine.transform_point2(point);
        // Each local axis is a transformed world-space half-plane normal.
        // Its length converts the physical tolerance without scaling it twice.
        let normals = affine.matrix2.transpose();
        let allowance = Vec2::new(normals.x_axis.length(), normals.y_axis.length()) * 0.5;
        local.is_finite()
            && allowance.is_finite()
            && local.cmpge(region.rect.min - allowance).all()
            && local.cmple(region.rect.max + allowance).all()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Affine2;

    fn node(size: Vec2) -> ComputedNode {
        ComputedNode { size, ..default() }
    }

    fn clip(rect: Rect, transform: &UiGlobalTransform) -> CalculatedClip {
        CalculatedClip::default().with_rect(rect, transform)
    }

    #[test]
    fn transformed_clip_hits_use_physical_coordinates_once() {
        let computed = node(Vec2::splat(80.0));
        let transform = UiGlobalTransform::from(Affine2::from_scale_angle_translation(
            Vec2::new(2.0, 3.0),
            0.6,
            Vec2::new(200.0, 150.0),
        ));
        let clip = clip(
            Rect::from_center_size(Vec2::ZERO, Vec2::splat(20.0)),
            &transform,
        );
        assert!(contains_point(
            &computed,
            &transform,
            Some(&clip),
            transform.transform_point2(Vec2::splat(5.0))
        ));
        assert!(!contains_point(
            &computed,
            &transform,
            Some(&clip),
            transform.transform_point2(Vec2::new(20.0, 0.0))
        ));
        assert!(visible_bounds(&computed, &transform, Some(&clip)).is_some());
    }

    #[test]
    fn disjoint_ancestor_clips_have_no_joint_visible_area() {
        let computed = node(Vec2::splat(100.0));
        let transform = UiGlobalTransform::default();
        let left = Rect::from_corners(Vec2::new(-50.0, -50.0), Vec2::new(-10.0, 50.0));
        let right = Rect::from_corners(Vec2::new(10.0, -50.0), Vec2::new(50.0, 50.0));
        let first = clip(left, &transform);
        let second = clip(right, &transform);
        assert!(visible_bounds(&computed, &transform, Some(&first)).is_some());
        assert!(visible_bounds(&computed, &transform, Some(&second)).is_some());
        let both = first.with_rect(right, &transform);
        assert!(visible_bounds(&computed, &transform, Some(&both)).is_none());
    }

    #[test]
    fn thin_rotated_intersection_is_visible_without_containing_node_corners() {
        let computed = node(Vec2::splat(100.0));
        let transform = UiGlobalTransform::default();
        let parent = UiGlobalTransform::from_rotation(Rot2::radians(0.4));
        let clip = clip(
            Rect::from_center_size(Vec2::ZERO, Vec2::new(2.0, 200.0)),
            &parent,
        );
        assert!(
            corners(&computed, &transform)
                .unwrap()
                .iter()
                .all(|point| !clip.contains_point(*point))
        );
        let bounds = visible_bounds(&computed, &transform, Some(&clip)).unwrap();
        assert!(bounds.width() > 0.0 && bounds.height() > 0.0);
        assert!(contains_point(
            &computed,
            &transform,
            Some(&clip),
            Vec2::ZERO
        ));
    }

    #[test]
    fn fully_clipped_and_degenerate_geometry_fail_visibility_proofs() {
        let computed = node(Vec2::splat(100.0));
        let transform = UiGlobalTransform::from_xy(100.0, 100.0);
        let fully = CalculatedClip::FullyClipped;
        assert!(!contains_point(
            &computed,
            &transform,
            Some(&fully),
            Vec2::splat(100.0)
        ));
        assert!(visible_bounds(&computed, &transform, Some(&fully)).is_none());
        assert!(!fully_visible(
            &computed,
            &transform,
            Some(&fully),
            Vec2::splat(500.0)
        ));
        assert!(
            visible_bounds(
                &computed,
                &UiGlobalTransform::from_scale(Vec2::new(0.0, 1.0)),
                None
            )
            .is_none()
        );
        let line = clip(
            Rect::from_corners(Vec2::new(100.0, 0.0), Vec2::new(100.0, 200.0)),
            &UiGlobalTransform::default(),
        );
        assert!(visible_bounds(&computed, &transform, Some(&line)).is_none());
    }

    #[test]
    fn full_probe_visibility_checks_all_four_rotated_corners() {
        let computed = node(Vec2::splat(20.0));
        let transform = UiGlobalTransform::from(Affine2::from_scale_angle_translation(
            Vec2::ONE,
            std::f32::consts::FRAC_PI_4,
            Vec2::new(10.0, 100.0),
        ));
        assert!(!fully_visible(
            &computed,
            &transform,
            None,
            Vec2::splat(500.0)
        ));
        assert!(visible_bounds(&computed, &transform, None).unwrap().min.x < 0.0);
    }

    #[test]
    fn probe_tolerance_stays_half_a_physical_pixel_under_scale_and_rotation() {
        let computed = node(Vec2::splat(20.0));
        let transform = UiGlobalTransform::from(Affine2::from_scale_angle_translation(
            Vec2::splat(2.0),
            0.6,
            Vec2::splat(100.0),
        ));
        let within = clip(
            Rect::from_corners(Vec2::splat(-10.0), Vec2::new(9.76, 10.0)),
            &transform,
        );
        let outside = clip(
            Rect::from_corners(Vec2::splat(-10.0), Vec2::new(9.7, 10.0)),
            &transform,
        );
        assert!(fully_visible(
            &computed,
            &transform,
            Some(&within),
            Vec2::splat(500.0)
        ));
        assert!(!fully_visible(
            &computed,
            &transform,
            Some(&outside),
            Vec2::splat(500.0)
        ));
    }
}
