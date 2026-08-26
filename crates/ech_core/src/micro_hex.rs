use std::iter::FusedIterator;

use hexx::Hex;
use serde::{Deserialize, Serialize};

const RING_STARTS: [(i64, i64); 6] = [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)];
const RING_STEPS: [(i64, i64); 6] = [(-1, 1), (-1, 0), (0, -1), (1, -1), (1, 0), (0, 1)];

/// Axial coordinates for a Project Echelon micro hex.
///
/// Micro hexes have a real-world side length of 3 km. This type represents only
/// their discrete grid position; world-space conversion belongs to presentation
/// code.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct MicroHexCoord {
    q: i32,
    r: i32,
}

impl MicroHexCoord {
    /// Creates an axial coordinate from its `q` and `r` components.
    #[must_use]
    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    /// Returns the axial `q` component.
    #[must_use]
    pub const fn q(self) -> i32 {
        self.q
    }

    /// Returns the axial `r` component.
    #[must_use]
    pub const fn r(self) -> i32 {
        self.r
    }

    /// Returns all six adjacent coordinates when every result is representable.
    ///
    /// The stable order is defined by axial `(q, r)` deltas:
    /// `(1, 0)`, `(0, 1)`, `(-1, 1)`, `(-1, 0)`, `(0, -1)`,
    /// `(1, -1)`. No partial array is returned at an `i32` boundary.
    #[must_use]
    pub fn checked_neighbours(self) -> Option<[Self; 6]> {
        Some([
            self.checked_offset(1, 0)?,
            self.checked_offset(0, 1)?,
            self.checked_offset(-1, 1)?,
            self.checked_offset(-1, 0)?,
            self.checked_offset(0, -1)?,
            self.checked_offset(1, -1)?,
        ])
    }

    /// Returns the exact hex-grid distance to `other` in cell steps.
    ///
    /// The `u64` result covers the full pairwise `i32` axial-coordinate domain.
    #[must_use]
    pub fn distance_to(self, other: Self) -> u64 {
        let q_delta = i64::from(self.q) - i64::from(other.q);
        let r_delta = i64::from(self.r) - i64::from(other.r);
        let s_delta = -q_delta - r_delta;

        q_delta
            .unsigned_abs()
            .max(r_delta.unsigned_abs())
            .max(s_delta.unsigned_abs())
    }

    /// Iterates over the complete ring exactly `radius` cells away, when valid.
    ///
    /// Returns `None` unless every coordinate and the exact iterator length fit
    /// the platform's representable domains. Radius zero yields this coordinate
    /// once. A positive ring starts at relative `(radius, 0)` and follows the
    /// same counter-clockwise order as [`Self::checked_neighbours`].
    pub fn checked_ring(self, radius: u32) -> Option<impl ExactSizeIterator<Item = Self>> {
        self.checked_complete_radius(radius)?;
        let length = checked_ring_length(radius)?;
        Some(RingIter::new(self, radius, length))
    }

    /// Iterates over the complete radius around this coordinate, when valid.
    ///
    /// Returns `None` unless every coordinate and the exact iterator length fit
    /// the platform's representable domains. Results are ordered by relative
    /// `q` ascending and then relative `r` ascending.
    pub fn checked_within_radius(self, radius: u32) -> Option<impl ExactSizeIterator<Item = Self>> {
        self.checked_complete_radius(radius)?;
        let length = checked_radius_length(radius)?;
        Some(RadiusIter::new(self, radius, length))
    }

    /// Iterates over an exact straight hex-grid line to `other`.
    ///
    /// Both endpoints are included. Interpolation uses `i128` cube-coordinate
    /// rationals, scalar ties-to-even rounding, and deterministic `Q`, then `R`,
    /// then `S` correction priority. No floating-point arithmetic is used.
    pub fn line_to(self, other: Self) -> impl Iterator<Item = Self> {
        LineIter::new(self, other)
    }

    /// Converts this project-owned coordinate to the underlying `hexx` type.
    #[must_use]
    pub const fn to_hexx(self) -> Hex {
        Hex::new(self.q, self.r)
    }

    /// Converts an underlying `hexx` coordinate into the project-owned type.
    #[must_use]
    pub const fn from_hexx(coord: Hex) -> Self {
        Self::new(coord.x, coord.y)
    }

    fn checked_offset(self, q_delta: i64, r_delta: i64) -> Option<Self> {
        Some(Self::new(
            i32::try_from(i64::from(self.q) + q_delta).ok()?,
            i32::try_from(i64::from(self.r) + r_delta).ok()?,
        ))
    }

    fn checked_complete_radius(self, radius: u32) -> Option<()> {
        let radius = i64::from(radius);
        self.checked_offset(-radius, -radius)?;
        self.checked_offset(radius, radius)?;
        Some(())
    }
}

impl From<Hex> for MicroHexCoord {
    fn from(value: Hex) -> Self {
        Self::from_hexx(value)
    }
}

impl From<MicroHexCoord> for Hex {
    fn from(value: MicroHexCoord) -> Self {
        value.to_hexx()
    }
}

fn checked_ring_length(radius: u32) -> Option<usize> {
    let length = if radius == 0 {
        1_u64
    } else {
        u64::from(radius).checked_mul(6)?
    };
    usize::try_from(length).ok()
}

fn checked_radius_length(radius: u32) -> Option<usize> {
    let radius = u128::from(radius);
    let length = 3_u128
        .checked_mul(radius)?
        .checked_mul(radius.checked_add(1)?)?
        .checked_add(1)?;
    usize::try_from(length).ok()
}

#[derive(Clone, Debug)]
struct RingIter {
    center: MicroHexCoord,
    radius: u32,
    next_index: u64,
    length: u64,
}

impl RingIter {
    fn new(center: MicroHexCoord, radius: u32, length: usize) -> Self {
        Self {
            center,
            radius,
            next_index: 0,
            length: u64::try_from(length).unwrap_or(u64::MAX),
        }
    }
}

impl Iterator for RingIter {
    type Item = MicroHexCoord;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next_index >= self.length {
            return None;
        }

        if self.radius == 0 {
            self.next_index = self.length;
            return Some(self.center);
        }

        let radius = u64::from(self.radius);
        let side = usize::try_from(self.next_index / radius).ok()?;
        let side_offset = i64::try_from(self.next_index % radius).ok()?;
        let radius = i64::from(self.radius);
        let (Some(&(start_q, start_r)), Some(&(step_q, step_r))) =
            (RING_STARTS.get(side), RING_STEPS.get(side))
        else {
            self.next_index = self.length;
            return None;
        };
        let relative_q = start_q * radius + step_q * side_offset;
        let relative_r = start_r * radius + step_r * side_offset;
        self.next_index += 1;

        match self.center.checked_offset(relative_q, relative_r) {
            Some(coord) => Some(coord),
            None => {
                self.next_index = self.length;
                None
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = usize::try_from(self.length - self.next_index).unwrap_or(usize::MAX);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for RingIter {}
impl FusedIterator for RingIter {}

#[derive(Clone, Debug)]
struct RadiusIter {
    center: MicroHexCoord,
    radius: i64,
    relative_q: i64,
    relative_r: i64,
    remaining: usize,
}

impl RadiusIter {
    fn new(center: MicroHexCoord, radius: u32, length: usize) -> Self {
        let radius = i64::from(radius);
        let relative_q = -radius;
        let relative_r = (-radius).max(-relative_q - radius);
        Self {
            center,
            radius,
            relative_q,
            relative_r,
            remaining: length,
        }
    }
}

impl Iterator for RadiusIter {
    type Item = MicroHexCoord;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }

        let coord = match self.center.checked_offset(self.relative_q, self.relative_r) {
            Some(coord) => coord,
            None => {
                self.remaining = 0;
                return None;
            }
        };
        self.remaining -= 1;

        let maximum_r = self.radius.min(-self.relative_q + self.radius);
        if self.relative_r < maximum_r {
            self.relative_r += 1;
        } else {
            self.relative_q += 1;
            self.relative_r = (-self.radius).max(-self.relative_q - self.radius);
        }

        Some(coord)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for RadiusIter {}
impl FusedIterator for RadiusIter {}

#[derive(Clone, Debug)]
struct LineIter {
    start: [i128; 3],
    end: [i128; 3],
    distance: u64,
    next_step: u64,
}

impl LineIter {
    fn new(start: MicroHexCoord, end: MicroHexCoord) -> Self {
        Self {
            start: cube_components(start),
            end: cube_components(end),
            distance: start.distance_to(end),
            next_step: 0,
        }
    }
}

impl Iterator for LineIter {
    type Item = MicroHexCoord;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next_step > self.distance {
            return None;
        }

        if self.distance == 0 {
            self.next_step = 1;
            return Some(MicroHexCoord::new(
                narrow_interpolated_component(self.start[0]),
                narrow_interpolated_component(self.start[1]),
            ));
        }

        let denominator = i128::from(self.distance);
        let step = i128::from(self.next_step);
        let inverse_step = denominator - step;
        let numerators = [
            inverse_step * self.start[0] + step * self.end[0],
            inverse_step * self.start[1] + step * self.end[1],
            inverse_step * self.start[2] + step * self.end[2],
        ];
        let [q, r, _] = round_cube_rationals(numerators, denominator);

        self.next_step += 1;
        Some(MicroHexCoord::new(
            narrow_interpolated_component(q),
            narrow_interpolated_component(r),
        ))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.next_step > self.distance {
            return (0, Some(0));
        }
        let remaining = self.distance - self.next_step + 1;
        match usize::try_from(remaining) {
            Ok(remaining) => (remaining, Some(remaining)),
            Err(_) => (usize::MAX, None),
        }
    }
}

impl FusedIterator for LineIter {}

fn cube_components(coord: MicroHexCoord) -> [i128; 3] {
    let q = i128::from(coord.q);
    let r = i128::from(coord.r);
    [q, r, -q - r]
}

fn round_ratio_to_even(numerator: i128, denominator: i128) -> i128 {
    let base = numerator.div_euclid(denominator);
    let remainder = numerator.rem_euclid(denominator);
    match (remainder * 2).cmp(&denominator) {
        std::cmp::Ordering::Less => base,
        std::cmp::Ordering::Greater => base + 1,
        std::cmp::Ordering::Equal if base.rem_euclid(2) == 0 => base,
        std::cmp::Ordering::Equal => base + 1,
    }
}

fn round_cube_rationals(numerators: [i128; 3], denominator: i128) -> [i128; 3] {
    let [q_numerator, r_numerator, s_numerator] = numerators;
    let mut q = round_ratio_to_even(q_numerator, denominator);
    let mut r = round_ratio_to_even(r_numerator, denominator);
    let mut s = round_ratio_to_even(s_numerator, denominator);

    if q + r + s != 0 {
        let q_residual = (q * denominator - q_numerator).abs();
        let r_residual = (r * denominator - r_numerator).abs();
        let s_residual = (s * denominator - s_numerator).abs();

        if q_residual >= r_residual && q_residual >= s_residual {
            q = -r - s;
        } else if r_residual >= s_residual {
            r = -q - s;
        } else {
            s = -q - r;
        }
    }

    [q, r, s]
}

fn narrow_interpolated_component(component: i128) -> i32 {
    // Rounded convex interpolation between two i32 axial components remains
    // within that closed i32 interval. Clamping keeps this invariant panic-free.
    component.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use hexx::Hex;

    use super::{MicroHexCoord, round_cube_rationals, round_ratio_to_even};

    #[test]
    fn has_six_unique_neighbours_in_stable_order() {
        let center = MicroHexCoord::new(-3, 5);
        let neighbours = center.checked_neighbours().unwrap();

        assert_eq!(
            neighbours,
            [
                MicroHexCoord::new(-2, 5),
                MicroHexCoord::new(-3, 6),
                MicroHexCoord::new(-4, 6),
                MicroHexCoord::new(-4, 5),
                MicroHexCoord::new(-3, 4),
                MicroHexCoord::new(-2, 4),
            ]
        );
        assert_eq!(neighbours.into_iter().collect::<HashSet<_>>().len(), 6);
    }

    #[test]
    fn checked_neighbours_reject_incomplete_results() {
        assert!(
            MicroHexCoord::new(i32::MAX, 0)
                .checked_neighbours()
                .is_none()
        );
        assert!(
            MicroHexCoord::new(0, i32::MIN)
                .checked_neighbours()
                .is_none()
        );
        assert!(
            MicroHexCoord::new(i32::MAX - 1, 0)
                .checked_neighbours()
                .is_some()
        );
    }

    #[test]
    fn distance_is_symmetric_and_covers_the_full_domain() {
        let first = MicroHexCoord::new(i32::MIN, i32::MIN);
        let second = MicroHexCoord::new(i32::MAX, i32::MAX);

        assert_eq!(first.distance_to(second), 8_589_934_590);
        assert_eq!(first.distance_to(second), second.distance_to(first));
    }

    #[test]
    fn distance_to_self_is_zero() {
        let coord = MicroHexCoord::new(-12, -8);
        assert_eq!(coord.distance_to(coord), 0);
    }

    #[test]
    fn rings_have_expected_sizes_and_order() {
        let center = MicroHexCoord::new(0, 0);

        assert_eq!(center.checked_ring(1).unwrap().len(), 6);
        assert_eq!(center.checked_ring(2).unwrap().len(), 12);
        assert_eq!(center.checked_ring(4).unwrap().len(), 24);
        assert_eq!(
            center.checked_ring(1).unwrap().collect::<Vec<_>>(),
            center.checked_neighbours().unwrap()
        );
        assert_eq!(
            center.checked_ring(2).unwrap().collect::<Vec<_>>(),
            [
                (2, 0),
                (1, 1),
                (0, 2),
                (-1, 2),
                (-2, 2),
                (-2, 1),
                (-2, 0),
                (-1, -1),
                (0, -2),
                (1, -2),
                (2, -2),
                (2, -1),
            ]
            .map(|(q, r)| MicroHexCoord::new(q, r))
        );
    }

    #[test]
    fn radius_four_contains_sixty_one_cells_in_stable_order() {
        let cells = MicroHexCoord::new(0, 0)
            .checked_within_radius(4)
            .unwrap()
            .collect::<Vec<_>>();
        let pairs = cells
            .iter()
            .map(|coord| (coord.q(), coord.r()))
            .collect::<Vec<_>>();

        assert_eq!(cells.len(), 61);
        assert!(pairs.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(pairs.first(), Some(&(-4, 0)));
        assert_eq!(pairs.last(), Some(&(4, 0)));
    }

    #[test]
    fn zero_radius_contains_only_the_center_even_at_extremes() {
        let center = MicroHexCoord::new(i32::MIN, i32::MAX);

        assert_eq!(
            center.checked_ring(0).unwrap().collect::<Vec<_>>(),
            vec![center]
        );
        assert_eq!(
            center.checked_within_radius(0).unwrap().collect::<Vec<_>>(),
            vec![center]
        );
    }

    #[test]
    fn checked_radius_operations_reject_incomplete_or_oversized_results() {
        let edge = MicroHexCoord::new(i32::MAX, 0);
        assert!(edge.checked_ring(1).is_none());
        assert!(edge.checked_within_radius(1).is_none());

        let origin = MicroHexCoord::new(0, 0);
        assert!(origin.checked_ring(u32::MAX).is_none());
        assert!(origin.checked_within_radius(u32::MAX).is_none());
    }

    #[test]
    fn supports_negative_axial_coordinates() {
        let center = MicroHexCoord::new(-8, -5);
        let other = MicroHexCoord::new(-3, -9);

        assert_eq!(center.q(), -8);
        assert_eq!(center.r(), -5);
        assert_eq!(center.distance_to(other), 5);
        assert!(
            center
                .checked_ring(2)
                .unwrap()
                .all(|coord| center.distance_to(coord) == 2)
        );
    }

    #[test]
    fn line_includes_endpoints_and_has_adjacent_steps() {
        let start = MicroHexCoord::new(-5, 2);
        let end = MicroHexCoord::new(4, -7);
        let line = start.line_to(end).collect::<Vec<_>>();

        assert_eq!(line.first(), Some(&start));
        assert_eq!(line.last(), Some(&end));
        assert_eq!(line.len() as u64, start.distance_to(end) + 1);
        assert!(
            line.windows(2)
                .all(|pair| pair[0].distance_to(pair[1]) == 1)
        );
    }

    #[test]
    fn bounded_lines_are_reversible_complete_and_contiguous() {
        for start_q in -3..=3 {
            for start_r in -3..=3 {
                for end_q in -3..=3 {
                    for end_r in -3..=3 {
                        let start = MicroHexCoord::new(start_q, start_r);
                        let end = MicroHexCoord::new(end_q, end_r);
                        let line = start.line_to(end).collect::<Vec<_>>();
                        let reverse = end.line_to(start).collect::<Vec<_>>();

                        assert_eq!(line.first(), Some(&start));
                        assert_eq!(line.last(), Some(&end));
                        assert_eq!(line.len() as u64, start.distance_to(end) + 1);
                        assert_eq!(reverse, line.iter().rev().copied().collect::<Vec<_>>());
                        assert!(
                            line.windows(2)
                                .all(|pair| pair[0].distance_to(pair[1]) == 1)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn line_rounding_is_exact_reversible_and_negation_symmetric() {
        let start = MicroHexCoord::new(0, 0);
        let end = MicroHexCoord::new(2, -1);
        let line = start.line_to(end).collect::<Vec<_>>();
        let reverse = end.line_to(start).collect::<Vec<_>>();
        let negative = start.line_to(MicroHexCoord::new(-2, 1)).collect::<Vec<_>>();

        assert_eq!(line, vec![start, MicroHexCoord::new(1, -1), end]);
        assert_eq!(reverse, line.iter().rev().copied().collect::<Vec<_>>());
        assert_eq!(
            negative,
            line.iter()
                .map(|coord| MicroHexCoord::new(-coord.q(), -coord.r()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn line_rounding_uses_ties_to_even_and_stable_cube_priority() {
        assert_eq!(round_ratio_to_even(1, 2), 0);
        assert_eq!(round_ratio_to_even(3, 2), 2);
        assert_eq!(round_ratio_to_even(-1, 2), 0);
        assert_eq!(round_ratio_to_even(-3, 2), -2);

        assert_eq!(round_cube_rationals([1, 1, -2], 2), [1, 0, -1]);
        assert_eq!(round_cube_rationals([-2, 1, 1], 2), [-1, 1, 0]);
        assert_eq!(round_cube_rationals([3, -7, 4], 10), [0, -1, 1]);
        assert_eq!(round_cube_rationals([-1, -1, 2], 2), [-1, 0, 1]);
    }

    #[test]
    fn line_preserves_values_beyond_f32_integer_precision() {
        for (start, end) in [
            (
                MicroHexCoord::new(16_777_216, -4),
                MicroHexCoord::new(16_777_217, -4),
            ),
            (
                MicroHexCoord::new(-16_777_216, 4),
                MicroHexCoord::new(-16_777_217, 4),
            ),
            (
                MicroHexCoord::new(i32::MAX - 1, i32::MIN + 1),
                MicroHexCoord::new(i32::MAX, i32::MIN),
            ),
        ] {
            assert_eq!(start.line_to(end).collect::<Vec<_>>(), vec![start, end]);
            assert_eq!(end.line_to(start).collect::<Vec<_>>(), vec![end, start]);
        }
    }

    #[test]
    fn converts_to_and_from_hexx() {
        let coord = MicroHexCoord::new(-11, 6);
        let hexx_coord = coord.to_hexx();

        assert_eq!((hexx_coord.x, hexx_coord.y), (-11, 6));
        assert_eq!(MicroHexCoord::from_hexx(hexx_coord), coord);
        assert_eq!(MicroHexCoord::from(Hex::from(coord)), coord);
    }

    #[test]
    fn serialisation_round_trip() {
        let coord = MicroHexCoord::new(-14, 9);
        let encoded = serde_json::to_string(&coord).unwrap();
        let decoded: MicroHexCoord = serde_json::from_str(&encoded).unwrap();

        assert_eq!(decoded, coord);
    }
}
