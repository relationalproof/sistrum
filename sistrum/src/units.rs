//! A list of the original's units, given as a file.
//!
//! `sistrum init` can read a Rust crate and list its public functions. For an
//! original in any other language, or a Rust crate that the scanner cannot
//! follow, the list comes from a file instead: a JSON array in which each
//! entry is a unit's name, or a unit's name with the name that it has in the
//! port.
//!
//! ```json
//! ["double", {"unit": "counter_bump", "port": "Counter::bump"}]
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use crate::store;

#[derive(Deserialize)]
#[serde(untagged)]
enum Listed {
    /// A unit that has the same name in the port.
    Same(String),
    /// A unit and the name of the function that ports it.
    Named(Named),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    unit: String,
    port: String,
}

/// The units to port, sorted, and the port's name for each one whose name differs.
pub struct Listing {
    pub units: Vec<String>,
    pub names: BTreeMap<String, String>,
}

/// Reads a list of units. A name that is empty or given twice is an error.
pub fn read(path: &Path) -> Result<Listing, String> {
    let listed: Vec<Listed> = store::read_json(path)?;
    let mut seen = BTreeSet::new();
    let mut names = BTreeMap::new();
    for entry in listed {
        let (unit, port) = match entry {
            Listed::Same(unit) => (unit, None),
            Listed::Named(named) => (named.unit, Some(named.port)),
        };
        if unit.trim().is_empty() || port.as_ref().is_some_and(|port| port.trim().is_empty()) {
            return Err(format!("{}: a unit has an empty name", path.display()));
        }
        if !seen.insert(unit.clone()) {
            return Err(format!("{}: `{unit}` is listed twice", path.display()));
        }
        if let Some(port) = port
            && port != unit
        {
            names.insert(unit, port);
        }
    }
    if seen.is_empty() {
        return Err(format!("{}: the list is empty", path.display()));
    }
    Ok(Listing {
        units: seen.into_iter().collect(),
        names,
    })
}
