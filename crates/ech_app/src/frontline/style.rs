//! Client-local frontage artwork. Every mark is laid over the committed
//! joined segment; the underlying chain remains the only hit geometry.
use super::*;
use crate::overview::{Overview, RepresentationLevel};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum FrontArtwork {
    #[default]
    Tactical,
    Formations,
    Macro,
}

impl FrontArtwork {
    pub(super) fn from_overview(overview: Option<&Overview>) -> Self {
        match overview.map(|view| view.level).unwrap_or_default() {
            RepresentationLevel::Tactical => Self::Tactical,
            RepresentationLevel::Formations => Self::Formations,
            RepresentationLevel::Macro => Self::Macro,
        }
    }

    pub(super) const fn face_width(self) -> f32 {
        match self {
            Self::Tactical => 0.12,
            Self::Formations => 0.17,
            Self::Macro => 0.24,
        }
    }

    pub(super) const fn casing_width(self) -> f32 {
        self.face_width() + 0.09
    }

    pub(super) const fn selection_width(self) -> f32 {
        self.casing_width() + 0.10
    }

    pub(super) fn sampled(
        self,
        segments: &[FrontLineWorldEdge],
    ) -> impl Iterator<Item = FrontLineWorldEdge> + '_ {
        segments.iter().step_by(self.cadence()).copied()
    }

    const fn cadence(self) -> usize {
        match self {
            Self::Tactical => 2,
            Self::Formations => 3,
            Self::Macro => 5,
        }
    }

    const fn mark_size(self) -> f32 {
        match self {
            Self::Tactical => 0.23,
            Self::Formations => 0.28,
            Self::Macro => 0.35,
        }
    }
}

/// A short perpendicular tick marks density on the friendly side. Outward
/// chevrons describe active offensive intent on its source component only.
/// Neither implies a movement direction for any individual unit.
pub(super) fn direction_marks(
    segments: &[FrontLineWorldEdge],
    artwork: FrontArtwork,
    offensive: bool,
) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for &edge in segments {
        let centre = edge.start.lerp(edge.end, 0.5);
        let tangent = (edge.end - edge.start).normalize_or_zero();
        if tangent == Vec2::ZERO {
            continue;
        }
        let width = artwork.face_width();
        let side = edge.friendly_direction * if offensive { -1.0 } else { 1.0 };
        let size = artwork.mark_size();
        let base = centre + side * (width * 0.25);
        let tip = base + side * size;
        if offensive {
            for sign in [-1.0, 1.0] {
                stroke(
                    edge,
                    base + tangent * (sign * size * 0.52),
                    tip,
                    0.065,
                    &mut data,
                );
            }
        } else {
            stroke(edge, base, tip, 0.075, &mut data);
            // The cap forms a small T on the rear of the frontage.
            stroke(
                edge,
                tip - tangent * (size * 0.36),
                tip + tangent * (size * 0.36),
                0.055,
                &mut data,
            );
        }
    }
    GeneratedGeometry::from_mesh_data(data)
}

/// Closed contacts get discrete diamonds. Detached open contacts get short
/// bars. The base line always remains continuous, including the closed seam.
pub(super) fn component_marks(
    segments: &[FrontLineWorldEdge],
    artwork: FrontArtwork,
    closed: bool,
) -> GeneratedGeometry {
    let mut data = MeshData::default();
    for &edge in segments {
        let tangent = (edge.end - edge.start).normalize_or_zero();
        if tangent == Vec2::ZERO {
            continue;
        }
        let side = edge.friendly_direction;
        let centre = edge.start.lerp(edge.end, 0.5);
        let size = artwork.mark_size() * 0.45;
        if closed {
            let corners = [
                centre + tangent * size,
                centre + side * size,
                centre - tangent * size,
                centre - side * size,
            ];
            for i in 0..corners.len() {
                stroke(
                    edge,
                    corners[i],
                    corners[(i + 1) % corners.len()],
                    0.055,
                    &mut data,
                );
            }
        } else {
            let along = tangent * size * 1.5;
            stroke(
                edge,
                centre - along,
                centre + along,
                artwork.face_width() * 0.55,
                &mut data,
            );
        }
    }
    GeneratedGeometry::from_mesh_data(data)
}

fn stroke(edge: FrontLineWorldEdge, start: Vec2, end: Vec2, width: f32, data: &mut MeshData) {
    let delta = edge.end - edge.start;
    let sample = |point: Vec2| {
        let t = ((point - edge.start).dot(delta) / delta.length_squared()).clamp(0.0, 1.0);
        edge.height + (edge.end_height - edge.height) * t + COVERAGE_RAIL_CLEARANCE + 0.014
    };
    append_sloped_segment(
        FrontLineWorldEdge {
            start,
            end,
            height: sample(start),
            end_height: sample(end),
            ..edge
        },
        width,
        data,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge() -> FrontLineWorldEdge {
        FrontLineWorldEdge {
            start: Vec2::ZERO,
            end: Vec2::X,
            friendly_direction: Vec2::Y,
            height: 0.2,
            end_height: 0.4,
        }
    }

    #[test]
    fn macro_artwork_uses_fewer_ticks_and_wider_face() {
        let edges = [edge(); 20];
        let close_edges = FrontArtwork::Tactical.sampled(&edges).collect::<Vec<_>>();
        let wide_edges = FrontArtwork::Macro.sampled(&edges).collect::<Vec<_>>();
        let GeneratedGeometry::NonEmpty(close) =
            direction_marks(&close_edges, FrontArtwork::Tactical, false)
        else {
            panic!("missing close ticks");
        };
        let GeneratedGeometry::NonEmpty(wide) =
            direction_marks(&wide_edges, FrontArtwork::Macro, false)
        else {
            panic!("missing wide ticks");
        };
        assert!(close.positions.len() > wide.positions.len());
        assert!(FrontArtwork::Macro.face_width() > FrontArtwork::Tactical.face_width());
    }

    #[test]
    fn defence_ticks_face_friendly_and_offensive_chevrons_face_outwards() {
        for offensive in [false, true] {
            let GeneratedGeometry::NonEmpty(data) =
                direction_marks(&[edge()], FrontArtwork::Tactical, offensive)
            else {
                panic!("missing direction mark");
            };
            assert!(data.positions.iter().all(|p| if offensive {
                p[2] <= 0.03
            } else {
                p[2] >= -0.03
            }));
            assert!(data.positions.iter().any(|p| if offensive {
                p[2] < -0.15
            } else {
                p[2] > 0.15
            }));
        }
    }

    #[test]
    fn closed_and_detached_contacts_have_distinct_marks() {
        let open = component_marks(&[edge()], FrontArtwork::Tactical, false);
        let closed = component_marks(&[edge()], FrontArtwork::Tactical, true);
        assert_ne!(open, closed);
        assert!(matches!(open, GeneratedGeometry::NonEmpty(_)));
        assert!(matches!(closed, GeneratedGeometry::NonEmpty(_)));
    }
}
