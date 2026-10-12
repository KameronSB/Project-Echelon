//! Version-one host simulation persistence. These records contain full authority,
//! including both factions, and must never be used as fog-filtered client packets.
use std::{error::Error, fmt};

use bincode::Options;
use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

use crate::{
    FactionId, FormationId, FrontLineOrderId, GameState, OrderOfBattleDefinition, SimTick,
};

/// Hard file/decode budget. The fixed schema has no recursive record types.
pub const MAX_SAVE_BYTES: usize = 64 * 1024 * 1024;
pub const SAVE_FORMAT_VERSION: u32 = 1;
/// River-bound envelope. The legacy river-off encoding remains version one.
pub const RIVER_SAVE_FORMAT_VERSION: u32 = 2;
const MAGIC: &[u8; 8] = b"ECHSAVE1";
const HEADER_BYTES: usize = 8 + 4 + 8 + 32;

/// Presentation configuration for the objective demonstration, separate from its
/// authoritative objective records. Unconfirmed player drafts are never saved.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedObjectiveDemo {
    pub player_formation: FormationId,
    pub player_source: FrontLineOrderId,
    pub focus: MicroHexCoord,
    pub hold_target: MicroHexCoord,
    pub capture_target: MicroHexCoord,
}

/// Stable scenario and immutable-content identity, never absolute path identity.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SaveMetadata {
    pub name: String,
    pub scenario: String,
    pub map_fingerprint: String,
    pub content_fingerprint: String,
    pub player_faction: Option<FactionId>,
    pub objective_demo: Option<SavedObjectiveDemo>,
}

impl SaveMetadata {
    pub fn validate(&self) -> Result<(), SaveError> {
        if self.name.trim().is_empty()
            || self.name.len() > 80
            || self.name.chars().any(char::is_control)
            || self.scenario.is_empty()
            || self.scenario.len() > 80
            || !self
                .scenario
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !valid_digest(&self.map_fingerprint)
            || !valid_digest(&self.content_fingerprint)
        {
            return Err(SaveError::InvalidState("invalid save metadata".into()));
        }
        Ok(())
    }
}

/// Owned consistent snapshot taken at a complete command-admission/tick boundary.
/// Immutable map data, dense OOB caches and direct indexes are excluded. All
/// pending work, continuation seeds, leases, histories and decision inputs remain.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrozenSimulation {
    pub(crate) state: GameState,
    pub(crate) oob: OrderOfBattleDefinition,
    map_fingerprint: String,
    #[serde(skip)]
    river_binding: Option<RiverSaveBinding>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct RiverSaveBinding {
    fingerprint: String,
    rules: crate::RiverCrossingRules,
}

impl FrozenSimulation {
    pub fn capture(state: &GameState) -> Result<Self, SaveError> {
        state.validate_persistence()?;
        // Count the authority encoding without allocating a buffer before any
        // snapshot copy. A small reserved margin covers metadata/header/digests.
        if codec()
            .serialized_size(&(state, state.oob().definition()))
            .map_err(codec_error)?
            > MAX_SAVE_BYTES.saturating_sub(2048) as u64
        {
            return Err(SaveError::TooLarge);
        }
        Ok(Self {
            state: state.freeze_persistence_state(),
            oob: state.oob().definition().clone(),
            map_fingerprint: map_fingerprint(state.map()),
            river_binding: state
                .river_crossings()
                .rules()
                .map(|rules| RiverSaveBinding {
                    fingerprint: state.river_crossings().fingerprint().to_owned(),
                    rules,
                }),
        })
    }

    /// Restores isolated state without issuing commands, advancing time, opening
    /// scenario orders, projection, pathfinding or planner execution.
    pub fn restore(mut self, map: MicroHexMap) -> Result<GameState, SaveError> {
        if self.river_binding.is_some() {
            return Err(SaveError::RiverMismatch);
        }
        self.state.river_crossings = Default::default();
        self.restore_environment(map)
    }

    /// Requires the original exact immutable river index and versioned tuning.
    /// An unbound legacy save cannot silently acquire river mechanics.
    pub fn restore_with_rivers(
        mut self,
        map: MicroHexMap,
        crossings: crate::RiverCrossings,
    ) -> Result<GameState, SaveError> {
        let Some(binding) = &self.river_binding else {
            return Err(SaveError::RiverMismatch);
        };
        if binding.fingerprint != crossings.fingerprint()
            || Some(binding.rules) != crossings.rules()
        {
            return Err(SaveError::RiverMismatch);
        }
        crossings
            .validate_map(&map)
            .map_err(|_| SaveError::RiverMismatch)?;
        self.state.river_crossings = crossings;
        self.restore_environment(map)
    }

    fn restore_environment(mut self, map: MicroHexMap) -> Result<GameState, SaveError> {
        if map_fingerprint(&map) != self.map_fingerprint {
            return Err(SaveError::MapMismatch);
        }
        self.validate()?;
        self.state.restore_persistence_indexes(map, self.oob)?;
        self.state.validate_persistence()?;
        Ok(self.state)
    }

    /// Validates map-independent bounds and structural relationships. Restore
    /// additionally validates immutable-map presence, occupancy and ownership.
    pub fn validate(&self) -> Result<(), SaveError> {
        if let Some(binding) = &self.river_binding {
            if !valid_digest(&binding.fingerprint) {
                return Err(SaveError::RiverMismatch);
            }
            binding.rules.validate().map_err(SaveError::InvalidState)?;
        }
        if !valid_digest(&self.map_fingerprint) {
            return Err(SaveError::InvalidState("invalid map fingerprint".into()));
        }
        self.state.validate_persistence_bounds()?;
        if self.oob.formations.len() > 65_536
            || self.oob.operational_assignments.len() > 65_536
            || self
                .oob
                .formations
                .iter()
                .any(|f| f.technical_label().len() > 256)
        {
            return Err(SaveError::InvalidState("OOB record budget exceeded".into()));
        }
        crate::OrderOfBattle::new(self.oob.clone(), self.state.units())
            .map_err(|e| SaveError::InvalidState(e.to_string()))?;
        Ok(())
    }

    #[must_use]
    pub fn saved_tick(&self) -> SimTick {
        self.state.clock().elapsed()
    }

    #[must_use]
    pub fn map_fingerprint(&self) -> &str {
        &self.map_fingerprint
    }

    /// Deterministic authority-only encoding suitable for continuation evidence.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, SaveError> {
        if let Some(binding) = &self.river_binding {
            codec().serialize(&(self, binding)).map_err(codec_error)
        } else {
            codec().serialize(self).map_err(codec_error)
        }
    }

    pub fn canonical_digest(&self) -> Result<String, SaveError> {
        Ok(blake3::hash(&self.canonical_bytes()?).to_hex().to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SaveError {
    TooLarge,
    InvalidHeader,
    UnsupportedVersion(u32),
    IntegrityMismatch,
    MapMismatch,
    RiverMismatch,
    Codec(String),
    InvalidState(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("save exceeds the 64 MiB decoding budget"),
            Self::InvalidHeader => f.write_str("save header or length is invalid"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported save format version {v}"),
            Self::IntegrityMismatch => f.write_str("save integrity check failed"),
            Self::MapMismatch => {
                f.write_str("saved map fingerprint does not match the loaded immutable map")
            }
            Self::RiverMismatch => f.write_str(
                "saved river rules/index binding does not match the loaded immutable environment",
            ),
            Self::Codec(e) => write!(f, "save decoding/encoding failed: {e}"),
            Self::InvalidState(e) => write!(f, "invalid saved simulation: {e}"),
        }
    }
}
impl Error for SaveError {}

/// Encodes one owned snapshot. Filesystem work belongs to the application adapter.
pub fn encode_save(
    metadata: &SaveMetadata,
    snapshot: &FrozenSimulation,
) -> Result<Vec<u8>, SaveError> {
    metadata.validate()?;
    snapshot.validate()?;
    if metadata.map_fingerprint != snapshot.map_fingerprint {
        return Err(SaveError::MapMismatch);
    }
    let (version, payload) = if let Some(binding) = &snapshot.river_binding {
        (
            RIVER_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(metadata, snapshot, binding))
                .map_err(codec_error)?,
        )
    } else {
        (
            SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(metadata, snapshot))
                .map_err(codec_error)?,
        )
    };
    if payload.len() > MAX_SAVE_BYTES.saturating_sub(HEADER_BYTES) {
        return Err(SaveError::TooLarge);
    }
    let mut bytes = Vec::with_capacity(HEADER_BYTES + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&version.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

/// Rejects unsupported versions, corruption, trailing data and oversized input
/// before decoding. Bincode's read budget also bounds hostile collection lengths;
/// decoded collections receive logical bounds before any game state is exposed.
pub fn decode_save(bytes: &[u8]) -> Result<(SaveMetadata, FrozenSimulation), SaveError> {
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(SaveError::TooLarge);
    }
    if bytes.len() < HEADER_BYTES || bytes.get(..8) != Some(MAGIC.as_slice()) {
        return Err(SaveError::InvalidHeader);
    }
    let version = u32::from_le_bytes(
        bytes[8..12]
            .try_into()
            .map_err(|_| SaveError::InvalidHeader)?,
    );
    if version != SAVE_FORMAT_VERSION && version != RIVER_SAVE_FORMAT_VERSION {
        return Err(SaveError::UnsupportedVersion(version));
    }
    let length = u64::from_le_bytes(
        bytes[12..20]
            .try_into()
            .map_err(|_| SaveError::InvalidHeader)?,
    );
    if length != bytes.len().saturating_sub(HEADER_BYTES) as u64 {
        return Err(SaveError::InvalidHeader);
    }
    let payload = &bytes[HEADER_BYTES..];
    if blake3::hash(payload).as_bytes().as_slice() != &bytes[20..HEADER_BYTES] {
        return Err(SaveError::IntegrityMismatch);
    }
    let (metadata, snapshot, canonical) = if version == RIVER_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, binding): (SaveMetadata, FrozenSimulation, RiverSaveBinding) =
            codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot, &binding))
            .map_err(codec_error)?;
        snapshot.river_binding = Some(binding);
        (metadata, snapshot, canonical)
    } else {
        let (metadata, snapshot): (SaveMetadata, FrozenSimulation) =
            codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot))
            .map_err(codec_error)?;
        (metadata, snapshot, canonical)
    };
    metadata.validate()?;
    snapshot.validate()?;
    if metadata.map_fingerprint != snapshot.map_fingerprint {
        return Err(SaveError::MapMismatch);
    }
    // A decoded BTreeMap alone cannot prove that its input had unique keys.
    // Canonical byte equality rejects overwritten duplicates and unordered keys
    // throughout the whole schema, including nested continuation histories.
    if canonical != payload {
        return Err(SaveError::InvalidState(
            "noncanonical or duplicate saved keys".into(),
        ));
    }
    Ok((metadata, snapshot))
}

/// Hashes only ordered gameplay map content, with a domain/version prefix.
#[must_use]
pub fn map_fingerprint(map: &MicroHexMap) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(b"ech-authoritative-map-v1\0");
    hash.update(&(map.len() as u64).to_le_bytes());
    for tile in map.iter() {
        hash.update(&tile.coordinate().q().to_le_bytes());
        hash.update(&tile.coordinate().r().to_le_bytes());
        hash.update(&tile.elevation().units().to_le_bytes());
        hash.update(&[
            match tile.terrain() {
                ech_core::TerrainClass::Plains => 0,
                ech_core::TerrainClass::Hills => 1,
                ech_core::TerrainClass::Mountains => 2,
            },
            u8::from(tile.is_traversable()),
        ]);
    }
    hash.finalize().to_hex().to_string()
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_SAVE_BYTES as u64)
        .reject_trailing_bytes()
}
fn codec_error(error: Box<bincode::ErrorKind>) -> SaveError {
    if matches!(*error, bincode::ErrorKind::SizeLimit) {
        SaveError::TooLarge
    } else {
        SaveError::Codec(error.to_string())
    }
}
