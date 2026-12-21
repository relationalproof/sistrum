//! `sistrum check`: build a clean copy of the port, see what each unit has
//! reached, and let the ratchet decide whether the ledger may take it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sistrum_core::{Digest, Entry, Ruling, Rung, rule};

use crate::cases;
use crate::ladder::{Agreement, Blocker, Build, reached};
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
    /// How many of the unit's recorded cases failed, when the tests failed
    /// and the cases say which units are the cause.
    pub cases_failed: usize,
    /// For a unit whose contract the task fixes: whether the port carries
    /// it, with the task's files of `specs/` as they were.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<bool>,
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

/// The word in a Bazel file that sets how long each test may take.
const SETS_THE_TIME: &str = "args";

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
    let mut words = FORBIDDEN.to_vec();
    if config.test_seconds.is_some() {
        words.push(SETS_THE_TIME);
    }
    let forbidden = forbidden_options(&package, &words)?;
    for (file, word) in &forbidden {
        let why = if *word == SETS_THE_TIME {
            "sets how long a test may take, which the referee sets"
        } else {
            "takes a proof away"
        };
        failures.push(Failure {
            code: "forbidden-build-option",
            message: format!("{}: `{word}` {why}", file.display()),
        });
    }
    let changed_specs = config.fixed.changed_files(&package);
    for file in &changed_specs {
        failures.push(Failure {
            code: "fixed-spec-changed",
            message: format!(
                "{file} is not the file that the task gave, so no contract that the task fixes is accepted"
            ),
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
    let mut case_counts = BTreeMap::new();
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
    let ready: Vec<Vec<usize>> = recorded.iter().map(|cases| cases.ready(&ported)).collect();
    let rust_root = root
        .as_ref()
        .is_some_and(|root| root.extension().is_some_and(|extension| extension == "rs"));
    let held_out_text = held;
    // Counted once the tests have run.
    let mut cases_run = 0;
    let mut cases_left_out = 0;

    let number = ledger.checks + 1;
    let receipts = home.join("receipts");
    fs::create_dir_all(&receipts).map_err(|error| format!("{}: {error}", receipts.display()))?;
    let mut steps = Vec::new();
    let mut feedback = Vec::new();
    let mut build = Build {
        compiles: false,
        proved: false,
    };
    // Until the tests have run and passed, no unit is known to agree.
    let mut agreement = Agreements::none();
    if root.is_some() && forbidden.is_empty() {
        let library = format!("//{}:{}", config.package, config.library);
        let step = run(
            &config,
            &workspace,
            &["build", &library],
            "",
            &receipts.join(format!("{number}.build.log")),
        )?;
        build.proved = step.exit == 0;
        build.compiles = build.proved;
        if !build.proved {
            failures.push(Failure {
                code: "not-proved",
                message: format!("`{}` exited with {}", step.command, step.exit),
            });
            feedback.extend(telling_lines(&step.log, &["error", "    goal", "  -->"]));
        }
        steps.push(step);
        // Without a proved build, the same sources with their proofs skipped
        // still show whether the port compiles and whether it agrees. The
        // rules are changed in the referee's copy only.
        let skipped = if build.proved {
            ""
        } else {
            skip_proofs(&copy)?;
            let step = run(
                &config,
                &workspace,
                &["build", &library],
                UNPROVED,
                &receipts.join(format!("{number}.unproved.log")),
            )?;
            build.compiles = step.exit == 0;
            if !build.compiles {
                failures.push(Failure {
                    code: "build-failed",
                    message: format!("`{}` exited with {}", step.command, step.exit),
                });
                for line in telling_lines(&step.log, &["error", "  -->"]) {
                    if !feedback.contains(&line) {
                        feedback.push(line);
                    }
                }
            }
            steps.push(step);
            UNPROVED
        };
        match (&config.test, build.compiles) {
            (Some(test), true) => {
                let port_root = match &root {
                    Some(root) => fs::read_to_string(root)
                        .map_err(|error| format!("{}: {error}", root.display()))?,
                    None => String::new(),
                };
                // The root as the tests compile it: the port's, then what the
                // referee holds, then the cases that run.
                let with_cases = |uncompiled: &BTreeSet<(usize, usize)>| {
                    let mut text = port_root.clone();
                    text.push_str(&held_out_text);
                    for (at, cases) in recorded.iter().enumerate() {
                        let runs: Vec<usize> = ready[at]
                            .iter()
                            .copied()
                            .filter(|case| !uncompiled.contains(&(at + 1, case + 1)))
                            .collect();
                        text.push_str(&cases.module(at + 1, &runs, rust_root).unwrap_or_default());
                    }
                    text
                };
                let mut uncompiled = BTreeSet::new();
                let mut compiled = with_cases(&uncompiled);
                if let Some(root) = &root {
                    fs::write(root, &compiled)
                        .map_err(|error| format!("{}: {error}", root.display()))?;
                }
                let test = format!("//{}:{test}", config.package);
                // Rattle's runner takes the seconds for each test as its first argument.
                let seconds = config
                    .test_seconds
                    .map(|seconds| format!("--test_arg={seconds}"));
                let whole = config
                    .run_seconds
                    .map(|seconds| format!("--test_timeout={seconds}"));
                let mut arguments = vec!["test", "--nocache_test_results", "--test_output=errors"];
                arguments.extend(seconds.as_deref());
                arguments.extend(whole.as_deref());
                arguments.push(&test);
                let mut step = run(
                    &config,
                    &workspace,
                    &arguments,
                    skipped,
                    &receipts.join(format!("{number}.test.log")),
                )?;
                // A recorded case that does not compile against the port fails
                // the cases' units, not every unit: it is taken out and the
                // tests run again, a few times at most.
                let root_in_log = root
                    .as_ref()
                    .map(|root| relative(root, &workspace).display().to_string());
                for again in 1..=RECOMPILES {
                    let (Some(root), Some(root_in_log)) = (&root, &root_in_log) else {
                        break;
                    };
                    if step.exit == 0 {
                        break;
                    }
                    let log = fs::read_to_string(&step.log).unwrap_or_default();
                    let Some(more) = cases::uncompiled(&log, root_in_log, &compiled) else {
                        break;
                    };
                    uncompiled.extend(more);
                    feedback.extend(telling_lines(&step.log, &["error", "  -->"]));
                    compiled = with_cases(&uncompiled);
                    fs::write(root, &compiled)
                        .map_err(|error| format!("{}: {error}", root.display()))?;
                    steps.push(step);
                    step = run(
                        &config,
                        &workspace,
                        &arguments,
                        skipped,
                        &receipts.join(format!("{number}.test.{again}.log")),
                    )?;
                }
                cases_run = ready.iter().map(Vec::len).sum();
                cases_left_out = recorded
                    .iter()
                    .map(|cases| cases.cases.len())
                    .sum::<usize>()
                    - cases_run;
                if step.exit == 0 && uncompiled.is_empty() {
                    agreement = Agreements::all();
                } else if step.exit == 0 {
                    agreement = Agreements::without(&recorded, &ready, &uncompiled);
                    failures.push(Failure {
                        code: "tests-failed",
                        message: agreement.said(&step.command, step.exit, uncompiled.len()),
                    });
                } else {
                    let log = fs::read_to_string(&step.log).unwrap_or_default();
                    agreement = Agreements::read(
                        &log,
                        &recorded,
                        &ready,
                        &uncompiled,
                        !config.held_out.is_empty(),
                    );
                    failures.push(Failure {
                        code: "tests-failed",
                        message: agreement.said(&step.command, step.exit, uncompiled.len()),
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
        let ensures: Vec<String> = matches
            .iter()
            .flat_map(|function| function.clauses.iter())
            .filter(|clause| clause.keyword == "ensures")
            .map(|clause| clause.text.clone())
            .collect();
        // A contract that the task fixes is accepted by the task, once the
        // port carries every clause of it and the task's files are as they were.
        let missing = config.fixed.missing(name, &ensures);
        let fixed = missing
            .as_ref()
            .map(|missing| missing.is_empty() && changed_specs.is_empty());
        let accepted = match fixed {
            Some(true) => contract,
            Some(false) => None,
            None => old.contract.as_deref().and_then(store::from_hex),
        };
        let (rung, mut blocker) = reached(
            build,
            agreement.of(name),
            function.as_ref(),
            contract,
            accepted,
        );
        if fixed == Some(false) && matches!(blocker, Blocker::NoContract | Blocker::NotAccepted) {
            blocker = Blocker::WrongContract;
        }
        let accepted = if fixed.is_some() { None } else { accepted };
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
        entry.missing = missing.clone().unwrap_or_default();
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
            cases_failed: agreement.failed(name),
            fixed,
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

    // Two builds of the same sources say the same things.
    let mut seen = BTreeSet::new();
    feedback.retain(|line| seen.insert(line.clone()));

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

/// What the tests say of each unit.
struct Agreements {
    /// Every test passed.
    all: bool,
    /// How many recorded cases failed for each unit.
    failed: BTreeMap<String, usize>,
    /// The units that have a recorded case which ran.
    judged: BTreeSet<String>,
    /// The log has one result for every case that ran, and nothing else
    /// about the referee's cases. Without that, no unit is taken to agree.
    whole: bool,
    /// Only recorded cases with a unit failed, so a unit that none of them
    /// is about is known to agree as well.
    accounted: bool,
}

impl Agreements {
    fn none() -> Agreements {
        Agreements {
            all: false,
            failed: BTreeMap::new(),
            judged: BTreeSet::new(),
            whole: false,
            accounted: false,
        }
    }

    fn all() -> Agreements {
        Agreements {
            all: true,
            ..Agreements::none()
        }
    }

    /// Reads the log of a test run that failed, or that passed once the
    /// cases that do not compile (`uncompiled`) were taken out. Those count
    /// as failed.
    ///
    /// A unit with recorded cases is judged by them: it agrees if they all
    /// passed, whatever else failed. That holds only if the referee's own
    /// evidence is whole and has no failure that it cannot place: the run
    /// ended in time, each case that ran has one result, the log names no
    /// other case, no case without a unit failed, no test failed that could
    /// be one of the referee's held-out tests (`held_out`), and some test is
    /// said to have failed.
    ///
    /// A unit with no recorded case that ran agrees only if the failing
    /// cases account for the whole failure, which they do not when a test of
    /// the port fails too.
    fn read(
        log: &str,
        recorded: &[cases::Cases],
        ready: &[Vec<usize>],
        uncompiled: &BTreeSet<(usize, usize)>,
        held_out: bool,
    ) -> Agreements {
        let results = cases::Results::read(log);
        let ran = |file: usize, case: usize| {
            file >= 1
                && case >= 1
                && ready
                    .get(file - 1)
                    .is_some_and(|ready| ready.contains(&(case - 1)))
        };
        let mut whole = !results.timed_out
            && results.named().all(|(file, case)| ran(*file, *case))
            && !(held_out && results.other_failed);
        let mut failed = BTreeMap::new();
        let mut judged = BTreeSet::new();
        for (file, cases) in recorded.iter().enumerate() {
            for at in &ready[file] {
                let unit = &cases.cases[*at].unit;
                judged.extend(unit.clone());
                let verdict = if uncompiled.contains(&(file + 1, at + 1)) {
                    Some(false)
                } else {
                    results.verdict(file + 1, at + 1)
                };
                match (verdict, unit) {
                    (Some(true), _) => {}
                    (Some(false), Some(unit)) => *failed.entry(unit.clone()).or_default() += 1,
                    // A case without a unit that failed, or one without a clear result.
                    _ => whole = false,
                }
            }
        }
        // A run that failed with no test said to fail is not explained.
        whole &= results.other_failed || !failed.is_empty();
        Agreements {
            all: false,
            accounted: whole && !results.other_failed,
            failed,
            judged,
            whole,
        }
    }

    /// The tests passed once the cases that do not compile (`uncompiled`)
    /// were taken out: those failed, and every other test passed.
    fn without(
        recorded: &[cases::Cases],
        ready: &[Vec<usize>],
        uncompiled: &BTreeSet<(usize, usize)>,
    ) -> Agreements {
        let mut failed = BTreeMap::new();
        let mut judged = BTreeSet::new();
        let mut whole = true;
        for (file, cases) in recorded.iter().enumerate() {
            for at in &ready[file] {
                let unit = &cases.cases[*at].unit;
                judged.extend(unit.clone());
                if uncompiled.contains(&(file + 1, at + 1)) {
                    match unit {
                        Some(unit) => *failed.entry(unit.clone()).or_default() += 1,
                        None => whole = false,
                    }
                }
            }
        }
        Agreements {
            all: false,
            accounted: whole,
            failed,
            judged,
            whole,
        }
    }

    fn of(&self, unit: &str) -> Agreement {
        if self.all {
            Agreement::Agrees
        } else if !self.whole {
            Agreement::TestsFailed
        } else if self.failed.contains_key(unit) {
            Agreement::CasesFailed
        } else if self.judged.contains(unit) || self.accounted {
            Agreement::Agrees
        } else {
            Agreement::TestsFailed
        }
    }

    fn failed(&self, unit: &str) -> usize {
        self.failed.get(unit).copied().unwrap_or(0)
    }

    /// What failed, for the check's report.
    fn said(&self, command: &str, exit: i32, uncompiled: usize) -> String {
        if self.failed.is_empty() {
            return format!("`{command}` exited with {exit}");
        }
        let units: Vec<&str> = self.failed.keys().map(String::as_str).collect();
        format!(
            "recorded cases fail for {} unit(s): {}{}{}",
            units.len(),
            units.join(", "),
            if uncompiled > 0 {
                format!(". {uncompiled} of them do not compile against the port")
            } else {
                String::new()
            },
            if self.accounted {
                ""
            } else if self.whole {
                ". Other tests fail too, so a unit with no recorded case is not taken to agree"
            } else {
                ". The recorded cases do not account for the failure, so no unit is taken to agree"
            }
        )
    }
}

/// How many times the tests run again without the cases that do not compile.
const RECOMPILES: usize = 3;

/// What a step's command says after a build with the proofs skipped.
const UNPROVED: &str = ", with `proved = False`";

/// Adds `proved = False` to every Rattle rule in the copy's Bazel files.
fn skip_proofs(copy: &Path) -> Result<(), String> {
    for file in store::files_under(copy)? {
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string());
        if !matches!(name.as_deref(), Some("BUILD.bazel" | "BUILD")) {
            continue;
        }
        let path = copy.join(&file);
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        fs::write(&path, with_proofs_skipped(&text))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

/// A Bazel file's text with `proved = False` as the first argument of each
/// call of a Rattle rule.
fn with_proofs_skipped(text: &str) -> String {
    const RULES: [&str; 3] = ["rattle_library", "rattle_test", "rattle_binary"];
    let mut out = String::new();
    let mut rest = text;
    while let Some((at, rule)) = RULES
        .iter()
        .filter_map(|rule| rest.find(rule).map(|at| (at, *rule)))
        .min()
    {
        let after = at + rule.len();
        out.push_str(&rest[..after]);
        let named_before = rest[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '"');
        let call = rest[after..].trim_start_matches([' ', '\t']);
        rest = &rest[after..];
        if !named_before && call.starts_with('(') {
            let open = rest.len() - call.len() + 1;
            out.push_str(&rest[..open]);
            out.push_str("proved = False, ");
            rest = &rest[open..];
        }
    }
    out.push_str(rest);
    out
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
fn forbidden_options(
    package: &Path,
    words: &[&'static str],
) -> Result<Vec<(PathBuf, &'static str)>, String> {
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
                if let Some(forbidden) = words.iter().find(|forbidden| **forbidden == word)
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
fn run(
    config: &Config,
    workspace: &Path,
    arguments: &[&str],
    note: &str,
    log: &Path,
) -> Result<Step, String> {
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
        command: format!("bazel {}{note}", arguments.join(" ")),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rattle_rule_gets_its_proofs_skipped() {
        let text = "load(\"@rattle//bazel:rules.bzl\", \"rattle_library\", \"rattle_test\")\n\n\
                    rattle_library(\n    name = \"counter\",\n)\n\n\
                    rattle_test (name = \"counter_test\", crate = \":counter\")\n\
                    my_rattle_library(name = \"other\")\n";
        assert_eq!(
            with_proofs_skipped(text),
            "load(\"@rattle//bazel:rules.bzl\", \"rattle_library\", \"rattle_test\")\n\n\
             rattle_library(proved = False, \n    name = \"counter\",\n)\n\n\
             rattle_test (proved = False, name = \"counter_test\", crate = \":counter\")\n\
             my_rattle_library(name = \"other\")\n"
        );
    }
}
