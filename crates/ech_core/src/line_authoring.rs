use std::collections::BTreeMap;

/// Removes loops from an authored graph walk using exact vertex identities.
///
/// Revisiting a retained vertex erases the suffix after it, so `ABCDEF C`
/// becomes `ABC` and a subsequent `GH` continues as `ABCGH`. Consecutive
/// duplicate samples and reverse traversal follow the same rule. This helper
/// validates neither adjacency nor map legality; Create/Edit command admission
/// must still validate the resulting geometry. It is for provisional authoring,
/// not effective frontline projection or execution geometry.
#[must_use]
pub fn loop_erased_path<T: Clone + Ord>(walk: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut path = Vec::new();
    let mut positions = BTreeMap::new();
    for vertex in walk {
        if let Some(&position) = positions.get(&vertex) {
            for removed in path.drain(position + 1..) {
                positions.remove(&removed);
            }
        } else {
            positions.insert(vertex.clone(), path.len());
            path.push(vertex);
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::loop_erased_path;
    use crate::MicroHexCoord;

    #[test]
    fn loop_closure_keeps_prefix_and_continues_from_reconnection() {
        assert_eq!(loop_erased_path("ABCDEFC".chars()), ['A', 'B', 'C']);
        assert_eq!(
            loop_erased_path("ABCDEFCGH".chars()),
            ['A', 'B', 'C', 'G', 'H']
        );
    }

    #[test]
    fn retracing_and_repeated_edges_progressively_erase_the_tail() {
        assert_eq!(loop_erased_path("ABCDEED".chars()), ['A', 'B', 'C', 'D']);
        assert_eq!(loop_erased_path("ABCDEEDC".chars()), ['A', 'B', 'C']);
        assert_eq!(loop_erased_path("ABCBC".chars()), ['A', 'B', 'C']);
        assert_eq!(loop_erased_path("ABCDEFEDCBA".chars()), ['A']);
        assert!(loop_erased_path::<char>([]).is_empty());
    }

    #[test]
    fn erased_vertices_can_be_used_again_without_a_stale_index() {
        assert_eq!(
            loop_erased_path("ABCDEFCDCDE".chars()),
            ['A', 'B', 'C', 'D', 'E']
        );
    }

    #[test]
    fn negative_and_boundary_coordinates_use_exact_identity() {
        let a = MicroHexCoord::new(i32::MIN, -2);
        let b = MicroHexCoord::new(i32::MIN + 1, -2);
        let c = MicroHexCoord::new(-1, i32::MAX);
        assert_eq!(loop_erased_path([a, b, c, b, a]), [a]);
        // This helper deliberately leaves disconnected distinct vertices for
        // the caller's authoritative geometry validator to reject.
        assert_eq!(loop_erased_path([a, c]), [a, c]);
    }
}
