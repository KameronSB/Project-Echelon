use serde::{Deserialize, Serialize};

use crate::micro_hex::MicroHexCoord;

const LATTICE_INDEX: i64 = 61;
const ROUND_UP_THRESHOLD: i64 = 31;

/// Axial coordinates for a logical macro hex containing 61 micro hexes.
///
/// Macro `(0, 0)` is centred on micro `(0, 0)`. The two macro basis vectors
/// have micro offsets `(9, -4)` and `(4, 5)`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct MacroHexCoord {
    q: i32,
    r: i32,
}

impl MacroHexCoord {
    /// Radius of a macro hex's owned micro-hex region.
    pub const MICRO_RADIUS: u32 = 4;

    /// Number of micro hexes owned by a complete macro hex.
    pub const MICRO_HEX_COUNT: usize = 61;

    /// Creates a logical macro-hex coordinate from its axial components.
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

    /// Returns this macro hex's micro centre when it is representable.
    #[must_use]
    pub fn checked_micro_center(self) -> Option<MicroHexCoord> {
        let (q, r) = self.micro_center_components();
        Some(MicroHexCoord::new(
            i32::try_from(q).ok()?,
            i32::try_from(r).ok()?,
        ))
    }

    /// Returns all 61 owned micro hexes when the full region is representable.
    ///
    /// The stable order is relative `q` ascending, then relative `r` ascending.
    #[must_use]
    pub fn checked_micro_hexes(self) -> Option<impl ExactSizeIterator<Item = MicroHexCoord>> {
        let center = self.checked_micro_center()?;
        let center_q = i64::from(center.q());
        let center_r = i64::from(center.r());
        let mut cells = center
            .checked_within_radius(Self::MICRO_RADIUS)?
            .collect::<Vec<_>>();
        cells.sort_unstable_by_key(|coord| {
            (
                i64::from(coord.q()) - center_q,
                i64::from(coord.r()) - center_r,
            )
        });

        Some(cells.into_iter())
    }

    fn micro_center_components(self) -> (i64, i64) {
        let q = i64::from(self.q);
        let r = i64::from(self.r);
        (9 * q + 4 * r, -4 * q + 5 * r)
    }
}

impl MicroHexCoord {
    /// Returns the unique macro hex that owns this micro hex.
    ///
    /// Ownership uses exact integer cube-coordinate rounding, including for
    /// negative coordinates. Equal correction errors use deterministic priority
    /// `U`, then `V`, then `W`. No floating-point arithmetic is used.
    #[must_use]
    pub fn macro_parent(self) -> MacroHexCoord {
        let (u_numerator, v_numerator, w_numerator) = macro_cube_numerators(self);
        let (u, v, _) = round_macro_cube(u_numerator, v_numerator, w_numerator);

        MacroHexCoord::new(narrow_parent_component(u), narrow_parent_component(v))
    }
}

fn macro_cube_numerators(coord: MicroHexCoord) -> (i64, i64, i64) {
    let q = i64::from(coord.q());
    let r = i64::from(coord.r());
    (5 * q - 4 * r, 4 * q + 9 * r, -9 * q - 5 * r)
}

fn round_macro_cube(u_numerator: i64, v_numerator: i64, w_numerator: i64) -> (i64, i64, i64) {
    let mut u = round_ratio(u_numerator);
    let mut v = round_ratio(v_numerator);
    let mut w = round_ratio(w_numerator);

    if u + v + w != 0 {
        let u_error = (u * LATTICE_INDEX - u_numerator).abs();
        let v_error = (v * LATTICE_INDEX - v_numerator).abs();
        let w_error = (w * LATTICE_INDEX - w_numerator).abs();

        if u_error >= v_error && u_error >= w_error {
            u = -v - w;
        } else if v_error >= w_error {
            v = -u - w;
        } else {
            w = -u - v;
        }
    }

    (u, v, w)
}

fn round_ratio(numerator: i64) -> i64 {
    let base = numerator.div_euclid(LATTICE_INDEX);
    let remainder = numerator.rem_euclid(LATTICE_INDEX);
    base + i64::from(remainder >= ROUND_UP_THRESHOLD)
}

fn narrow_parent_component(component: i64) -> i32 {
    // i32 inputs produce rounded components below 493 million; correction can
    // replace one with a sum below 986 million, so this always fits in i32.
    i32::try_from(component).expect("a parent component derived from i32 inputs fits in i32")
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{LATTICE_INDEX, MacroHexCoord, macro_cube_numerators, round_macro_cube};
    use crate::MicroHexCoord;

    #[test]
    fn lattice_uses_the_approved_basis_and_scale() {
        let origin = MicroHexCoord::new(0, 0);

        assert_eq!(
            MacroHexCoord::new(1, 0).checked_micro_center(),
            Some(MicroHexCoord::new(9, -4))
        );
        assert_eq!(
            MacroHexCoord::new(0, 1).checked_micro_center(),
            Some(MicroHexCoord::new(4, 5))
        );
        assert_eq!(9 * 5 - 4 * -4, MacroHexCoord::MICRO_HEX_COUNT as i32);

        for neighbour in [
            MacroHexCoord::new(1, 0),
            MacroHexCoord::new(0, 1),
            MacroHexCoord::new(-1, 1),
            MacroHexCoord::new(-1, 0),
            MacroHexCoord::new(0, -1),
            MacroHexCoord::new(1, -1),
        ] {
            assert_eq!(
                origin.distance_to(neighbour.checked_micro_center().unwrap()),
                9
            );
        }
    }

    #[test]
    fn macro_centres_round_trip_to_their_owners() {
        for owner in [
            MacroHexCoord::new(0, 0),
            MacroHexCoord::new(7, -3),
            MacroHexCoord::new(-11, 8),
            MacroHexCoord::new(-9, -12),
        ] {
            assert_eq!(owner.checked_micro_center().unwrap().macro_parent(), owner);
        }
    }

    #[test]
    fn cube_rounding_corrects_independent_axial_rounding() {
        let origin = MacroHexCoord::new(0, 0);

        assert_eq!(MicroHexCoord::new(4, -4).macro_parent(), origin);
        assert_eq!(MicroHexCoord::new(-4, 4).macro_parent(), origin);
    }

    #[test]
    fn ownership_changes_across_positive_and_negative_boundaries() {
        assert_eq!(
            MicroHexCoord::new(4, -2).macro_parent(),
            MacroHexCoord::new(0, 0)
        );
        assert_eq!(
            MicroHexCoord::new(5, -2).macro_parent(),
            MacroHexCoord::new(1, 0)
        );
        assert_eq!(
            MicroHexCoord::new(-4, 2).macro_parent(),
            MacroHexCoord::new(0, 0)
        );
        assert_eq!(
            MicroHexCoord::new(-5, 2).macro_parent(),
            MacroHexCoord::new(-1, 0)
        );
    }

    #[test]
    fn cube_rounding_uses_stable_error_priority() {
        assert_eq!(round_macro_cube(30, 30, -60), (1, 0, -1));
        assert_eq!(round_macro_cube(-30, -30, 60), (-1, 0, 1));
        assert_eq!(round_macro_cube(-60, 30, 30), (-1, 1, 0));
        assert_eq!(round_macro_cube(60, -30, -30), (1, -1, 0));
        assert_eq!(round_macro_cube(59, -29, -30), (1, 0, -1));
        assert_eq!(round_macro_cube(-59, 29, 30), (-1, 0, 1));
    }

    #[test]
    fn complete_macro_hexes_own_sixty_one_unique_cells() {
        for owner in [
            MacroHexCoord::new(0, 0),
            MacroHexCoord::new(3, -2),
            MacroHexCoord::new(-7, 5),
        ] {
            let center = owner.checked_micro_center().unwrap();
            let cells = owner.checked_micro_hexes().unwrap().collect::<Vec<_>>();
            let unique = cells
                .iter()
                .map(|coord| (coord.q(), coord.r()))
                .collect::<BTreeSet<_>>();

            assert_eq!(cells.len(), MacroHexCoord::MICRO_HEX_COUNT);
            assert_eq!(unique.len(), MacroHexCoord::MICRO_HEX_COUNT);
            for cell in cells {
                assert!(center.distance_to(cell) <= u64::from(MacroHexCoord::MICRO_RADIUS));
                assert_eq!(cell.macro_parent(), owner);
            }
        }
    }

    #[test]
    fn micro_hex_enumeration_has_stable_relative_order() {
        let owner = MacroHexCoord::new(-3, 5);
        let center = owner.checked_micro_center().unwrap();
        let actual = owner
            .checked_micro_hexes()
            .unwrap()
            .map(|coord| (coord.q() - center.q(), coord.r() - center.r()))
            .collect::<Vec<_>>();
        let mut expected = Vec::with_capacity(MacroHexCoord::MICRO_HEX_COUNT);

        for q in -4_i32..=4 {
            let r_min = (-4).max(-4 - q);
            let r_max = 4.min(4 - q);
            for r in r_min..=r_max {
                expected.push((q, r));
            }
        }

        assert_eq!(actual, expected);
    }

    #[test]
    fn origin_region_and_next_ring_have_expected_owners() {
        let micro_origin = MicroHexCoord::new(0, 0);
        let macro_origin = MacroHexCoord::new(0, 0);

        assert!(
            micro_origin
                .checked_within_radius(MacroHexCoord::MICRO_RADIUS)
                .unwrap()
                .all(|cell| cell.macro_parent() == macro_origin)
        );

        let mut counts = BTreeMap::new();
        for cell in micro_origin
            .checked_ring(MacroHexCoord::MICRO_RADIUS + 1)
            .unwrap()
        {
            let owner = cell.macro_parent();
            assert_ne!(owner, macro_origin);
            *counts.entry((owner.q(), owner.r())).or_insert(0_usize) += 1;
        }

        let expected_owners = [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)];
        assert_eq!(counts.len(), expected_owners.len());
        for owner in expected_owners {
            assert_eq!(counts.get(&owner), Some(&5));
        }
    }

    #[test]
    fn parent_assignment_is_translation_covariant() {
        for macro_q in -3..=3 {
            for macro_r in -3..=3 {
                let translation = MacroHexCoord::new(macro_q, macro_r);
                let center = translation.checked_micro_center().unwrap();

                for q in -8..=8 {
                    for r in -8..=8 {
                        let original = MicroHexCoord::new(q, r);
                        let translated = MicroHexCoord::new(q + center.q(), r + center.r());
                        let original_parent = original.macro_parent();

                        assert_eq!(
                            translated.macro_parent(),
                            MacroHexCoord::new(
                                original_parent.q() + macro_q,
                                original_parent.r() + macro_r,
                            )
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn parent_assignment_is_symmetric_and_cube_valid() {
        for q in -64..=64 {
            for r in -64..=64 {
                let coord = MicroHexCoord::new(q, r);
                let parent = coord.macro_parent();
                let negative_parent = MicroHexCoord::new(-q, -r).macro_parent();
                let (u_numerator, v_numerator, w_numerator) = macro_cube_numerators(coord);
                let (u, v, w) = round_macro_cube(u_numerator, v_numerator, w_numerator);

                assert_eq!(
                    negative_parent,
                    MacroHexCoord::new(-parent.q(), -parent.r())
                );
                assert_eq!(u + v + w, 0);
            }
        }
    }

    #[test]
    fn origin_region_represents_every_lattice_residue_once() {
        let residues = MicroHexCoord::new(0, 0)
            .checked_within_radius(MacroHexCoord::MICRO_RADIUS)
            .unwrap()
            .map(macro_cube_numerators)
            .map(|(u, v, _)| (u.rem_euclid(LATTICE_INDEX), v.rem_euclid(LATTICE_INDEX)))
            .collect::<BTreeSet<_>>();

        assert_eq!(residues.len(), MacroHexCoord::MICRO_HEX_COUNT);
    }

    #[test]
    fn checked_conversions_reject_unrepresentable_regions() {
        for coord in [
            MacroHexCoord::new(i32::MAX, 0),
            MacroHexCoord::new(i32::MIN, 0),
            MacroHexCoord::new(0, i32::MAX),
            MacroHexCoord::new(0, i32::MIN),
        ] {
            assert!(coord.checked_micro_center().is_none());
            assert!(coord.checked_micro_hexes().is_none());
        }

        let positive_edge = MacroHexCoord::new(176_023_247, 140_818_606);
        assert_eq!(
            positive_edge.checked_micro_center(),
            Some(MicroHexCoord::new(i32::MAX, 42))
        );
        assert!(positive_edge.checked_micro_hexes().is_none());

        let negative_edge = MacroHexCoord::new(-176_023_252, -140_818_595);
        assert_eq!(
            negative_edge.checked_micro_center(),
            Some(MicroHexCoord::new(i32::MIN, 33))
        );
        assert!(negative_edge.checked_micro_hexes().is_none());
    }

    #[test]
    fn parent_assignment_accepts_all_micro_coordinate_extremes() {
        for q in [i32::MIN, i32::MAX] {
            for r in [i32::MIN, i32::MAX] {
                let parent = MicroHexCoord::new(q, r).macro_parent();
                assert!(parent.q().unsigned_abs() < 1_000_000_000);
                assert!(parent.r().unsigned_abs() < 1_000_000_000);
            }
        }
    }

    #[test]
    fn macro_coordinate_serialisation_round_trips() {
        let coord = MacroHexCoord::new(-14, 9);
        let encoded = serde_json::to_string(&coord).unwrap();
        let decoded: MacroHexCoord = serde_json::from_str(&encoded).unwrap();

        assert_eq!(decoded, coord);
    }

    #[test]
    fn bounded_partition_has_no_duplicates_or_gaps() {
        let mut ownership = BTreeMap::new();

        for macro_q in -16..=16 {
            for macro_r in -16..=16 {
                let owner = MacroHexCoord::new(macro_q, macro_r);
                let cells = owner.checked_micro_hexes().unwrap();

                for cell in cells {
                    assert_eq!(cell.macro_parent(), owner);
                    let previous = ownership.insert((cell.q(), cell.r()), owner);
                    assert!(previous.is_none());
                }
            }
        }

        assert_eq!(ownership.len(), 33 * 33 * MacroHexCoord::MICRO_HEX_COUNT);

        for q in -64..=64 {
            for r in -64..=64 {
                let coord = MicroHexCoord::new(q, r);
                let expected = coord.macro_parent();
                assert_eq!(ownership.get(&(q, r)), Some(&expected));
            }
        }
    }
}
