//! Contracts that the task fixes, given as a file.
//!
//! A person who accepts a contract reads it after the run. A task can also
//! fix some contracts before it: for each such unit, the clauses that its
//! `ensures` has to include, word for word, and the files of `specs/` that
//! those clauses name, which the port may not change. A unit that carries
//! them, in a build that proves them, has its contract accepted by the task.
//!
//! ```json
//! {"files": ["specs/Heap.antt"],
//!  "units": {"MinMaxHeap::len": ["result ≡ length self.now"]}}
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{scan, store};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    #[serde(default)]
    files: Vec<String>,
    units: BTreeMap<String, Vec<String>>,
}

/// What the task fixes, as the configuration keeps it.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Fixed {
    /// For each unit, its clauses as the scanner writes them.
    pub units: BTreeMap<String, Vec<String>>,
    /// The same clauses as the task wrote them, to show to the agent.
    #[serde(default)]
    pub written: BTreeMap<String, Vec<String>>,
    /// Each fixed file, from the package's folder, with its digest.
    pub files: BTreeMap<String, String>,
}

impl Fixed {
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// Reads `path`. Every unit has to be one of `units`, and every file has
    /// to be in `package`, where its digest is taken.
    pub fn read(path: &Path, units: &[String], package: &Path) -> Result<Fixed, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let listed: Listed =
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        if listed.units.is_empty() {
            return Err(format!("{}: it fixes no contract", path.display()));
        }
        let known: BTreeSet<&String> = units.iter().collect();
        let mut fixed = Fixed::default();
        for (unit, clauses) in listed.units {
            if !known.contains(&unit) {
                return Err(format!(
                    "{}: `{unit}` is not a unit of the original",
                    path.display()
                ));
            }
            if clauses.is_empty() || clauses.iter().any(|clause| clause.trim().is_empty()) {
                return Err(format!(
                    "{}: `{unit}` needs at least one clause, and no empty one",
                    path.display()
                ));
            }
            fixed.units.insert(
                unit.clone(),
                clauses.iter().map(|clause| scan::spaced(clause)).collect(),
            );
            fixed.written.insert(
                unit,
                clauses
                    .iter()
                    .map(|clause| clause.trim().to_string())
                    .collect(),
            );
        }
        for file in listed.files {
            if file.contains("..") || Path::new(&file).is_absolute() {
                return Err(format!(
                    "{}: `{file}` is not a path inside the package",
                    path.display()
                ));
            }
            let digest = store::sha256_file(&package.join(&file))?;
            fixed.files.insert(file, store::hex(&digest));
        }
        Ok(fixed)
    }

    /// The fixed files that `package` does not hold as they were.
    pub fn changed_files(&self, package: &Path) -> Vec<String> {
        self.files
            .iter()
            .filter(|(file, digest)| {
                store::sha256_file(&package.join(file))
                    .map(|found| &store::hex(&found) != *digest)
                    .unwrap_or(true)
            })
            .map(|(file, _)| file.clone())
            .collect()
    }

    /// The clauses fixed for `unit` that are missing from `ensures`, the
    /// texts of its `ensures` clauses, as the task wrote them. Nothing if
    /// the task fixes none.
    pub fn missing(&self, unit: &str, ensures: &[String]) -> Option<Vec<String>> {
        let clauses = self.units.get(unit)?;
        let written = self.written.get(unit);
        Some(
            clauses
                .iter()
                .enumerate()
                .filter(|(_, clause)| !ensures.contains(clause))
                .map(|(at, clause)| {
                    written
                        .and_then(|written| written.get(at))
                        .unwrap_or(clause)
                        .clone()
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clause_is_compared_as_the_scanner_writes_it() {
        let folder = std::env::temp_dir().join(format!("sistrum-fixed-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("specs")).unwrap();
        std::fs::write(folder.join("specs/Heap.antt"), "abbrev pub x : ℕ\n").unwrap();
        std::fs::write(
            folder.join("fixed.json"),
            r#"{"files": ["specs/Heap.antt"], "units": {"len": ["result ≡ length self.now"]}}"#,
        )
        .unwrap();
        let units = vec!["len".to_string(), "new".to_string()];
        let fixed = Fixed::read(&folder.join("fixed.json"), &units, &folder).unwrap();
        let found = scan::spaced("result   ≡ length\n self.now");
        assert_eq!(fixed.missing("len", &[found]), Some(vec![]));
        assert_eq!(
            fixed.missing("len", &["result ≡ 0".to_string()]),
            Some(vec!["result ≡ length self.now".to_string()])
        );
        assert_eq!(fixed.missing("new", &[]), None);
        assert!(fixed.changed_files(&folder).is_empty());
        std::fs::write(folder.join("specs/Heap.antt"), "abbrev pub x : ℕ → ℕ\n").unwrap();
        assert_eq!(fixed.changed_files(&folder), ["specs/Heap.antt"]);
        std::fs::write(folder.join("bad.json"), r#"{"units": {"other": ["⊤"]}}"#).unwrap();
        assert!(Fixed::read(&folder.join("bad.json"), &units, &folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
