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
/// A test fails unless the referee's held-out module is in the copy.
const BAZEL: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$@" >> "$here/calls"
case "$1" in
  build) echo "error: a goal is open"; exit "$(cat "$here/build.exit" 2>/dev/null || echo 0)" ;;
  test) grep -q held_out_marker counter/src/lib.rt || exit 7
        exit "$(cat "$here/test.exit" 2>/dev/null || echo 0)" ;;
esac
"#;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    folder: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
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
        let fixture = Fixture { folder };
        let (status, _) = fixture.run(&[
            "init",
            "--original",
            fixture.path("original").to_str().unwrap(),
            "--port",
            fixture.path("port").to_str().unwrap(),
            "--package",
            "counter",
            "--library",
            "counter",
            "--test",
            "counter_test",
            "--rattle",
            fixture.path("rattle").to_str().unwrap(),
            "--held-out",
            fixture.path("held/agreement.rt").to_str().unwrap(),
            "--bazel",
            fixture.path("tools/bazel").to_str().unwrap(),
        ]);
        assert_eq!(status, 0);
        fixture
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
    // The script fails a test run whose copy lacks the held-out module.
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
fn a_failed_build_gives_no_rung_and_takes_none_away() {
    let fixture = Fixture::new();
    fs::write(fixture.path("tools/build.exit"), "1").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["build-failed"]);
    assert_eq!(report["feedback"][0], "error: a goal is open");
    assert_eq!(fixture.rung("double"), Value::Null);

    fs::remove_file(fixture.path("tools/build.exit")).unwrap();
    assert_eq!(fixture.run(&["check"]).0, 0);
    fs::write(fixture.path("tools/build.exit"), "1").unwrap();
    let (status, report) = fixture.run(&["check"]);
    assert_eq!(status, 1);
    assert_eq!(codes(&report), ["build-failed", "ratchet"]);
    assert_eq!(ruling(&report, "double"), "rung-lowered");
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
