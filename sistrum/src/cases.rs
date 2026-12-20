//! Recorded cases: what the original gave, held by the referee.
//!
//! A case is an expression that calls the port and the value that the
//! original gave for the same call, both written in Rattle. Whatever records
//! them runs the original, in its own language, and writes this file. The
//! referee turns the file into a test module and adds it to its copy of the
//! port, never to the port.
//!
//! ```json
//! {
//!   "uses": ["crate::double"],
//!   "cases": [{"unit": "double", "run": "double(21)", "gives": "42"}]
//! }
//! ```
//!
//! A case runs only once the port has what it calls: its `unit`, and the
//! units that it `needs` besides. Until then it is left out, so that cases
//! for what is not ported yet do not break the tests of what is.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::store;

/// One file of recorded cases.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cases {
    /// The paths that the cases use, as in `use crate::double;`.
    #[serde(default)]
    pub uses: Vec<String>,
    pub cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// The unit of the original that the case is about, if it is about one.
    #[serde(default)]
    pub unit: Option<String>,
    /// The other units that the case calls.
    #[serde(default)]
    pub needs: Vec<String>,
    /// A Rattle expression that calls the port.
    pub run: String,
    /// A Rattle expression for what the original gave.
    pub gives: String,
}

/// Reads a file of cases. A case that names a unit outside `units` is an error.
pub fn read(path: &Path, units: &[String]) -> Result<Cases, String> {
    let cases: Cases = store::read_json(path)?;
    for case in &cases.cases {
        if let Some(unit) = case.called().find(|unit| !units.contains(unit)) {
            return Err(format!(
                "{}: a case names `{unit}`, which is not a unit",
                path.display()
            ));
        }
        if case.run.trim().is_empty() || case.gives.trim().is_empty() {
            return Err(format!("{}: a case is empty", path.display()));
        }
    }
    Ok(cases)
}

impl Case {
    /// The units that the case calls.
    fn called(&self) -> impl Iterator<Item = &String> {
        self.unit.iter().chain(&self.needs)
    }
}

impl Cases {
    /// How many cases each unit has.
    pub fn count_into(&self, counts: &mut BTreeMap<String, u32>) {
        for case in &self.cases {
            if let Some(unit) = &case.unit {
                *counts.entry(unit.clone()).or_default() += 1;
            }
        }
    }

    /// The cases as a Rattle test module, with one test for each. The module
    /// is in the Rust dialect and its tests are partial, so that a case needs
    /// no proof of its own: it only has to run and give the recorded value.
    ///
    /// Only the cases whose units are all `ported` are in it. Gives the
    /// module, if any case is, and how many cases are in it.
    pub fn module(&self, number: usize, ported: &dyn Fn(&str) -> bool) -> (Option<String>, usize) {
        let ready: Vec<(usize, &Case)> = self
            .cases
            .iter()
            .enumerate()
            .filter(|(_, case)| case.called().all(|unit| ported(unit)))
            .collect();
        if ready.is_empty() {
            return (None, 0);
        }
        let mut text = format!(
            "\n// Added by the referee, not by the port: recorded cases.\n#[cfg(test)]\nmod sistrum_cases_{number} {{\n    #![dialect(Rust)]\n\n"
        );
        for path in &self.uses {
            text.push_str(&format!("    use {};\n", path.trim()));
        }
        for (at, case) in &ready {
            text.push_str(&format!(
                "\n    #[partial]\n    #[test]\n    fn {}() {{\n        let ran = {};\n        let gave = {};\n        assert!(ran == gave);\n    }}\n",
                test_name(at + 1, case.unit.as_deref()),
                case.run.trim(),
                case.gives.trim()
            ));
        }
        text.push_str("}\n");
        (Some(text), ready.len())
    }
}

/// A test's name: its number, and its unit in lower case with other characters as `_`.
fn test_name(number: usize, unit: Option<&str>) -> String {
    let mut name = format!("case_{number}");
    if let Some(unit) = unit {
        name.push('_');
        let mut last_was_gap = true;
        for character in unit.chars() {
            if character.is_ascii_alphanumeric() {
                name.push(character.to_ascii_lowercase());
                last_was_gap = false;
            } else if !last_was_gap {
                name.push('_');
                last_was_gap = true;
            }
        }
    }
    name.trim_end_matches('_').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_is_named_after_its_number_and_unit() {
        assert_eq!(test_name(3, None), "case_3");
        assert_eq!(
            test_name(12, Some("ArrayVec::try_push")),
            "case_12_arrayvec_try_push"
        );
        assert_eq!(
            test_name(1, Some("<T as Into>::into")),
            "case_1_t_as_into_into"
        );
    }

    #[test]
    fn the_module_has_one_test_for_each_case() {
        let cases = Cases {
            uses: vec!["crate::double".to_string()],
            cases: vec![
                Case {
                    unit: Some("double".to_string()),
                    needs: Vec::new(),
                    run: "double(21)".to_string(),
                    gives: "42".to_string(),
                },
                Case {
                    unit: None,
                    needs: vec!["double".to_string()],
                    run: "{ let n = double(1); double(n) }".to_string(),
                    gives: "4".to_string(),
                },
            ],
        };
        let (text, ready) = cases.module(1, &|_| true);
        let text = text.unwrap();
        assert_eq!(ready, 2);
        assert!(text.contains("mod sistrum_cases_1 {"));
        assert!(text.contains("    use crate::double;\n"));
        assert!(text.contains(
            "fn case_1_double() {\n        let ran = double(21);\n        let gave = 42;\n"
        ));
        assert!(text.contains("fn case_2() {"));
        assert_eq!(text.matches("#[test]").count(), 2);
        // A case keeps its number when others are left out.
        assert_eq!(cases.module(1, &|unit| unit != "double"), (None, 0));
        let mut counts = BTreeMap::new();
        cases.count_into(&mut counts);
        assert_eq!(counts.get("double"), Some(&1));
        assert_eq!(counts.len(), 1);
    }
}
