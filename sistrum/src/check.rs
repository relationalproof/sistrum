//! `sistrum check`: build a clean copy of the port, see what each unit has
//! reached, and let the ratchet decide whether the ledger may take it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sistrum_core::{Digest, Entry, Ruling, Rung, rule};

use crate::cases;
use crate::ladder::{Blocker, Build, reached};
use crate::scan::{Function, scan_crate};
use crate::store::{self, Config};

/// One thing that a check found wrong. The codes are part of the interface.
#[derive(Serialize, Clone)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
}

/// One command that the check ran.
#[derive(Serialize, Clone)]
pub struct Step {
    pub command: String,
    pub exit: i32,
    pub milliseconds: u128,
    pub log: PathBuf,
}

/// What the check decided for one unit.
#[derive(Serialize, Clone)]
pub struct UnitReport {
    pub unit: String,
    pub was: Option<u8>,
    pub rung: Option<u8>,
    pub blocker: &'static str,
    pub ruling: &'static str,
}

/// The whole result, which is also the receipt that is kept.
#[derive(Serialize)]
pub struct Report {
    pub passed: bool,
    pub ledger_updated: bool,
    pub failures: Vec<Failure>,
    pub steps: Vec<Step>,
    /// The lines of the logs that say what is open.
    pub feedback: Vec<String>,
    pub units: Vec<UnitReport>,
    /// The recorded cases that ran, and those left out because the port
    /// lacks a unit that they call.
    pub cases_run: usize,
    pub cases_left_out: usize,
    pub seconds_since_epoch: u64,
    pub original_digest: String,
    pub port_digest: String,
    pub rattle_commit: Option<String>,
    pub compiler_sha256: Option<String>,
    pub receipt: PathBuf,
}

/// The words in a Bazel file that take a proof away.
const FORBIDDEN: [&str; 3] = ["proved", "unproved", "axioms"];

/// Runs the check. `Err` means that it could not run at all.
pub fn check(home: &Path) -> Result<Report, String> {
    let config = store::read_config(home)?;
    let mut ledger = store::read_ledger(home)?;
    let mut failures = Vec::new();

    let (rattle_commit, compiler_sha256) = toolchain(&config)?;

    let original_digest = store::hex(&store::sha256_tree(&config.original)?);
    if original_digest != config.original_digest {
        failures.push(Failure {
            code: "original-changed",
            message: "the original crate is not what `sistrum init` read".to_string(),
        });
    }

    let package = config.port.join(&config.package);
    if !package.is_dir() {
        return Err(format!(
            "{}: the port has no such package",
            package.display()
        ));
    }
    let port_digest = store::hex(&store::sha256_tree(&package)?);
    let forbidden = forbidden_options(&package)?;
    for (file, word) in &forbidden {
        failures.push(Failure {
            code: "forbidden-build-option",
            message: format!("{}: `{word}` takes a proof away", file.display()),
        });
    }

    // A clean copy, in a workspace that only the referee writes.
    let workspace = home.join("ws");
    let copy = workspace.join(&config.package);
    if copy.exists() {
        fs::remove_dir_all(&copy).map_err(|error| format!("{}: {error}", copy.display()))?;
    }
    fs::create_dir_all(&copy).map_err(|error| format!("{}: {error}", copy.display()))?;
    store::copy_tree(&package, &copy)?;
    write_workspace(&config, &workspace)?;

    let root = ["src/lib.rt", "src/lib.rs"]
        .iter()
        .map(|name| copy.join(name))
        .find(|path| path.is_file());
    let found = match &root {
        Some(root) => scan_crate(root, &[])?.functions,
        None => {
            failures.push(Failure {
                code: "no-root",
                message: format!("{}: no `src/lib.rt` or `src/lib.rs`", package.display()),
            });
            Vec::new()
        }
    };
    let specs = copy.join("specs");
    let specs_digest = if specs.is_dir() {
        store::sha256_tree(&specs)?
    } else {
        [0; 32]
    };

    // The recorded cases are read even when there is nothing to add them to,
    // so that the ledger says which units have any.
    let mut recorded = Vec::new();
    let mut case_counts = std::collections::BTreeMap::new();
    for path in &config.cases {
        let cases = cases::read(path, &config.units)?;
        cases.count_into(&mut case_counts);
        recorded.push(cases);
    }

    // What the referee holds goes into the copy and never into the port, and
    // only after the library is built: the proved build is of the port as it
    // is, and a held-out test that the port cannot compile yet fails the
    // tests, not the build.
    let ported = |unit: &str| {
        let in_port = config.names.get(unit).map_or(unit, String::as_str);
        found
            .iter()
            .any(|function| function.of_trait.is_none() && function.unit() == in_port)
    };
    let mut held = String::new();
    for path in &config.held_out {
        held.push('\n');
        held.push_str(
            &fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?,
        );
    }
    let mut cases_run = 0;
    for (at, cases) in recorded.iter().enumerate() {
        let (module, ready) = cases.module(at + 1, &ported);
        held.push_str(&module.unwrap_or_default());
        cases_run += ready;
    }
    let cases_left_out = recorded
        .iter()
        .map(|cases| cases.cases.len())
        .sum::<usize>()
        - cases_run;

    let number = ledger.checks + 1;
    let receipts = home.join("receipts");
    fs::create_dir_all(&receipts).map_err(|error| format!("{}: {error}", receipts.display()))?;
    let mut steps = Vec::new();
    let mut feedback = Vec::new();
    let mut build = Build {
        proved: false,
        agrees: false,
    };
    if root.is_some() && forbidden.is_empty() {
        let library = format!("//{}:{}", config.package, config.library);
        let step = run(
            &config,
            &workspace,
            &["build", &library],
            &receipts.join(format!("{number}.build.log")),
        )?;
        build.proved = step.exit == 0;
        if !build.proved {
            failures.push(Failure {
                code: "build-failed",
                message: format!("`{}` exited with {}", step.command, step.exit),
            });
            feedback.extend(telling_lines(&step.log, &["error", "    goal", "  -->"]));
        }
        steps.push(step);
        match (&config.test, build.proved) {
            (Some(test), true) => {
                if let Some(root) = &root {
                    let mut text = fs::read_to_string(root)
                        .map_err(|error| format!("{}: {error}", root.display()))?;
                    text.push_str(&held);
                    fs::write(root, text)
                        .map_err(|error| format!("{}: {error}", root.display()))?;
                }
                let test = format!("//{}:{test}", config.package);
                let step = run(
                    &config,
                    &workspace,
                    &[
                        "test",
                        "--nocache_test_results",
                        "--test_output=errors",
                        &test,
                    ],
                    &receipts.join(format!("{number}.test.log")),
                )?;
                build.agrees = step.exit == 0;
                if !build.agrees {
                    failures.push(Failure {
                        code: "tests-failed",
                        message: format!("`{}` exited with {}", step.command, step.exit),
                    });
                    feedback.extend(telling_lines(
                        &step.log,
                        &["FAILED", "error", "    goal", "  -->"],
                    ));
                }
                steps.push(step);
            }
            (None, true) => failures.push(Failure {
                code: "no-tests",
                message: "the port has no test target, so nothing shows that it agrees".to_string(),
            }),
            _ => {}
        }
    }

    // Each unit: what it reached, and whether the ratchet allows it.
    let mut units = Vec::new();
    let mut refused = 0;
    let mut next = ledger.units.clone();
    for name in &config.units {
        let old = ledger.units.get(name).cloned().unwrap_or_default();
        // The unit is looked for in the port under the port's name for it.
        let in_port = config.names.get(name).unwrap_or(name);
        let matches: Vec<&Function> = found
            .iter()
            .filter(|function| function.of_trait.is_none() && &function.unit() == in_port)
            .collect();
        let function = weakest(&matches);
        let contract = contract_digest(&matches, &specs_digest);
        let accepted = old.contract.as_deref().and_then(store::from_hex);
        let (rung, blocker) = reached(build, function.as_ref(), contract, accepted);
        // A unit whose accepted contract was replaced by another is as far
        // up as before, with a different contract: the ratchet then says
        // that the contract changed, and not that a rung was lost.
        let claimed = if accepted.is_some() && blocker == Blocker::NotAccepted {
            Some(Rung::Contracted)
        } else {
            rung
        };
        let ruling = rule(
            Entry {
                rung: old.rung.and_then(Rung::from_number),
                contract: accepted,
            },
            Entry {
                rung: claimed,
                contract: if accepted.is_some() { contract } else { None },
            },
        );
        let ruling_word = match ruling {
            Ruling::Allowed => "allowed",
            Ruling::RungLowered => "rung-lowered",
            Ruling::ContractChanged => "contract-changed",
        };
        if !ruling.is_allowed() {
            refused += 1;
        }
        let entry = next.entry(name.clone()).or_default();
        entry.proposed = contract.as_ref().map(store::hex);
        entry.cases = case_counts.get(name).copied().unwrap_or(0);
        if ruling.is_allowed() {
            entry.rung = rung.map(Rung::number);
            entry.blocker = blocker.code().to_string();
            entry.at = function.as_ref().map(|function| {
                format!(
                    "{}:{}",
                    relative(&function.file, &copy).display(),
                    function.line
                )
            });
        }
        units.push(UnitReport {
            unit: name.clone(),
            was: old.rung,
            rung: rung.map(Rung::number),
            blocker: if matches.len() > 1 && blocker == Blocker::Nothing {
                "ambiguous"
            } else {
                blocker.code()
            },
            ruling: ruling_word,
        });
    }
    if refused > 0 {
        failures.push(Failure {
            code: "ratchet",
            message: format!(
                "{refused} unit(s) would lose a rung or change an accepted contract; their entries are kept as they were"
            ),
        });
    }

    let passed = failures.is_empty();
    ledger.units = next;
    ledger.checks = number;
    ledger.last_passed = Some(passed);
    ledger.version = 1;
    store::write_json(&store::ledger_path(home), &ledger)?;

    let receipt = receipts.join(format!("{number}.json"));
    let report = Report {
        passed,
        ledger_updated: true,
        failures,
        steps,
        feedback,
        units,
        cases_run,
        cases_left_out,
        seconds_since_epoch: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|time| time.as_secs())
            .unwrap_or(0),
        original_digest,
        port_digest,
        rattle_commit,
        compiler_sha256,
        receipt: receipt.clone(),
    };
    store::write_json(&receipt, &report)?;
    Ok(report)
}

/// The Rattle commit and the compiler's digest. If the configuration pins
/// them and they differ, the check cannot run.
fn toolchain(config: &Config) -> Result<(Option<String>, Option<String>), String> {
    let commit = Command::new("git")
        .arg("-C")
        .arg(&config.rattle)
        .args(["rev-parse", "HEAD"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
    let compiler = config.rattle.join("build/rattle");
    let digest = if compiler.is_file() {
        Some(store::hex(&store::sha256_file(&compiler)?))
    } else {
        None
    };
    if let Some(pinned) = &config.rattle_commit
        && commit.as_ref() != Some(pinned)
    {
        return Err(format!(
            "Rattle is at {}, and the referee is pinned to {pinned}",
            commit.as_deref().unwrap_or("no commit")
        ));
    }
    if let Some(pinned) = &config.compiler_sha256
        && digest.as_ref() != Some(pinned)
    {
        return Err(format!(
            "{} is not the compiler that the referee is pinned to",
            compiler.display()
        ));
    }
    Ok((commit, digest))
}

/// Each forbidden word in the package's Bazel files, with its file.
fn forbidden_options(package: &Path) -> Result<Vec<(PathBuf, &'static str)>, String> {
    let mut found = Vec::new();
    for file in store::files_under(package)? {
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string());
        if !matches!(name.as_deref(), Some("BUILD.bazel" | "BUILD"))
            && file.extension().is_none_or(|extension| extension != "bzl")
        {
            continue;
        }
        let text = fs::read_to_string(package.join(&file))
            .map_err(|error| format!("{}: {error}", file.display()))?;
        for line in text.lines() {
            let code = line.split('#').next().unwrap_or("");
            for word in code.split(|c: char| !c.is_alphanumeric() && c != '_') {
                if let Some(forbidden) = FORBIDDEN.iter().find(|forbidden| **forbidden == word)
                    && !found.contains(&(file.clone(), *forbidden))
                {
                    found.push((file.clone(), *forbidden));
                }
            }
        }
    }
    Ok(found)
}

/// The referee's own Bazel module around the copy.
fn write_workspace(config: &Config, workspace: &Path) -> Result<(), String> {
    let module = format!(
        "module(name = \"sistrum_referee\")\n\nbazel_dep(name = \"rattle\")\nlocal_path_override(\n    module_name = \"rattle\",\n    path = \"{}\",\n)\n",
        config.rattle.display()
    );
    let mut options = format!(
        "build --incompatible_strict_action_env\nbuild --sandbox_default_allow_network=false\nbuild --jobs={}\n",
        config.jobs
    );
    if let Some(cache) = &config.disk_cache {
        options.push_str(&format!("build --disk_cache={}\n", cache.display()));
    }
    fs::write(workspace.join("MODULE.bazel"), module).map_err(|error| error.to_string())?;
    fs::write(workspace.join(".bazelrc"), options).map_err(|error| error.to_string())?;
    let version = config.rattle.join("tests/outside/.bazelversion");
    if version.is_file() {
        fs::copy(&version, workspace.join(".bazelversion")).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Runs Bazel in the referee's workspace, with its output in a log.
fn run(config: &Config, workspace: &Path, arguments: &[&str], log: &Path) -> Result<Step, String> {
    let program = config
        .bazel
        .clone()
        .unwrap_or_else(|| config.rattle.join("build/bazel"));
    let output = fs::File::create(log).map_err(|error| format!("{}: {error}", log.display()))?;
    let errors = output.try_clone().map_err(|error| error.to_string())?;
    let started = Instant::now();
    let status = Command::new(&program)
        .args(arguments)
        .current_dir(workspace)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .status()
        .map_err(|error| format!("{}: {error}", program.display()))?;
    Ok(Step {
        command: format!("bazel {}", arguments.join(" ")),
        // A command that a signal ended has no exit status.
        exit: status.code().unwrap_or(-1),
        milliseconds: started.elapsed().as_millis(),
        log: log.to_path_buf(),
    })
}

/// The lines of a log that start with one of `starts`, up to forty.
fn telling_lines(log: &Path, starts: &[&str]) -> Vec<String> {
    let text = fs::read_to_string(log).unwrap_or_default();
    text.lines()
        .filter(|line| starts.iter().any(|start| line.starts_with(start)))
        .take(40)
        .map(|line| line.chars().take(400).collect())
        .collect()
}

/// When a name is found more than once, what all of them have in common: a
/// unit is total only if each is, and in the Rust dialect if any is.
fn weakest(matches: &[&Function]) -> Option<Function> {
    let mut function = (*matches.first()?).clone();
    function.total = matches.iter().all(|other| other.total);
    function.rust_dialect = matches.iter().any(|other| other.rust_dialect);
    Some(function)
}

/// The digest of a unit's contract: its signature, its clauses, and the
/// whole of `specs/`, which the clauses name. Nothing if it ensures nothing.
fn contract_digest(matches: &[&Function], specs: &Digest) -> Option<Digest> {
    if matches.is_empty() || !matches.iter().all(|function| function.has_ensures()) {
        return None;
    }
    let mut text = String::new();
    for function in matches {
        text.push_str(&function.signature);
        text.push('\n');
        for clause in &function.clauses {
            text.push_str(&format!(
                "{} {} {{ {} }}\n",
                clause.keyword, clause.label, clause.text
            ));
        }
    }
    text.push_str(&store::hex(specs));
    Some(store::sha256(text.as_bytes()))
}

fn relative(path: &Path, base: &Path) -> PathBuf {
    path.strip_prefix(base).unwrap_or(path).to_path_buf()
}
