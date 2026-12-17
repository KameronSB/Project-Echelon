//! Compatibility adapter for the production exact-microhex relocation baseline.
use ech_sim::{GameCommand, GameState, RelocationRequest};

use super::RoutingWork;

pub(super) fn review(
    state: &GameState,
    request: RelocationRequest,
    use_exact: bool,
) -> Result<(GameCommand, RoutingWork), String> {
    if !use_exact {
        return Err("pass --exact when running the pre-march adapter".into());
    }
    let preview = state
        .preview_formation_relocation(request)
        .map_err(|error| error.to_string())?;
    Ok((
        GameCommand::RepositionFormation {
            preview: Box::new(preview),
        },
        RoutingWork::default(),
    ))
}
