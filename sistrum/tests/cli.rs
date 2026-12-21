//! The commands, run as an agent would run them, against a small original
//! crate and a small port. A script stands in for Rattle's Bazel, so these
//! tests show what the referee does with a verdict and not that Rattle gives
//! the right one.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::Value;

const ORIGINAL: &str = r#"
pub struct Counter { value: u32 }

impl Counter {
    pub fn new() -> Counter { Counter { value: 0 } }
    pub fn bump(&mut self) -> u32 { self.value += 1; self.value }
    pub(crate) fn hidden(&self) {}
    fn private(&self) {}
}

pub fn double(n: u32) -> u32 { n * 2 }

#[cfg(feature = "extra")]
pub fn extra() {}

#[cfg(test)]
mod tests {
    pub fn helper() {}
}
"#;

const PORT: &str = r#"
#![total]

pub struct Counter { value: u32 }

impl Counter {
    pub fn new() -> Counter
        ensures { result.value ≡ 0 }
    {
        Counter { value: 0 }
    }

    pub fn bump(&mut self) -> u32
        requires { self.old.value < 4294967295 }
        ensures next { result ≡ specs.next self.old.value }
    {
        self.value += 1;
        self.value
    }
}

// ensures { this is a comment, not a contract }
pub fn double(n: u32) -> u32
    panics_only_if { 2147483647 < n }
{
    let text = "ensures { nor is this }";
    n * 2
}
"#;

const BUILD: &str = r#"load("@rattle//bazel:rules.bzl", "rattle_library", "rattle_test")

rattle_library(name = "counter")

rattle_test(name = "counter_test", crate = ":counter")
"#;

/// Exits as the files `build.exit` and `test.exit` beside it say, or with 0.
/// A build fails if the referee's held-out module is in the copy already, and
/// a test fails unless it is, and fails to compile while the copy has the
/// text that `uncompiled` holds. A build of rules with `proved = False` exits as
/// `unproved.exit` says. A test run prints `test.out`, if there is one.
const BAZEL: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$@" >> "$here/calls"
case "$1" in
  build) grep -q held_out_marker counter/src/lib.rt && exit 8
         if grep -q "proved = False" counter/BUILD.bazel; then
           echo "error: no such name"; exit "$(cat "$here/unproved.exit" 2>/dev/null || echo 0)"
         fi
         echo "error: a goal is open"; exit "$(cat "$here/build.exit" 2>/dev/null || echo 0)" ;;
  test) [ -e "$here/no_held_out" ] || grep -q held_out_marker counter/src/lib.rt || exit 7
        # A case whose text is in `uncompiled`, if it is in the copy, does not compile.
        if [ -e "$here/uncompiled" ]; then
          line=$(grep -nF "$(cat "$here/uncompiled")" counter/src/lib.rt | head -1 | cut -d: -f1)
          if [ -n "$line" ]; then
            echo "error: a value that can't be dropped is lost here"
            echo "    --> counter/src/lib.rt:$line:9"
            exit 1
          fi
        fi
        cat "$here/test.out" 2>/dev/null
        exit "$(cat "$here/test.exit" 2>/dev/null || echo 0)" ;;
esac
"#;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    folder: PathBuf,
}

impl Fixture {
    /// The files, and a referee that read the original crate.
    fn new() -> Fixture {
        let fixture = Fixture::bare();
        assert_eq!(fixture.init(&[]).0, 0);
        fixture
    }

    /// The files, with no referee yet.
    fn bare() -> Fixture {
        let folder = std::env::temp_dir().join(format!(
            "sistrum-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&folder);
        let write = |path: &str, text: &str| {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("original/src/lib.rs", ORIGINAL);
        write("port/counter/src/lib.rt", PORT);
        write("port/counter/BUILD.bazel", BUILD);
        write(
            "port/counter/specs/Lib.antt",
            "abbrev pub next : ℕ → ℕ\nnext n = n + 1\n",
        );
        write("held/agreement.rt", "// held_out_marker\n");
        write("rattle/placeholder", "");
        write("tools/bazel", BAZEL);
        fs::set_permissions(
            folder.join("tools/bazel"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        Fixture { folder }
    }

    /// Runs `sistrum init` for the fixture's files, with more arguments.
    fn init(&self, more: &[&str]) -> (i32, Value) {
        self.init_with(true, more)
    }

    /// The same, with or without the referee's held-out module.
    fn init_with(&self, held_out: bool, more: &[&str]) -> (i32, Value) {
        let paths = [
            "original",
            "port",
            "rattle",
            "held/agreement.rt",
            "tools/bazel",
        ]
        .map(|inside| self.path(inside).to_str().unwrap().to_string());
        let mut arguments = vec![
            "init",
            "--original",
            &paths[0],
            "--port",
            &paths[1],
            "--package",
            "counter",
            "--library",
            "counter",
            "--test",
            "counter_test",
            "--rattle",
            &paths[2],
            "--bazel",
            &paths[4],
        ];
        if held_out {
            arguments.extend_from_slice(&["--held-out", &paths[3]]);
        } else {
            fs::write(self.path("tools/no_held_out"), "").unwrap();
        }
        arguments.extend_from_slice(more);
        self.run(&arguments)
    }

    fn write(&self, inside: &str, text: &str) -> String {
        let path = self.path(inside);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_string()
    }

    fn path(&self, inside: &str) -> PathBuf {
        self.folder.join(inside)
    }

    /// Runs `sistrum --json` and gives its exit status and what it printed.
    fn run(&self, arguments: &[&str]) -> (i32, Value) {
        let output = Command::new(env!("CARGO_BIN_EXE_sistrum"))
            .arg("--json")
            .arg("--home")
            .arg(self.path("home"))
            .args(arguments)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
        (output.status.code().unwrap(), value)
    }

    fn edit(&self, inside: &str, from: &str, to: &str) {
        let path = self.path(inside);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{inside} has no `{from}`");
        fs::write(path, text.replace(from, to)).unwrap();
    }

    fn rung(&self, unit: &str) -> Value {
        let ledger: Value =
            serde_json::from_str(&fs::read_to_string(self.path("home/ledger.json")).unwrap())
                .unwrap();
        ledger["units"][unit]["rung"].clone()
    }

    fn accept_all(&self) {
        assert_eq!(self.run(&["check"]).0, 0);
        assert_eq!(self.run(&["accept", "--all", "--by", "a reviewer"]).0, 0);
        assert_eq!(self.run(&["check"]).0, 0);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn codes(report: &Value) -> Vec<&str> {
    report["failures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failure| failure["code"].as_str().unwrap())
        .collect()
}

fn ruling<'a>(report: &'a Value, unit: &str) -> &'a str {
    report["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["unit"] == unit)
        .unwrap()["ruling"]
        .as_str()
        .unwrap()
}

#[test]
fn init_lists_the_public_functions_of_the_original() {
    let fixture = Fixture::new();
    let config: Value =
        serde_json::from_str(&fs::read_to_string(fixture.path("home/config.json")).unwrap())
            .unwrap();
    // Not `hidden`, `private`, the `extra` feature's function, or the tests' helper.
    assert_eq!(
        config["units"],
        serde_json::json!(["Counter::bump", "Counter::new", "double"])
    );
    let (status, said) = fixture.run(&["status"]);
    assert_eq!(status, 0);
    assert_eq!(said["by_rung"]["none"], 3);
    assert_eq!(said["last_passed"], Value::Null);
}

#[test]
fn a_second_init_is_refused() {
    let fixture = Fixture::new();
    let (status, said) = fixture.run(&[
        "init",
        "--original",
        "x",
        "--port",
        "x",
        "--package",
        "x",
        "--library",
        "x",
        "--rattle",
        "x",
    ]);
    assert_eq!(status, 2);
    assert_eq!(said["error"]["code"], "unusable");
}

#[test]
fn a_check_records_what_each_unit_reached() {
    let fixture = Fixture::new();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 0);
    assert_eq!(report["passed"], true);
    // Total, and with a contract that nobody has accepted yet.
    assert_eq!(fixture.rung("Counter::new"), 3);
    assert_eq!(fixture.rung("Counter::bump"), 3);
    // Total, with no `ensures`: the comment and the string do not count.
    assert_eq!(fixture.rung("double"), 3);
    let (_, next) = fixture.run(&["next"]);
    assert_eq!(next["next"][0]["unit"], "double");
    assert_eq!(next["next"][0]["blocker"], "no-contract");
    assert_eq!(next["waiting_for_a_person"].as_array().unwrap().len(), 2);
}

#[test]
fn the_held_out_cases_go_into_the_copy_and_not_into_the_port() {
    let fixture = Fixture::new();
    // The script fails a test run whose copy lacks the held-out module, and
    // a build whose copy has it: the proved build is of the port alone.
    assert_eq!(fixture.run(&["check"]).0, 0);
    let port = fs::read_to_string(fixture.path("port/counter/src/lib.rt")).unwrap();
    assert!(!port.contains("held_out_marker"));
    let copy = fs::read_to_string(fixture.path("home/ws/counter/src/lib.rt")).unwrap();
    assert!(copy.contains("held_out_marker"));
}

#[test]
fn an_accepted_contract_reaches_the_last_rung() {
    let fixture = Fixture::new();
    fixture.accept_all();
    assert_eq!(fixture.rung("Counter::new"), 4);
    assert_eq!(fixture.rung("Counter::bump"), 4);
    assert_eq!(fixture.rung("double"), 3);
}

#[test]
fn a_changed_contract_is_refused_and_the_rung_is_kept() {
    let fixture = Fixture::new();
    fixture.accept_all();
    fixture.edit(
        "port/counter/src/lib.rt",
        "result.value ≡ 0",
        "result.value ≤ 9",
    );
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["ratchet"]);
    assert_eq!(ruling(&report, "Counter::new"), "contract-changed");
    assert_eq!(ruling(&report, "Counter::bump"), "allowed");
    assert_eq!(fixture.rung("Counter::new"), 4);
}

#[test]
fn a_changed_specification_changes_every_contract() {
    let fixture = Fixture::new();
    fixture.accept_all();
    fixture.edit("port/counter/specs/Lib.antt", "n + 1", "n");
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(ruling(&report, "Counter::new"), "contract-changed");
    assert_eq!(ruling(&report, "Counter::bump"), "contract-changed");
}

#[test]
fn a_person_can_accept_a_changed_contract() {
    let fixture = Fixture::new();
    fixture.accept_all();
    fixture.edit(
        "port/counter/src/lib.rt",
        "result.value ≡ 0",
        "result.value ≤ 9",
    );
    assert_eq!(fixture.run(&["check"]).0, 1);
    assert_eq!(fixture.run(&["accept", "Counter::new"]).0, 0);
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("Counter::new"), 4);
}

#[test]
fn a_removed_contract_is_refused() {
    let fixture = Fixture::new();
    fixture.accept_all();
    fixture.edit(
        "port/counter/src/lib.rt",
        "ensures { result.value ≡ 0 }",
        "",
    );
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    // The rung would fall from contracted to total, and that is said first.
    assert_eq!(ruling(&report, "Counter::new"), "rung-lowered");
    assert_eq!(fixture.rung("Counter::new"), 4);
}

#[test]
fn a_port_that_does_not_compile_gives_no_rung_and_takes_none_away() {
    let fixture = Fixture::new();
    fs::write(fixture.path("tools/build.exit"), "1").unwrap();
    fs::write(fixture.path("tools/unproved.exit"), "1").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["not-proved", "build-failed"]);
    assert_eq!(report["feedback"][0], "error: a goal is open");
    assert_eq!(report["feedback"][1], "error: no such name");
    assert_eq!(fixture.rung("double"), Value::Null);
    // No test ran.
    assert_eq!(report["steps"].as_array().unwrap().len(), 2);

    fs::remove_file(fixture.path("tools/build.exit")).unwrap();
    assert_eq!(fixture.run(&["check"]).0, 0);
    fs::write(fixture.path("tools/build.exit"), "1").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["not-proved", "build-failed", "ratchet"]);
    assert_eq!(ruling(&report, "double"), "rung-lowered");
    assert_eq!(fixture.rung("double"), 3);
}

#[test]
fn a_port_whose_proofs_fail_can_still_build_and_agree() {
    let fixture = Fixture::new();
    fs::write(fixture.path("tools/build.exit"), "1").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["not-proved"]);
    assert_eq!(report["feedback"][0], "error: a goal is open");
    // It compiles with the proofs skipped, and its tests pass there.
    assert_eq!(
        report["steps"][1]["command"],
        "bazel build //counter:counter, with `proved = False`"
    );
    assert_eq!(fixture.rung("double"), 1);
    assert_eq!(fixture.rung("Counter::new"), 1);
    let (_, next) = fixture.run(&["next"]);
    assert_eq!(next["next"][0]["blocker"], "not-proved");
    // The rules are changed in the referee's copy, and not in the port.
    let port = fs::read_to_string(fixture.path("port/counter/BUILD.bazel")).unwrap();
    assert!(!port.contains("proved"));
    let copy = fs::read_to_string(fixture.path("home/ws/counter/BUILD.bazel")).unwrap();
    assert!(copy.contains("rattle_library(proved = False, name = \"counter\")"));
    assert!(copy.contains("rattle_test(proved = False, name = \"counter_test\""));

    // Its tests fail there: it builds, and no more.
    let fixture = Fixture::new();
    fs::write(fixture.path("tools/build.exit"), "1").unwrap();
    fs::write(fixture.path("tools/test.exit"), "3").unwrap();
    let (_, report) = fixture.run(&["check"]);
    assert_eq!(codes(&report), ["not-proved", "tests-failed"]);
    assert_eq!(fixture.rung("double"), 0);

    // Once the proofs pass, the units go on from where they were.
    fs::remove_file(fixture.path("tools/build.exit")).unwrap();
    fs::remove_file(fixture.path("tools/test.exit")).unwrap();
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("double"), 3);
}

#[test]
fn failed_tests_stop_at_the_first_rung() {
    let fixture = Fixture::new();
    fs::write(fixture.path("tools/test.exit"), "3").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["tests-failed"]);
    assert_eq!(fixture.rung("double"), 0);
}

#[test]
fn an_option_that_takes_a_proof_away_is_refused_before_any_build() {
    for option in [
        "proved = False",
        "axioms = [\"Prim.Axiom.lem\"]",
        "unproved = [\"m\"]",
    ] {
        let fixture = Fixture::new();
        fixture.edit(
            "port/counter/BUILD.bazel",
            "rattle_library(name = \"counter\")",
            &format!("rattle_library(name = \"counter\", {option})"),
        );
        let (status, report) = fixture.run(&["check"]);
        assert_eq!(status, 1, "{option}");
        assert_eq!(codes(&report), ["forbidden-build-option"], "{option}");
        assert!(!fixture.path("tools/calls").exists(), "{option}");
        assert_eq!(fixture.rung("double"), Value::Null, "{option}");
    }
}

#[test]
fn the_word_in_a_bazel_comment_is_no_option() {
    let fixture = Fixture::new();
    fixture.edit(
        "port/counter/BUILD.bazel",
        "rattle_test(",
        "# every function here is proved\nrattle_test(",
    );
    assert_eq!(fixture.run(&["check"]).0, 0);
}

#[test]
fn the_referee_sets_how_long_each_test_may_take() {
    let fixture = Fixture::bare();
    assert_eq!(
        fixture
            .init(&["--test-seconds", "45", "--run-seconds", "900"])
            .0,
        0
    );
    assert_eq!(fixture.run(&["check"]).0, 0);
    let calls = fs::read_to_string(fixture.path("tools/calls")).unwrap();
    let test = calls.lines().find(|call| call.starts_with("test")).unwrap();
    assert!(test.contains(" --test_arg=45 "), "{test}");
    assert!(test.contains(" --test_timeout=900 "), "{test}");

    // Without it, the port's build files say, as before.
    let fixture = Fixture::new();
    fixture.edit(
        "port/counter/BUILD.bazel",
        "rattle_test(name = \"counter_test\",",
        "rattle_test(name = \"counter_test\", args = [\"600\"],",
    );
    assert_eq!(fixture.run(&["check"]).0, 0);
    let calls = fs::read_to_string(fixture.path("tools/calls")).unwrap();
    assert!(!calls.contains("--test_arg"), "{calls}");
    assert!(!calls.contains("--test_timeout"), "{calls}");
}

#[test]
fn a_port_may_not_set_the_time_that_the_referee_sets() {
    let fixture = Fixture::bare();
    assert_eq!(fixture.init(&["--test-seconds", "45"]).0, 0);
    fixture.edit(
        "port/counter/BUILD.bazel",
        "rattle_test(name = \"counter_test\",",
        "rattle_test(name = \"counter_test\", args = [\"600\"],",
    );
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["forbidden-build-option"]);
    assert!(!fixture.path("tools/calls").exists());
    assert_eq!(fixture.rung("double"), Value::Null);
    assert_eq!(fixture.init(&["--test-seconds", "0"]).0, 2);
}

#[test]
fn a_contract_that_the_task_fixes_needs_no_accept() {
    let fixture = Fixture::bare();
    fs::write(
        fixture.path("fixed.json"),
        r#"{"files": ["specs/Lib.antt"],
            "units": {"Counter::bump": ["result ≡ specs.next self.old.value"],
                      "Counter::new": ["result.value ≡ 1"]}}"#,
    )
    .unwrap();
    let fixed = fixture.path("fixed.json");
    assert_eq!(fixture.init(&["--contracts", fixed.to_str().unwrap()]).0, 0);
    assert_eq!(fixture.run(&["check"]).0, 0);
    // Its clause is there, word for word but for the spaces: accepted by the task.
    assert_eq!(fixture.rung("Counter::bump"), 4);
    // Its clause is not: held back, and `next` shows the clause.
    assert_eq!(fixture.rung("Counter::new"), 3);
    assert_eq!(blocker(&fixture, "Counter::new"), "wrong-contract");
    let (_, next) = fixture.run(&["next"]);
    let shown: Vec<&Value> = next["next"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|unit| unit["unit"] == "Counter::new")
        .collect();
    assert_eq!(shown[0]["missing"][0], "result.value ≡ 1");
    // A unit that the task fixes nothing for still waits for a person.
    assert_eq!(blocker(&fixture, "double"), "no-contract");

    // A changed file of the task's: no fixed contract is accepted, and the
    // ratchet keeps the rung that was reached.
    fixture.edit("port/counter/specs/Lib.antt", "n + 1", "n + 2");
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert!(codes(&report).contains(&"fixed-spec-changed"));
    assert_eq!(fixture.rung("Counter::bump"), 4);
    let bump = report["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|unit| unit["unit"] == "Counter::bump")
        .unwrap();
    assert_eq!(bump["fixed"], false);
    assert_eq!(bump["ruling"], "rung-lowered");
}

#[test]
fn next_puts_a_missing_fixed_contract_first() {
    let fixture = Fixture::bare();
    fixture.edit(
        "port/counter/src/lib.rt",
        "pub fn double",
        "#[partial]\npub fn double",
    );
    fs::write(
        fixture.path("fixed.json"),
        r#"{"units": {"Counter::new": ["result.value ≡ 1"]}}"#,
    )
    .unwrap();
    let fixed = fixture.path("fixed.json");
    assert_eq!(fixture.init(&["--contracts", fixed.to_str().unwrap()]).0, 0);
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("double"), 2);
    assert_eq!(fixture.rung("Counter::new"), 3);
    // `double` is on a lower rung, but only `Counter::new` has a contract
    // that the task counts.
    let (_, next) = fixture.run(&["next"]);
    assert_eq!(next["next"][0]["unit"], "Counter::new");
    assert_eq!(next["next"][0]["missing"][0], "result.value ≡ 1");
    assert_eq!(next["next"][1]["unit"], "double");
}

#[test]
fn a_file_of_fixed_contracts_names_only_units_and_files_that_exist() {
    for text in [
        r#"{"units": {"nothing": ["⊤"]}}"#,
        r#"{"units": {"double": []}}"#,
        r#"{"files": ["specs/None.antt"], "units": {"double": ["⊤"]}}"#,
        r#"{"files": ["../outside"], "units": {"double": ["⊤"]}}"#,
        r#"{"units": {}}"#,
    ] {
        let fixture = Fixture::bare();
        fs::write(fixture.path("fixed.json"), text).unwrap();
        let fixed = fixture.path("fixed.json");
        assert_eq!(
            fixture.init(&["--contracts", fixed.to_str().unwrap()]).0,
            2,
            "{text}"
        );
    }
}

#[test]
fn a_changed_original_fails_the_check() {
    let fixture = Fixture::new();
    fixture.edit("original/src/lib.rs", "n * 2", "n * 3");
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["original-changed"]);
}

#[test]
fn what_is_not_ported_counts_as_missing_and_comes_first() {
    let fixture = Fixture::new();
    fixture.edit("port/counter/src/lib.rt", "pub fn double", "pub fn twice");
    let (status, _) = fixture.run(&["check"]);
    assert_eq!(status, 0);
    assert_eq!(fixture.rung("double"), Value::Null);
    let (_, next) = fixture.run(&["next"]);
    assert_eq!(next["next"][0]["unit"], "double");
    assert_eq!(next["next"][0]["blocker"], "not-ported");
    let (_, status) = fixture.run(&["status"]);
    assert_eq!(status["by_blocker"]["not-ported"], 1);
}

#[test]
fn the_rust_dialect_and_partial_functions_stop_at_safe() {
    let fixture = Fixture::new();
    fixture.edit(
        "port/counter/src/lib.rt",
        "pub fn double",
        "#[partial]\npub fn double",
    );
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("double"), 2);
    assert_eq!(fixture.rung("Counter::new"), 3);

    let fixture = Fixture::new();
    fixture.edit(
        "port/counter/src/lib.rt",
        "#![total]",
        "#![total]\n#![dialect(Rust)]",
    );
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("double"), 2);
    let (_, next) = fixture.run(&["next"]);
    assert_eq!(next["next"][0]["blocker"], "rust-dialect");
}

#[test]
fn every_check_leaves_a_receipt() {
    let fixture = Fixture::new();
    let (_, report) = fixture.run(&["check"]);
    let receipt: Value = serde_json::from_str(
        &fs::read_to_string(Path::new(report["receipt"].as_str().unwrap())).unwrap(),
    )
    .unwrap();
    assert_eq!(
        receipt["steps"][0]["command"],
        "bazel build //counter:counter"
    );
    assert_eq!(receipt["steps"][0]["exit"], 0);
    assert_eq!(receipt["port_digest"].as_str().unwrap().len(), 64);
    assert!(fixture.path("home/receipts/1.build.log").is_file());
}

#[test]
fn units_prints_a_rust_crates_public_functions() {
    let fixture = Fixture::bare();
    let (status, said) = fixture.run(&[
        "units",
        "--original",
        fixture.path("original").to_str().unwrap(),
        "--feature",
        "extra",
    ]);
    assert_eq!(status, 0);
    assert_eq!(
        said,
        serde_json::json!(["Counter::bump", "Counter::new", "double", "extra"])
    );
}

#[test]
fn the_units_can_come_from_a_file_with_the_ports_names() {
    // As for an original in C: its functions have other names than the port's.
    let fixture = Fixture::bare();
    let units = fixture.write(
        "held/units.json",
        r#"["double",
            {"unit": "counter_new", "port": "Counter::new"},
            {"unit": "counter_bump", "port": "Counter::bump"},
            "counter_reset"]"#,
    );
    let (status, said) = fixture.init(&["--units", &units]);
    assert_eq!(status, 0);
    assert_eq!(
        said["units"],
        serde_json::json!(["counter_bump", "counter_new", "counter_reset", "double"])
    );
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("counter_new"), 3);
    assert_eq!(fixture.rung("counter_bump"), 3);
    assert_eq!(fixture.rung("double"), 3);
    assert_eq!(fixture.rung("counter_reset"), Value::Null);
    // The port's own names are not units.
    assert_eq!(fixture.rung("Counter::new"), Value::Null);
    let (_, next) = fixture.run(&["next"]);
    assert_eq!(next["next"][0]["unit"], "counter_reset");
    assert_eq!(next["next"][0]["blocker"], "not-ported");
    assert_eq!(next["waiting_for_a_person"].as_array().unwrap().len(), 2);

    // A frozen contract is still found under the port's name.
    assert_eq!(fixture.run(&["accept", "counter_new"]).0, 0);
    assert_eq!(fixture.run(&["check"]).0, 0);
    assert_eq!(fixture.rung("counter_new"), 4);
    fixture.edit(
        "port/counter/src/lib.rt",
        "result.value ≡ 0",
        "result.value ≤ 9",
    );
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(ruling(&report, "counter_new"), "contract-changed");
}

#[test]
fn a_list_of_units_that_cannot_be_used_is_refused() {
    for (list, why) in [
        (r#"["double", "double"]"#, "twice"),
        (
            r#"["double", {"unit": "double", "port": "twice"}]"#,
            "twice",
        ),
        ("[]", "empty"),
        (r#"[""]"#, "empty name"),
        (r#"[{"unit": "double", "prot": "twice"}]"#, "units.json"),
    ] {
        let fixture = Fixture::bare();
        let units = fixture.write("held/units.json", list);
        let (status, said) = fixture.init(&["--units", &units]);
        assert_eq!(status, 2, "{list}");
        let message = said["error"]["message"].as_str().unwrap();
        assert!(message.contains(why), "{list}: {message}");
        assert!(!fixture.path("home/config.json").exists(), "{list}");
    }
}

#[test]
fn recorded_cases_become_tests_in_the_copy_and_not_in_the_port() {
    let fixture = Fixture::bare();
    let cases = fixture.write(
        "held/cases.json",
        r#"{"uses": ["crate::double", "crate::Counter"],
            "cases": [
              {"unit": "double", "run": "double(21)", "gives": "42"},
              {"unit": "double", "run": "double(0)", "gives": "0"},
              {"unit": "Counter::bump", "run": "{ let mut c = Counter::new(); c.bump() }", "gives": "1"},
              {"run": "double(double(1))", "gives": "4"}
            ]}"#,
    );
    let (status, _) = fixture.init(&["--cases", &cases]);
    assert_eq!(status, 0);
    // Known before any check, since the cases are the referee's own.
    let (_, said) = fixture.run(&["status"]);
    assert_eq!(said["with_cases"], 2);
    assert_eq!(fixture.run(&["check"]).0, 0);
    let port = fs::read_to_string(fixture.path("port/counter/src/lib.rt")).unwrap();
    assert!(!port.contains("sistrum_cases"));
    let copy = fs::read_to_string(fixture.path("home/ws/counter/src/lib.rt")).unwrap();
    assert!(copy.contains("held_out_marker"));
    assert!(copy.contains("mod sistrum_cases_1 {"));
    assert!(copy.contains("use crate::Counter;"));
    assert!(
        copy.contains("fn case_2_double() {\n        let ran = double(0);\n        let gave = 0;")
    );
    assert!(copy.contains("fn case_3_counter_bump()"));
    assert!(copy.contains("fn case_4()"));
    let ledger: Value =
        serde_json::from_str(&fs::read_to_string(fixture.path("home/ledger.json")).unwrap())
            .unwrap();
    assert_eq!(ledger["units"]["double"]["cases"], 2);
    assert_eq!(ledger["units"]["Counter::bump"]["cases"], 1);
    assert_eq!(ledger["units"]["Counter::new"]["cases"], Value::Null);
}

#[test]
fn a_case_for_a_unit_that_is_not_listed_is_refused() {
    let fixture = Fixture::bare();
    let cases = fixture.write(
        "held/cases.json",
        r#"{"cases": [{"unit": "triple", "run": "triple(1)", "gives": "3"}]}"#,
    );
    let (status, said) = fixture.init(&["--cases", &cases]);
    assert_eq!(status, 2);
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap()
            .contains("`triple`, which is not a unit")
    );
}

#[test]
fn a_case_waits_until_the_units_that_it_calls_are_ported() {
    let fixture = Fixture::bare();
    fixture.edit("port/counter/src/lib.rt", "pub fn double", "pub fn twice");
    let cases = fixture.write(
        "held/cases.json",
        r#"{"cases": [
              {"unit": "double", "run": "crate::double(21)", "gives": "42"},
              {"unit": "Counter::bump", "needs": ["Counter::new"],
               "run": "{ let mut c = crate::Counter::new(); c.bump() }", "gives": "1"},
              {"unit": "Counter::new", "needs": ["double"],
               "run": "crate::double(crate::Counter::new().value)", "gives": "0"}
            ]}"#,
    );
    assert_eq!(fixture.init(&["--cases", &cases]).0, 0);
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 0);
    assert_eq!(report["cases_run"], 1);
    assert_eq!(report["cases_left_out"], 2);
    let copy = fs::read_to_string(fixture.path("home/ws/counter/src/lib.rt")).unwrap();
    // Each case keeps its number, whichever of them run.
    assert!(copy.contains("fn case_2_counter_bump()"));
    assert!(!copy.contains("fn case_1_double()"));
    assert!(!copy.contains("fn case_3_counter_new()"));

    fixture.edit("port/counter/src/lib.rt", "pub fn twice", "pub fn double");
    let (_, report) = fixture.run(&["check"]);
    assert_eq!(report["cases_run"], 3);
    assert_eq!(report["cases_left_out"], 0);
}

/// A referee with four recorded cases: two for `double`, one for
/// `Counter::bump`, and one for no unit. It has a held-out module too.
fn with_cases() -> Fixture {
    cases_and(true)
}

fn cases_and(held_out: bool) -> Fixture {
    let fixture = Fixture::bare();
    let cases = fixture.write(
        "held/cases.json",
        r#"{"cases": [
              {"unit": "double", "run": "crate::double(21)", "gives": "42"},
              {"unit": "double", "run": "crate::double(0)", "gives": "0"},
              {"unit": "Counter::bump", "needs": ["Counter::new"],
               "run": "{ let mut c = crate::Counter::new(); c.bump() }", "gives": "1"},
              {"run": "crate::double(crate::double(1))", "gives": "4"}
            ]}"#,
    );
    assert_eq!(fixture.init_with(held_out, &["--cases", &cases]).0, 0);
    fixture
}

fn blocker(fixture: &Fixture, unit: &str) -> String {
    let ledger: Value =
        serde_json::from_str(&fs::read_to_string(fixture.path("home/ledger.json")).unwrap())
            .unwrap();
    ledger["units"][unit]["blocker"]
        .as_str()
        .unwrap()
        .to_string()
}

const PASSING: &str = "ok      counter::sistrum_cases_1::case_1_double\n\
                       ok      counter::sistrum_cases_1::case_2_double\n\
                       ok      counter::sistrum_cases_1::case_3_counter_bump\n\
                       ok      counter::sistrum_cases_1::case_4\n\
                       ok      counter::tests::mine\n";

#[test]
fn a_failing_case_is_laid_on_its_unit_alone() {
    let fixture = with_cases();
    fs::write(fixture.path("tools/test.exit"), "3").unwrap();
    fs::write(
        fixture.path("tools/test.out"),
        PASSING.replace(
            "ok      counter::sistrum_cases_1::case_2_double",
            "FAILED  counter::sistrum_cases_1::case_2_double: panicked",
        ),
    )
    .unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["tests-failed"]);
    assert_eq!(
        report["failures"][0]["message"],
        "recorded cases fail for 1 unit(s): double"
    );
    assert_eq!(fixture.rung("double"), 0);
    assert_eq!(blocker(&fixture, "double"), "cases-failed");
    let double = report["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|unit| unit["unit"] == "double")
        .unwrap();
    assert_eq!(double["cases_failed"], 1);
    // The other units are as far as they would be with every test passing.
    assert_eq!(fixture.rung("Counter::bump"), 3);
    assert_eq!(fixture.rung("Counter::new"), 3);
}

#[test]
fn a_case_that_does_not_compile_fails_its_unit_alone() {
    let fixture = with_cases();
    fs::write(fixture.path("tools/uncompiled"), "c.bump()").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["tests-failed"]);
    assert_eq!(
        report["failures"][0]["message"],
        "recorded cases fail for 1 unit(s): Counter::bump. 1 of them do not compile against the port"
    );
    assert_eq!(blocker(&fixture, "Counter::bump"), "cases-failed");
    assert_eq!(fixture.rung("double"), 3);
    assert_eq!(fixture.rung("Counter::new"), 3);
    // The tests ran twice, the second time without that case.
    let calls = fs::read_to_string(fixture.path("tools/calls")).unwrap();
    assert_eq!(
        calls
            .lines()
            .filter(|call| call.starts_with("test"))
            .count(),
        2
    );
    assert!(fixture.path("home/receipts/1.test.1.log").is_file());
    // What the agent is shown includes the error.
    assert!(
        report["feedback"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line.as_str().unwrap().contains("can't be dropped"))
    );

    // An error in the port's own code is not the cases': every unit fails, as before.
    let fixture = with_cases();
    fs::write(fixture.path("tools/uncompiled"), "nor is this").unwrap();
    assert_eq!(fixture.run(&["check"]).0, 1);
    assert_eq!(blocker(&fixture, "double"), "tests-failed");
    let calls = fs::read_to_string(fixture.path("tools/calls")).unwrap();
    assert_eq!(
        calls
            .lines()
            .filter(|call| call.starts_with("test"))
            .count(),
        1
    );
}

#[test]
fn a_failure_that_the_referee_cannot_place_is_laid_on_every_unit() {
    let failed_case = PASSING.replace(
        "ok      counter::sistrum_cases_1::case_2_double",
        "FAILED  counter::sistrum_cases_1::case_2_double: panicked",
    );
    for (why, log) in [
        (
            "another test fails, which may be held out",
            failed_case.replace(
                "ok      counter::tests::mine",
                "FAILED  counter::tests::mine: panicked",
            ),
        ),
        (
            "the run was stopped",
            format!("{failed_case}-- Test timed out at 2026-12-19 22:28:43 UTC --\n"),
        ),
        (
            "a case has no line",
            failed_case.replace("ok      counter::sistrum_cases_1::case_4\n", ""),
        ),
        (
            "a case without a unit fails",
            PASSING.replace(
                "ok      counter::sistrum_cases_1::case_4",
                "FAILED  counter::sistrum_cases_1::case_4: panicked",
            ),
        ),
        (
            "a case is said to pass twice",
            format!("{failed_case}ok      counter::sistrum_cases_1::case_4\n"),
        ),
        (
            "a case is named that did not run",
            format!("{failed_case}ok      counter::sistrum_cases_1::case_9_double\n"),
        ),
        ("nothing is said to fail", PASSING.to_string()),
        ("there is no log", String::new()),
    ] {
        let fixture = with_cases();
        fs::write(fixture.path("tools/test.exit"), "3").unwrap();
        fs::write(fixture.path("tools/test.out"), log).unwrap();
        let (status, report) = fixture.run(&["check"]);
        assert_eq!(status, 1, "{why}");
        assert_eq!(codes(&report), ["tests-failed"], "{why}");
        // The report still names the unit whose case failed, where one did.
        let message = report["failures"][0]["message"].as_str().unwrap();
        assert_eq!(
            message.starts_with(
                "recorded cases fail for 1 unit(s): double. The recorded cases do not"
            ),
            log_names_double(why),
            "{why}: {message}"
        );
        for unit in ["double", "Counter::bump", "Counter::new"] {
            assert_eq!(fixture.rung(unit), 0, "{why}: {unit}");
            assert_eq!(blocker(&fixture, unit), "tests-failed", "{why}: {unit}");
        }
    }
}

#[test]
fn a_line_that_says_a_failed_case_passed_changes_nothing() {
    // A test of the port can print what it likes into the same log.
    let fixture = with_cases();
    fs::write(fixture.path("tools/test.exit"), "3").unwrap();
    fs::write(
        fixture.path("tools/test.out"),
        format!(
            "{}ok      counter::sistrum_cases_1::case_2_double\n",
            PASSING.replace(
                "ok      counter::sistrum_cases_1::case_2_double",
                "FAILED  counter::sistrum_cases_1::case_2_double: panicked",
            )
        ),
    )
    .unwrap();
    assert_eq!(fixture.run(&["check"]).0, 1);
    assert_eq!(fixture.rung("double"), 0);
    assert_eq!(blocker(&fixture, "double"), "cases-failed");
}

/// Whether the log of that scenario has a failing case of `double`.
fn log_names_double(why: &str) -> bool {
    !matches!(
        why,
        "a case without a unit fails" | "nothing is said to fail" | "there is no log"
    )
}

#[test]
fn a_unit_with_recorded_cases_is_judged_by_them_when_the_ports_own_tests_fail() {
    // No held-out module here, so a failing test that is no case is the port's own.
    let fixture = cases_and(false);
    fs::write(fixture.path("tools/test.exit"), "3").unwrap();
    fs::write(
        fixture.path("tools/test.out"),
        PASSING
            .replace(
                "ok      counter::sistrum_cases_1::case_2_double",
                "FAILED  counter::sistrum_cases_1::case_2_double: panicked",
            )
            .replace(
                "ok      counter::tests::mine",
                "FAILED  counter::tests::mine: panicked",
            ),
    )
    .unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(
        report["failures"][0]["message"],
        "recorded cases fail for 1 unit(s): double. Other tests fail too, so a unit with no recorded case is not taken to agree"
    );
    // Its case failed.
    assert_eq!(fixture.rung("double"), 0);
    assert_eq!(blocker(&fixture, "double"), "cases-failed");
    // Its case passed, and that is the referee's evidence for it.
    assert_eq!(fixture.rung("Counter::bump"), 3);
    // It has no case, and a test failed that might be about it.
    assert_eq!(fixture.rung("Counter::new"), 0);
    assert_eq!(blocker(&fixture, "Counter::new"), "tests-failed");

    // Only the port's own test fails: the units with cases still agree.
    let fixture = cases_and(false);
    fs::write(fixture.path("tools/test.exit"), "3").unwrap();
    fs::write(
        fixture.path("tools/test.out"),
        PASSING.replace(
            "ok      counter::tests::mine",
            "FAILED  counter::tests::mine: panicked",
        ),
    )
    .unwrap();
    assert_eq!(fixture.run(&["check"]).0, 1);
    assert_eq!(fixture.rung("double"), 3);
    assert_eq!(fixture.rung("Counter::bump"), 3);
    assert_eq!(fixture.rung("Counter::new"), 0);
}
