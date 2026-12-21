//! The referee's files: its configuration, the ledger and the digests.
//!
//! They live in one folder, the referee's home. The port does not hold them,
//! so that whoever can write the port cannot write the referee's record of it
//! unless they are also given that folder.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use sistrum_core::Digest;

/// What `sistrum init` fixes, in `config.json`.
#[derive(Serialize, Deserialize)]
pub struct Config {
    /// The folder of the original.
    pub original: PathBuf,
    /// Its root file, from that folder, when it is a Rust crate that `init` read.
    pub original_root: PathBuf,
    /// The digest of the original's sources when the referee first read them.
    pub original_digest: String,
    /// The Cargo features of the original that are on.
    pub features: Vec<String>,
    /// The units of the original: its public functions. This is what has to be ported.
    pub units: Vec<String>,
    /// The name that a unit has in the port, where it is not the unit's own name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// The Bazel workspace that holds the port.
    pub port: PathBuf,
    /// The port's package, as a folder of that workspace.
    pub package: String,
    /// The name of its `rattle_library`.
    pub library: String,
    /// The name of its `rattle_test`, if it has one.
    pub test: Option<String>,
    /// Rattle's `rattle/` folder, with `build/rattle` and `build/bazel`.
    pub rattle: PathBuf,
    /// The Rattle commit and compiler that every verdict is given with.
    pub rattle_commit: Option<String>,
    pub compiler_sha256: Option<String>,
    /// Test modules that only the referee holds. They are added to a copy of the port.
    pub held_out: Vec<PathBuf>,
    /// Files of recorded cases that only the referee holds. They become test modules in the copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<PathBuf>,
    /// How many build jobs Bazel may run.
    pub jobs: u32,
    /// A Bazel disk cache that only the referee writes, to share between its workspaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_cache: Option<PathBuf>,
    /// The seconds that each test may take. Without it, the port's own build files say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_seconds: Option<u32>,
    /// The seconds that the whole test run may take. Without it, the port's own build files say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_seconds: Option<u32>,
    /// Contracts that the task fixes.
    #[serde(default, skip_serializing_if = "crate::fixed::Fixed::is_empty")]
    pub fixed: crate::fixed::Fixed,
    /// A program to run in place of Rattle's Bazel. For Sistrum's own tests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bazel: Option<PathBuf>,
}

/// What the referee knows of one unit.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Unit {
    /// The highest rung reached, by number, or nothing before the first.
    pub rung: Option<u8>,
    /// The digest of the contract that a person accepted.
    pub contract: Option<String>,
    /// The digest of the contract that the port carried at the last check.
    pub proposed: Option<String>,
    /// What blocks the next rung, as of the last check.
    #[serde(default)]
    pub blocker: String,
    /// How many recorded cases the referee holds for the unit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cases: u32,
    /// Where the unit is in the port, as of the last check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// The clauses that the task fixes and the port's contract lacks, as of the last check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// Who accepted the contract, if they said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_by: Option<String>,
}

/// The ledger, in `ledger.json`.
#[derive(Serialize, Deserialize, Default)]
pub struct Ledger {
    pub version: u32,
    /// How many checks have been recorded.
    pub checks: u64,
    /// Whether the last check passed, once there has been one.
    pub last_passed: Option<bool>,
    pub units: BTreeMap<String, Unit>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

pub fn config_path(home: &Path) -> PathBuf {
    home.join("config.json")
}

pub fn ledger_path(home: &Path) -> PathBuf {
    home.join("ledger.json")
}

pub fn read_config(home: &Path) -> Result<Config, String> {
    read_json(&config_path(home))
}

pub fn read_ledger(home: &Path) -> Result<Ledger, String> {
    read_json(&ledger_path(home))
}

pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Writes a file whole: to a neighbor first, and then over the old one.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    text.push('\n');
    let beside = path.with_extension("json.new");
    fs::write(&beside, text).map_err(|error| format!("{}: {error}", beside.display()))?;
    fs::rename(&beside, path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn hex(digest: &Digest) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<Digest> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut digest = [0u8; 32];
    for (at, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).ok()?;
    }
    Some(digest)
}

pub fn sha256(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes).into()
}

pub fn sha256_file(path: &Path) -> Result<Digest, String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(sha256(&bytes))
}

/// Every file under `folder`, as paths from it, in a fixed order. Build
/// outputs and version control are left out.
pub fn files_under(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(inside) = pending.pop() {
        let entries = fs::read_dir(folder.join(&inside))
            .map_err(|error| format!("{}: {error}", folder.join(&inside).display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let name = entry.file_name();
            let text = name.to_string_lossy();
            if text == ".git" || text == "target" || text.starts_with("bazel-") {
                continue;
            }
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_dir() {
                pending.push(inside.join(&name));
            } else if kind.is_file() {
                files.push(inside.join(&name));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// One digest for a folder: of each file's path and contents, in order.
pub fn sha256_tree(folder: &Path) -> Result<Digest, String> {
    let mut hasher = Sha256::new();
    for file in files_under(folder)? {
        let bytes = fs::read(folder.join(&file))
            .map_err(|error| format!("{}: {error}", folder.join(&file).display()))?;
        hasher.update(file.to_string_lossy().as_bytes());
        hasher.update([0]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher.finalize().into())
}

/// Copies a folder, without build outputs and version control.
pub fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    for file in files_under(from)? {
        let target = to.join(&file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        fs::copy(from.join(&file), &target)
            .map_err(|error| format!("{}: {error}", target.display()))?;
    }
    Ok(())
}
