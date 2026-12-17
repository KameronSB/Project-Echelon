//! Production march adapter for the same fixture used by the exact baseline.
use ech_sim::{GameCommand, GameState, RelocationRequest};

use super::RoutingWork;

#[path = "formation_movement_exact_routing.rs"]
mod exact;

pub(super) fn review(
    state: &GameState,
    request: RelocationRequest,
    use_exact: bool,
) -> Result<(GameCommand, RoutingWork), String> {
    if use_exact {
        return exact::review(state, request, use_exact);
    }
    let review = state
        .preview_formation_march(request)
        .map_err(|error| error.to_string())?;
    if !review.excluded.is_empty() {
        return Err(format!(
            "intact march excluded participants: {:?}",
            review.excluded
        ));
    }
    let work = &review.routing_work;
    let work = RoutingWork {
        shared_searches: work.shared_searches,
        shared_nodes: work.shared_nodes,
        shared_routes: work.shared_routes,
        local_searches: work.local_searches,
        local_nodes: work.local_nodes,
        fallback_searches: work.fallback_searches,
        fallback_nodes: work.fallback_nodes,
        inbound_orders_examined: work.inbound_orders_examined,
    };
    Ok((
        GameCommand::MarchFormation {
            review: Box::new(review),
        },
        work,
    ))
}
