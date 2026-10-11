//! Filesystem adapter; simulation encoding and validation live in `ech_sim`.
use ech_sim::{FrozenSimulation, MAX_SAVE_BYTES, SaveMetadata, decode_save, encode_save};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Instant,
};

const MAX_LIST_ENTRIES: usize = 128;
const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug)]
pub(crate) struct SaveEntry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) scenario: String,
    pub(crate) tick: u64,
    pub(crate) error: Option<String>,
}

#[derive(Debug)]
pub(crate) struct SaveFileReport {
    pub(crate) bytes: u64,
    pub(crate) encode_ms: f64,
    pub(crate) write_ms: f64,
}

/// Player saves live outside the checkout. Tests may select an isolated directory.
pub(crate) fn save_directory() -> Result<PathBuf, String> {
    if let Some(directory) = std::env::var_os("ECH_SAVE_DIRECTORY") {
        return Ok(PathBuf::from(directory));
    }
    std::env::var_os("LOCALAPPDATA")
        .map(|directory| {
            PathBuf::from(directory)
                .join("Project Echelon")
                .join("saves")
        })
        .ok_or_else(|| {
            "LOCALAPPDATA is unavailable; set ECH_SAVE_DIRECTORY to a save directory".into()
        })
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 48
        || name.trim() != name
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" _-".contains(&c))
    {
        return Err(
            "Use 1–48 letters, numbers, spaces, underscores or hyphens for the save name".into(),
        );
    }
    let uppercase = name.to_ascii_uppercase();
    if matches!(uppercase.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (uppercase.len() == 4
            && (uppercase.starts_with("COM") || uppercase.starts_with("LPT"))
            && uppercase.as_bytes()[3].is_ascii_digit())
    {
        return Err("This name is reserved by Windows; choose another save name".into());
    }
    Ok(())
}

pub(crate) fn save_path(name: &str) -> Result<PathBuf, String> {
    validate_name(name)?;
    Ok(save_directory()?.join(format!("{name}.echsave")))
}

fn bounded_read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let length = file
        .metadata()
        .map_err(|e| format!("Cannot inspect file: {e}"))?
        .len();
    if length > limit {
        return Err(format!("{} exceeds the {limit}-byte limit", path.display()));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err("File grew beyond its allowed size while being read".into());
    }
    Ok(bytes)
}

pub(crate) fn read_save(path: &Path) -> Result<(SaveMetadata, FrozenSimulation), String> {
    let bytes = bounded_read(path, MAX_SAVE_BYTES as u64)?;
    decode_save(&bytes).map_err(|e| e.to_string())
}

/// A bounded scan runs only on explicit Load Game requests, on the I/O worker.
pub(crate) fn list_saves() -> Result<Vec<SaveEntry>, String> {
    let directory = save_directory()?;
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Cannot list {}: {error}", directory.display())),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("Cannot list save: {error}"))?;
        if entry
            .path()
            .extension()
            .is_some_and(|extension| extension == "echsave")
        {
            if paths.len() >= MAX_LIST_ENTRIES {
                return Err(format!(
                    "More than {MAX_LIST_ENTRIES} saves; move older saves to another directory"
                ));
            }
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths
        .into_iter()
        .map(|path| match read_save(&path) {
            Ok((metadata, snapshot)) => SaveEntry {
                name: metadata.name,
                path,
                scenario: metadata.scenario,
                tick: snapshot.saved_tick().value(),
                error: None,
            },
            Err(error) => SaveEntry {
                name: path.file_stem().map_or_else(
                    || "Unknown save".into(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                path,
                scenario: String::new(),
                tick: 0,
                error: Some(error),
            },
        })
        .collect())
}

/// Hash actual immutable content, with filenames and absence markers, never paths.
/// Required files are validated by the asset loader before this adapter is used.
pub(crate) fn content_fingerprint(directory: Option<&Path>) -> Result<String, String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"Project Echelon immutable content / SaveLoad1 / rules1");
    hasher.update(&ech_sim::MINUTES_PER_SIMULATION_TICK.to_le_bytes());
    hasher.update(&(ech_sim::MAX_UNITS_PER_HEX as u64).to_le_bytes());
    // Unit records reference this immutable table by ID. Its actual values are
    // content identity, in addition to the policies retained in the snapshot.
    for id in [
        ech_sim::CombatProfileId::InfantryBattalion,
        ech_sim::CombatProfileId::Headquarters,
    ] {
        let profile = ech_sim::CombatProfile::for_id(id);
        hasher.update(&profile.attack().to_le_bytes());
        hasher.update(&profile.defence().to_le_bytes());
        hasher.update(&profile.maximum_strength().value().to_le_bytes());
        hasher.update(&profile.maximum_organisation().value().to_le_bytes());
        hasher.update(&[u8::from(profile.may_initiate())]);
    }
    let Some(directory) = directory else {
        hasher.update(b"synthetic-demonstration-radius10-v1");
        return Ok(hasher.finalize().to_hex().to_string());
    };
    for name in [
        "northern_italy.echmap",
        "northern_italy_metadata.json",
        "northern_italy_macrohexes.geojson",
        "macro_membership.json",
        "terrain_catalogue.json",
        "terrain_rules_used.json",
        "rivers.json",
        "candidate-data.json",
        "candidate-places.json",
        "candidate-rivers.json",
        "urban-observations.json",
    ] {
        hasher.update(&(name.len() as u64).to_le_bytes());
        hasher.update(name.as_bytes());
        let path = directory.join(name);
        if !path
            .try_exists()
            .map_err(|e| format!("Cannot inspect {name}: {e}"))?
        {
            hasher.update(&[0]);
            continue;
        }
        let bytes = bounded_read(&path, MAX_ASSET_BYTES)?;
        hasher.update(&[1]);
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
pub(crate) fn write_save(
    path: &Path,
    metadata: &SaveMetadata,
    snapshot: &FrozenSimulation,
    overwrite: bool,
) -> Result<SaveFileReport, String> {
    write_save_cancellable(path, metadata, snapshot, overwrite, &AtomicBool::new(false))
}

pub(crate) fn write_save_cancellable(
    path: &Path,
    metadata: &SaveMetadata,
    snapshot: &FrozenSimulation,
    overwrite: bool,
    cancelled: &AtomicBool,
) -> Result<SaveFileReport, String> {
    let encode_start = Instant::now();
    let bytes = encode_save(metadata, snapshot).map_err(|e| e.to_string())?;
    let encode_ms = encode_start.elapsed().as_secs_f64() * 1000.0;
    let write_start = Instant::now();
    publish_bytes(path, &bytes, overwrite, cancelled, None)?;
    Ok(SaveFileReport {
        bytes: bytes.len() as u64,
        encode_ms,
        write_ms: write_start.elapsed().as_secs_f64() * 1000.0,
    })
}

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn create_temp_file(path: PathBuf) -> Result<(TempFile, File), String> {
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map_err(|e| format!("Cannot create adjacent temporary save: {e}"))?;
    // Cleanup owns this path only after exclusive creation succeeds. A collision
    // may be another process's file or an abandoned file from an earlier run.
    Ok((TempFile(path), file))
}

/// The original is never removed first. On Windows `rename` uses replace semantics.
/// Exclusive publication uses a hard link so a concurrent creator cannot be overwritten.
fn publish_bytes(
    path: &Path,
    bytes: &[u8],
    overwrite: bool,
    cancelled: &AtomicBool,
    fail_phase: Option<u8>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("Save has no parent directory")?;
    fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    let name = path
        .file_name()
        .ok_or("Save has no filename")?
        .to_string_lossy();
    let temporary_path = parent.join(format!(
        "{name}.{}.{}.tmp",
        std::process::id(),
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    // Bind the file after its cleanup guard so it closes first on error paths.
    let (temporary, mut file) = create_temp_file(temporary_path)?;
    if fail_phase == Some(1) {
        return Err("Injected write failure".into());
    }
    file.write_all(bytes)
        .map_err(|e| format!("Cannot write temporary save: {e}"))?;
    file.flush()
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("Cannot flush temporary save: {e}"))?;
    drop(file);
    if fail_phase == Some(2) {
        return Err("Injected replacement failure".into());
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("Save cancelled before publication".into());
    }
    if overwrite {
        fs::rename(&temporary.0, path)
            .map_err(|e| format!("Cannot replace save; previous save preserved: {e}"))?;
    } else {
        fs::hard_link(&temporary.0, path).map_err(|e| {
            format!("Cannot publish save (it may already exist); previous save preserved: {e}")
        })?;
    }
    #[cfg(unix)]
    File::open(parent)
        .and_then(|directory| directory.sync_all())
        .map_err(|e| format!("Cannot sync save directory: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_directory(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "ech-save-files-{name}-{}-{}",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ))
    }
    #[test]
    fn save_names_reject_path_traversal_and_windows_devices() {
        for name in [
            "",
            "..",
            "../other",
            "a/b",
            "a\\b",
            "CON",
            "com1",
            "LPT9",
            " trailing",
            "trailing ",
        ] {
            assert!(validate_name(name).is_err(), "{name}");
        }
        assert!(validate_name("Operation Italy 1").is_ok());
    }
    #[test]
    fn temporary_collision_preserves_file_that_was_not_created_by_this_job() {
        let directory = test_directory("collision");
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("existing.echsave.123.1.tmp");
        fs::write(&path, b"another job owns these bytes").unwrap();
        assert!(create_temp_file(path.clone()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"another job owns these bytes");
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn filesystem_codec_roundtrip_restores_validated_authority() {
        let directory = test_directory("roundtrip");
        let path = directory.join("Roundtrip.echsave");
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let state = ech_sim::build_provisional_scenario(map.clone()).unwrap();
        let metadata = SaveMetadata {
            name: "Roundtrip".into(),
            scenario: "original".into(),
            map_fingerprint: ech_sim::map_fingerprint(&map),
            content_fingerprint: content_fingerprint(None).unwrap(),
            player_faction: None,
            objective_demo: None,
        };
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        let report = write_save(&path, &metadata, &snapshot, false).unwrap();
        assert_eq!(report.bytes, fs::metadata(&path).unwrap().len());
        let (loaded_metadata, loaded) = read_save(&path).unwrap();
        assert_eq!(metadata, loaded_metadata);
        assert_eq!(state, loaded.restore(map).unwrap());
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn adjacent_flush_replace_and_failures_preserve_last_good_save() {
        let directory = test_directory("replace");
        let path = directory.join("test.echsave");
        let active = AtomicBool::new(false);
        publish_bytes(&path, b"first good", false, &active, None).unwrap();
        assert!(publish_bytes(&path, b"unexpected overwrite", false, &active, None).is_err());
        for phase in [1, 2] {
            assert!(publish_bytes(&path, b"broken", true, &active, Some(phase)).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"first good");
        }
        let cancelled = AtomicBool::new(true);
        assert!(publish_bytes(&path, b"stale", true, &cancelled, None).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"first good");
        publish_bytes(&path, b"second good", true, &active, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second good");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn replacement_of_directory_fails_without_removing_original() {
        let directory = test_directory("directory");
        let path = directory.join("test.echsave");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("preserved"), b"good").unwrap();
        assert!(publish_bytes(&path, b"new", true, &AtomicBool::new(false), None).is_err());
        assert_eq!(fs::read(path.join("preserved")).unwrap(), b"good");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_dir_all(directory).unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn windows_locked_save_replacement_preserves_original() {
        use std::os::windows::fs::OpenOptionsExt;
        let directory = test_directory("locked");
        let path = directory.join("test.echsave");
        let active = AtomicBool::new(false);
        publish_bytes(&path, b"last good", false, &active, None).unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(publish_bytes(&path, b"replacement", true, &active, None).is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"last good");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn bounded_reads_reject_oversized_files() {
        let directory = test_directory("bound");
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("oversize");
        fs::write(&path, b"123456").unwrap();
        assert!(bounded_read(&path, 5).is_err());
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn content_identity_ignores_absolute_directory_and_rejects_changes() {
        let first = test_directory("content1");
        let second = test_directory("content2");
        for directory in [&first, &second] {
            fs::create_dir_all(directory).unwrap();
            fs::write(directory.join("northern_italy.echmap"), b"map").unwrap();
        }
        let fingerprint = content_fingerprint(Some(&first)).unwrap();
        assert_eq!(fingerprint, content_fingerprint(Some(&second)).unwrap());
        fs::write(second.join("terrain_rules_used.json"), b"changed").unwrap();
        assert_ne!(fingerprint, content_fingerprint(Some(&second)).unwrap());
        fs::remove_dir_all(first).unwrap();
        fs::remove_dir_all(second).unwrap();
    }
}
