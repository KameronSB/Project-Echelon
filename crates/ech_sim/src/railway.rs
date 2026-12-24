//! Optional, versioned railway infrastructure. Static topology is scenario data.
//! Segment closures are authoritative. Operational access always uses live control.
mod fixture;
mod routing;
pub use routing::RailWork;
#[cfg(test)]
mod tests;

use crate::{FactionId, GameState, TerritorialControl};
use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Stable node identity. A station can also act as a junction.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct RailNodeId(pub u32);

/// Stable, direction-independent segment identity for shared capacity.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct RailEdgeId(pub u32);

/// Loading and unloading are only permitted at stations.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RailNode {
    pub id: RailNodeId,
    pub coord: MicroHexCoord,
    pub name: String,
    pub station: bool,
    pub capacity: u16,
}

impl RailNode {
    /// Build a station for a host-provided fixture.
    pub fn station(id: RailNodeId, coord: MicroHexCoord, capacity: u16) -> Self {
        Self {
            id,
            coord,
            name: format!("Station {}", id.0),
            station: true,
            capacity,
        }
    }
}

/// One bidirectional track. Its ordered footprint includes both endpoint cells.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RailEdge {
    pub id: RailEdgeId,
    pub from: RailNodeId,
    pub to: RailNodeId,
    pub path: Vec<MicroHexCoord>,
    pub ticks: u64,
    pub length_m: u32,
    pub capacity: u16,
    pub open: bool,
}

impl RailEdge {
    /// V1 uses two simulation ticks per centre-to-centre step, about 5.196 km.
    pub fn new(
        id: RailEdgeId,
        from: RailNodeId,
        to: RailNodeId,
        path: Vec<MicroHexCoord>,
        capacity: u16,
    ) -> Self {
        let steps = u32::try_from(path.len().saturating_sub(1)).unwrap_or(u32::MAX);
        Self {
            id,
            from,
            to,
            path,
            ticks: u64::from(steps) * 2,
            length_m: steps.saturating_mul(5196),
            capacity,
            open: true,
        }
    }
}

/// The complete shared rail leg in travel order. Ticks exclude station and march time.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RailRoute {
    pub embark: MicroHexCoord,
    pub disembark: MicroHexCoord,
    pub nodes: Vec<RailNodeId>,
    pub edges: Vec<RailEdgeId>,
    pub path: Vec<MicroHexCoord>,
    pub ticks: u64,
    pub capacity: u16,
}

/// Infrastructure and route admission refusals. Failed searches do not reserve capacity.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RailError {
    NoRailway,
    InvalidGraph,
    UnknownEdge,
    InvalidOrigin,
    InvalidDestination,
    NoEmbarkation,
    NoDisembarkation,
    NoRoute,
    SearchLimit,
    AlreadyInstalled,
}

impl std::fmt::Display for RailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoRailway => "This scenario has no railway",
            Self::InvalidGraph => "Invalid railway data or map binding",
            Self::UnknownEdge => "Unknown track segment",
            Self::InvalidOrigin => "Start on friendly, uncontested ground",
            Self::InvalidDestination => "Choose a friendly, uncontested destination",
            Self::NoEmbarkation => "Move within 12 friendly steps of an available station",
            Self::NoDisembarkation => {
                "Choose a destination within 12 friendly steps of an available station"
            }
            Self::NoRoute => "Choose a different station or reopen the friendly route",
            Self::SearchLimit => "Choose a nearer railway destination",
            Self::AlreadyInstalled => "Railway already installed",
        })
    }
}
impl std::error::Error for RailError {}

/// Group first by parent q, then parent r, so a local query never walks
/// a full column of distant stations in a large scenario.
type StationColumn = BTreeMap<i32, Vec<(RailNodeId, MicroHexCoord)>>;

/// Rebuildable topology indexes and work observations have no simulation authority.
#[derive(Clone, Debug, Default)]
struct Index {
    coords: BTreeMap<MicroHexCoord, RailNodeId>,
    links: BTreeMap<RailNodeId, Vec<(RailEdgeId, RailNodeId)>>,
    stations: BTreeMap<i32, StationColumn>,
    macro_radius: u64,
    cache: routing::Cache,
}

impl PartialEq for Index {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Index {}

/// A scenario may omit railways. A non-empty graph has immutable IDs and topology.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Railway {
    version: u16,
    free_play: bool,
    revision: u64,
    nodes: BTreeMap<RailNodeId, RailNode>,
    edges: BTreeMap<RailEdgeId, RailEdge>,
    #[serde(skip)]
    index: Index,
}

impl Railway {
    pub(crate) fn bound_to_free_play(&self) -> bool {
        self.free_play
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn nodes(&self) -> impl ExactSizeIterator<Item = &RailNode> {
        self.nodes.values()
    }
    pub fn edges(&self) -> impl ExactSizeIterator<Item = &RailEdge> {
        self.edges.values()
    }
    pub fn stations(&self) -> impl Iterator<Item = &RailNode> {
        self.nodes().filter(|node| node.station)
    }
    pub fn node(&self, id: RailNodeId) -> Option<&RailNode> {
        self.nodes.get(&id)
    }
    pub fn edge(&self, id: RailEdgeId) -> Option<&RailEdge> {
        self.edges.get(&id)
    }
    pub fn node_at(&self, coord: MicroHexCoord) -> Option<&RailNode> {
        self.node(*self.index.coords.get(&coord)?)
    }
    pub fn station_at(&self, coord: MicroHexCoord) -> Option<&RailNode> {
        self.node_at(coord).filter(|node| node.station)
    }

    /// Reject the entire graph on a bad ID, topology, derived duration or footprint.
    /// The fixture's canonical definition binds a Free Play save to its original data.
    pub(crate) fn rebuild_after_load(&mut self, map: &MicroHexMap) -> Result<(), RailError> {
        if *self == Self::default() {
            return Ok(());
        }
        if self.free_play {
            let mut fixture = Self::free_play(map)?;
            for (id, edge) in &mut fixture.edges {
                edge.open = self.edge(*id).ok_or(RailError::InvalidGraph)?.open;
            }
            fixture.revision = self.revision;
            if *self != fixture {
                return Err(RailError::InvalidGraph);
            }
            self.index = fixture.index;
            self.validate_revision()?;
            return Ok(());
        }
        self.reindex(map, &[])
    }

    fn validate_revision(&self) -> Result<(), RailError> {
        let changes = self
            .revision
            .checked_sub(1)
            .ok_or(RailError::InvalidGraph)?;
        let closed = self.edges().filter(|edge| !edge.open).count() as u64;
        if changes < closed || !(changes - closed).is_multiple_of(2) {
            return Err(RailError::InvalidGraph);
        }
        Ok(())
    }

    fn reindex(&mut self, map: &MicroHexMap, centres: &[MicroHexCoord]) -> Result<(), RailError> {
        self.validate_revision()?;
        if self.version != 1
            || !(2..=4096).contains(&self.nodes.len())
            || !(1..=8192).contains(&self.edges.len())
            || self.stations().count() < 2
        {
            return Err(RailError::InvalidGraph);
        }
        let mut index = Index::default();
        let mut used = BTreeSet::new();
        for (&id, node) in &self.nodes {
            if id.0 == 0
                || id != node.id
                || node.name.is_empty()
                || node.name.len() > 96
                || node.station != (node.capacity > 0)
                || !used.insert(node.coord)
            {
                return Err(RailError::InvalidGraph);
            }
            index.coords.insert(node.coord, id);
            if node.station {
                // Imported stations use the V3 sidecar's actual radius-eight parent centres.
                // A custom graph with no imported metadata uses exact point buckets.
                let centre = if centres.is_empty() {
                    node.coord
                } else {
                    index.macro_radius = 8;
                    *centres
                        .iter()
                        .find(|c| node.coord.distance_to(**c) <= 8)
                        .ok_or(RailError::InvalidGraph)?
                };
                index
                    .stations
                    .entry(centre.q())
                    .or_default()
                    .entry(centre.r())
                    .or_default()
                    .push((id, node.coord));
            }
        }
        for (&id, edge) in &self.edges {
            let steps = edge.path.len().saturating_sub(1);
            if id.0 == 0
                || id != edge.id
                || edge.from == edge.to
                || edge.capacity == 0
                || !(1..=63).contains(&steps)
                || edge.length_m != steps as u32 * 5196
                || edge.ticks != steps as u64 * 2
                || self.node(edge.from).map(|n| n.coord) != edge.path.first().copied()
                || self.node(edge.to).map(|n| n.coord) != edge.path.last().copied()
                || edge.path.windows(2).any(|w| w[0].distance_to(w[1]) != 1)
                || edge
                    .path
                    .iter()
                    .any(|c| !map.get(*c).is_some_and(|t| t.is_traversable()))
                || edge
                    .path
                    .iter()
                    .skip(1)
                    .take(steps - 1)
                    .any(|c| !used.insert(*c))
            {
                return Err(RailError::InvalidGraph);
            }
            index
                .links
                .entry(edge.from)
                .or_default()
                .push((id, edge.to));
            index
                .links
                .entry(edge.to)
                .or_default()
                .push((id, edge.from));
        }
        if index.links.len() != self.nodes.len() {
            return Err(RailError::InvalidGraph);
        }
        self.index = index;
        Ok(())
    }
}

impl GameState {
    pub fn railway(&self) -> &Railway {
        &self.railway
    }

    /// Host-only installation for custom maps. A running graph cannot be replaced.
    pub fn install_railway(
        &mut self,
        nodes: Vec<RailNode>,
        edges: Vec<RailEdge>,
    ) -> Result<(), RailError> {
        if !self.railway.is_empty() {
            return Err(RailError::AlreadyInstalled);
        }
        let mut graph = Railway {
            version: 1,
            revision: 1,
            ..Default::default()
        };
        for node in nodes {
            if graph.nodes.insert(node.id, node).is_some() {
                return Err(RailError::InvalidGraph);
            }
        }
        for edge in edges {
            if !edge.open {
                graph.revision += 1;
            }
            if graph.edges.insert(edge.id, edge).is_some() {
                return Err(RailError::InvalidGraph);
            }
        }
        graph.reindex(self.map(), &[])?;
        self.railway = graph;
        Ok(())
    }

    /// Host event. A closure blocks both directions without changing territory.
    pub fn set_rail_edge_open(&mut self, id: RailEdgeId, open: bool) -> Result<bool, RailError> {
        let rail = &mut self.railway;
        let edge = rail.edges.get_mut(&id).ok_or(RailError::UnknownEdge)?;
        if edge.open == open {
            return Ok(false);
        }
        rail.revision = rail
            .revision
            .checked_add(1)
            .ok_or(RailError::InvalidGraph)?;
        edge.open = open;
        Ok(true)
    }

    /// Friendly full stacks still permit through traffic. Unloading checks slots separately.
    pub fn rail_cell_open(&self, faction: FactionId, cell: MicroHexCoord) -> bool {
        self.control_at(cell) == Some(TerritorialControl::Controlled(faction))
            && self
                .map()
                .get(cell)
                .is_some_and(|tile| tile.is_traversable())
            && self.active_combat_at(cell).is_none()
            && self
                .occupants_at(cell)
                .iter()
                .all(|id| self.unit(*id).is_some_and(|u| u.faction() == faction))
    }

    pub fn rail_edge_open(&self, faction: FactionId, id: RailEdgeId) -> bool {
        self.railway.edge(id).is_some_and(|edge| {
            edge.open
                && edge
                    .path
                    .iter()
                    .all(|&coord| self.rail_cell_open(faction, coord))
        })
    }

    pub fn rail_route_open(&self, faction: FactionId, route: &RailRoute) -> bool {
        !route.edges.is_empty()
            && route
                .edges
                .iter()
                .all(|&id| self.rail_edge_open(faction, id))
    }
}
