//! Authored corridors on the local axial grid. Never infer connectivity from
//! proximity, imported infrastructure class flags or the supply solver.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    version: u16,
    provenance: String,
    macro_centres: Vec<[i32; 2]>,
    stations: Vec<(u32, i32, i32, String)>,
    junctions: Vec<(u32, i32, i32, String)>,
    segments: Vec<(u32, u32, u32, u16)>,
}

impl Railway {
    pub(super) fn free_play(map: &MicroHexMap) -> Result<Self, RailError> {
        let fixture: Fixture = serde_json::from_str(include_str!(
            "../../../../assets/scenarios/italy-rail-v1.json"
        ))
        .map_err(|_| RailError::InvalidGraph)?;
        if fixture.version != 1 || fixture.provenance.is_empty() {
            return Err(RailError::InvalidGraph);
        }
        let mut graph = Self {
            version: fixture.version,
            revision: 1,
            free_play: true,
            ..Default::default()
        };
        for (nodes, station) in [(fixture.stations, true), (fixture.junctions, false)] {
            for (id, q, r, name) in nodes {
                let id = RailNodeId(id);
                let coord = MicroHexCoord::new(q, r);
                let capacity = if station { 3 } else { 0 };
                if graph
                    .nodes
                    .insert(
                        id,
                        RailNode {
                            id,
                            coord,
                            name,
                            capacity,
                            station,
                        },
                    )
                    .is_some()
                {
                    return Err(RailError::InvalidGraph);
                }
            }
        }
        // The existing radius-ten Free Play test harness uses a clipped subset.
        // Missing endpoints on the registered theatre must still fail closed.
        let clipped = map.len() < 2230;
        let mut connected = BTreeSet::new();
        for (id, from, to, capacity) in fixture.segments {
            let (from, to) = (RailNodeId(from), RailNodeId(to));
            let cell = |id| {
                graph
                    .node(id)
                    .map(|n| n.coord)
                    .ok_or(RailError::InvalidGraph)
            };
            let (start, end) = (cell(from)?, cell(to)?);
            if start.distance_to(end) > 63 {
                return Err(RailError::InvalidGraph);
            }
            let path: Vec<_> = start.line_to(end).collect();
            if clipped && path.iter().any(|c| map.get(*c).is_none()) {
                continue;
            }
            let id = RailEdgeId(id);
            connected.extend([from, to]);
            if graph
                .edges
                .insert(id, RailEdge::new(id, from, to, path, capacity))
                .is_some()
            {
                return Err(RailError::InvalidGraph);
            }
        }
        if clipped {
            graph.nodes.retain(|id, _| connected.contains(id));
        }
        let centres: Vec<_> = fixture
            .macro_centres
            .into_iter()
            .map(|[q, r]| MicroHexCoord::new(q, r))
            .collect();
        graph.reindex(map, if clipped { &[] } else { &centres })?;
        Ok(graph)
    }
}

impl GameState {
    /// Bind the authored gameplay fixture to the current map without changing the map package.
    pub fn install_free_play_railway(&mut self) -> Result<(), RailError> {
        if !self.railway.is_empty() {
            return Err(RailError::AlreadyInstalled);
        }
        self.railway = Railway::free_play(self.map())?;
        Ok(())
    }
}
