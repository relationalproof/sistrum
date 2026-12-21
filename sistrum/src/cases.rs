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

use std::collections::{BTreeMap, BTreeSet};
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
    /// Only the cases at `ready` are in it, and each keeps the number that
    /// it has in the file. Nothing if no case is ready.
    ///
    /// `rust_file` says that the module goes into a `.rs` file. That file is
    /// in the Rust dialect already and Rattle lets it name neither a dialect
    /// nor a mark such as `#[partial]`, so the module has none.
    pub fn module(&self, number: usize, ready: &[usize], rust_file: bool) -> Option<String> {
        if ready.is_empty() {
            return None;
        }
        let (dialect, mark) = if rust_file {
            ("", "")
        } else {
            ("    #![dialect(Rust)]\n", "    #[partial]\n")
        };
        let mut text = format!(
            "\n// Added by the referee, not by the port: recorded cases.\n#[cfg(test)]\nmod sistrum_cases_{number} {{\n{dialect}\n"
        );
        for path in &self.uses {
            text.push_str(&format!("    use {};\n", path.trim()));
        }
        for at in ready {
            let case = &self.cases[*at];
            text.push_str(&format!(
                "\n    {MARKER}{number} {}\n{mark}    #[test]\n    fn {}() {{\n        let ran = {};\n        let gave = {};\n        assert!(ran == gave);\n    }}\n",
                at + 1,
                test_name(at + 1, case.unit.as_deref()),
                case.run.trim(),
                case.gives.trim()
            ));
        }
        text.push_str("}\n");
        Some(text)
    }

    /// Where the cases are whose units are all `ported`.
    pub fn ready(&self, ported: &dyn Fn(&str) -> bool) -> Vec<usize> {
        (0..self.cases.len())
            .filter(|at| self.cases[*at].called().all(|unit| ported(unit)))
            .collect()
    }
}

/// The comment that starts each case in a module, before its file's number and its own.
const MARKER: &str = "// sistrum case ";

/// The cases that a failed build of the tests could not compile, when the
/// log has compile errors and each of them is in one of the referee's cases.
/// `root` is the path of the crate's root file as the log gives it, and
/// `text` is that file as it was compiled. Nothing if any error is somewhere
/// else, or has no place, since then the cases are not the whole cause.
pub fn uncompiled(log: &str, root: &str, text: &str) -> Option<BTreeSet<(usize, usize)>> {
    // The case that each line of the root file is in, if any.
    let mut case_at = vec![None];
    let mut inside = false;
    let mut current = None;
    for line in text.lines() {
        if line.starts_with("mod sistrum_cases_") {
            inside = true;
            current = None;
        } else if inside && line == "}" {
            inside = false;
            current = None;
        } else if let Some(rest) = line.trim_start().strip_prefix(MARKER).filter(|_| inside) {
            let mut numbers = rest.split_whitespace().map(str::parse::<usize>);
            if let (Some(Ok(file)), Some(Ok(case))) = (numbers.next(), numbers.next()) {
                current = Some((file, case));
            }
        }
        case_at.push(current);
    }
    let mut found = BTreeSet::new();
    let mut placed = true;
    for line in log.lines() {
        if line.starts_with("error") {
            if !placed {
                return None;
            }
            placed = false;
        } else if let Some(place) = line.trim_start().strip_prefix("--> ").filter(|_| !placed) {
            let mut parts = place.trim().rsplitn(3, ':');
            let (_column, line, path) = (parts.next(), parts.next(), parts.next());
            if path != Some(root) {
                return None;
            }
            let case = line
                .and_then(|line| line.parse::<usize>().ok())
                .and_then(|line| case_at.get(line).copied().flatten())?;
            found.insert(case);
            placed = true;
        }
    }
    (placed && !found.is_empty()).then_some(found)
}

/// What a test log says of the referee's cases.
#[derive(Default)]
pub struct Results {
    /// For a case, by its file's number and its own: how often the log says
    /// that it passed, and how often that it failed.
    said: BTreeMap<(usize, usize), (u32, u32)>,
    /// A test that is not one of the referee's cases failed.
    pub other_failed: bool,
    /// The test run was stopped at its time limit.
    pub timed_out: bool,
}

impl Results {
    /// Reads the lines `ok NAME` and `FAILED NAME: ...` of Rattle's test runner.
    pub fn read(log: &str) -> Results {
        let mut results = Results::default();
        for line in log.lines() {
            if line.contains("Test timed out") || line.contains(" TIMEOUT") {
                results.timed_out = true;
            }
            let mut words = line.split_whitespace();
            let passed = match words.next() {
                Some("ok") => true,
                Some("FAILED") => false,
                _ => continue,
            };
            let Some(name) = words.next() else { continue };
            match case_of(name.trim_end_matches(':')) {
                Some(case) => {
                    let said = results.said.entry(case).or_default();
                    if passed {
                        said.0 += 1;
                    } else {
                        said.1 += 1;
                    }
                }
                None => results.other_failed |= !passed,
            }
        }
        results
    }

    /// Whether a case passed, if the log is clear about it. A test of the
    /// port can print lines of its own into the same log, but it cannot take
    /// one away. So a case failed if the log says so at all, and it passed if
    /// the log says that once and nothing else. A case that is said to pass
    /// twice has no clear result, like one that the log does not name.
    pub fn verdict(&self, file: usize, case: usize) -> Option<bool> {
        match self.said.get(&(file, case)) {
            Some((_, failed)) if *failed > 0 => Some(false),
            Some((1, 0)) => Some(true),
            _ => None,
        }
    }

    /// The cases that the log names.
    pub fn named(&self) -> impl Iterator<Item = &(usize, usize)> {
        self.said.keys()
    }
}

/// The file's number and the case's, from a test's name such as
/// `counter::sistrum_cases_1::case_12_double`.
fn case_of(name: &str) -> Option<(usize, usize)> {
    let rest = name.split("::sistrum_cases_").nth(1)?;
    let (file, rest) = rest.split_once("::case_")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some((file.parse().ok()?, digits.parse().ok()?))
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
        assert_eq!(cases.ready(&|_| true), [0, 1]);
        let text = cases.module(1, &[0, 1], false).unwrap();
        assert!(text.contains("mod sistrum_cases_1 {"));
        assert!(text.contains("    use crate::double;\n"));
        assert!(text.contains(
            "fn case_1_double() {\n        let ran = double(21);\n        let gave = 42;\n"
        ));
        assert!(text.contains("fn case_2() {"));
        assert_eq!(text.matches("#[test]").count(), 2);
        // A case keeps its number when others are left out.
        assert!(cases.ready(&|unit| unit != "double").is_empty());
        assert_eq!(cases.module(1, &[], false), None);
        assert!(
            cases
                .module(1, &[1], false)
                .unwrap()
                .contains("fn case_2() {")
        );
        let plain = cases.module(1, &[0, 1], true).unwrap();
        assert!(!plain.contains("dialect") && !plain.contains("partial"));
        assert!(plain.contains("    #[test]\n    fn case_2() {"));
        let mut counts = BTreeMap::new();
        cases.count_into(&mut counts);
        assert_eq!(counts.get("double"), Some(&1));
        assert_eq!(counts.len(), 1);
    }

    #[test]
    fn a_compile_error_in_a_case_names_the_case() {
        let cases = Cases {
            uses: Vec::new(),
            cases: (1..=3)
                .map(|n| Case {
                    unit: Some("double".to_string()),
                    needs: Vec::new(),
                    run: format!("double({n})"),
                    gives: format!("{}", 2 * n),
                })
                .collect(),
        };
        let port = "pub fn double(n: u32) -> u32 { n * 2 }\n";
        let text = format!("{port}{}", cases.module(1, &[0, 1, 2], false).unwrap());
        let line_of =
            |needle: &str| text.lines().position(|line| line.contains(needle)).unwrap() + 1;
        let error = |line: usize| format!("error: no\n    --> c/src/lib.rt:{line}:5\n");
        let in_case = |n: u32| error(line_of(&format!("double({n});")));
        let log = format!("ERROR: bazel\n{}note: here\n{}", in_case(1), in_case(3));
        assert_eq!(
            uncompiled(&log, "c/src/lib.rt", &text),
            Some(BTreeSet::from([(1, 1), (1, 3)]))
        );
        // An error in the port, in another file, or with no place: not only the cases.
        let log = format!("{}{}", in_case(1), error(1));
        assert_eq!(uncompiled(&log, "c/src/lib.rt", &text), None);
        assert_eq!(uncompiled(&in_case(1), "c/src/other.rt", &text), None);
        assert_eq!(uncompiled("error: no place\n", "c/src/lib.rt", &text), None);
        assert_eq!(uncompiled("FAILED x\n", "c/src/lib.rt", &text), None);
    }

    #[test]
    fn the_log_says_which_cases_passed() {
        let results = Results::read(
            "Executing tests from //counter:counter_test\n\
             ok      counter::sistrum_cases_1::case_1_double\n\
             FAILED  counter::sistrum_cases_1::case_2_double: panicked\n\
             panicked at counter/src/lib.rt:9:9:\n\
             ok      counter::sistrum_cases_2::case_10_counter_bump\n\
             ok      counter::sistrum_cases_2::case_10_counter_bump\n\
             ok      counter::tests::mine\n\
             //counter:counter_test   FAILED in 0.3s\n",
        );
        assert_eq!(results.verdict(1, 1), Some(true));
        assert_eq!(results.verdict(1, 2), Some(false));
        // Said twice, so not believed.
        assert_eq!(results.verdict(2, 10), None);
        // Never said.
        assert_eq!(results.verdict(1, 3), None);
        assert!(!results.other_failed);
        assert!(!results.timed_out);
        assert_eq!(results.named().count(), 3);

        let results = Results::read(
            "FAILED  counter::tests::mine: panicked\n-- Test timed out at 2026-12-19 --\n",
        );
        assert!(results.other_failed);
        assert!(results.timed_out);
    }
}
