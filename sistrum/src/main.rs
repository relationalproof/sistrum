//! The `sistrum` command line.

mod cases;
mod check;
mod fixed;
mod ladder;
mod scan;
mod store;
mod units;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde_json::{Value, json};

use store::{Config, Ledger, Unit};

/// Exit statuses. Agents branch on these, so they are part of the interface.
mod exit {
    /// A command ran and every check passed.
    pub const PASS: u8 = 0;
    /// A command ran and a check failed.
    pub const FAILED: u8 = 1;
    /// The command could not run: bad usage or bad configuration.
    pub const UNUSABLE: u8 = 2;
}

const RUNGS: [&str; 5] = ["builds", "agrees", "safe", "total", "contracted"];

#[derive(Parser)]
#[command(
    name = "sistrum",
    version,
    about = "A referee for agents that port libraries to Rattle."
)]
struct Cli {
    /// Print machine-readable JSON instead of text.
    #[arg(long, global = true)]
    json: bool,

    /// The referee's folder: its configuration, ledger and receipts.
    #[arg(long, global = true, env = "SISTRUM_HOME", default_value = ".sistrum")]
    home: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the original's units, pin the toolchain, and start a ledger.
    Init(Box<Init>),
    /// Print the public functions of a Rust crate, as a list for `init --units`.
    Units {
        /// The folder of the Rust crate.
        #[arg(long)]
        original: PathBuf,
        /// Its root file, from that folder.
        #[arg(long, default_value = "src/lib.rs")]
        root: PathBuf,
        /// A Cargo feature that is on. May be given more than once.
        #[arg(long = "feature")]
        features: Vec<String>,
    },
    /// Show how many units have reached each rung.
    Status,
    /// Name the next units of work and what blocks each one's next rung.
    Next {
        /// How many units to name.
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Build a clean copy, run the checks, and record each rung that was reached.
    Check,
    /// Accept the contracts that the port carries, and freeze them. For a person, not an agent.
    Accept {
        /// The units whose contracts are accepted.
        units: Vec<String>,
        /// Accept every contract that waits for it.
        #[arg(long)]
        all: bool,
        /// Who accepts them.
        #[arg(long)]
        by: Option<String>,
    },
}

#[derive(Args)]
struct Init {
    /// The folder of the original. Its digest is kept, and a check fails once it differs.
    #[arg(long)]
    original: PathBuf,
    /// The root file of a Rust original, from that folder.
    #[arg(long, default_value = "src/lib.rs")]
    root: PathBuf,
    /// A Cargo feature of a Rust original that is on. May be given more than once.
    #[arg(long = "feature")]
    features: Vec<String>,
    /// A JSON list of the original's units, in place of reading a Rust crate.
    /// Each entry is a name, or `{"unit": NAME, "port": NAME IN THE PORT}`.
    #[arg(long, conflicts_with = "features")]
    units: Option<PathBuf>,
    /// The Bazel workspace that holds, or will hold, the port.
    #[arg(long)]
    port: PathBuf,
    /// The port's package, as a folder of that workspace.
    #[arg(long)]
    package: String,
    /// The name of its `rattle_library`.
    #[arg(long)]
    library: String,
    /// The name of its `rattle_test`.
    #[arg(long)]
    test: Option<String>,
    /// Rattle's `rattle/` folder, with `build/rattle` and `build/bazel`.
    #[arg(long)]
    rattle: PathBuf,
    /// A test module that only the referee holds. May be given more than once.
    #[arg(long = "held-out")]
    held_out: Vec<PathBuf>,
    /// A JSON file of recorded cases that only the referee holds: calls of
    /// the port and what the original gave for them. May be given more than once.
    #[arg(long = "cases")]
    cases: Vec<PathBuf>,
    /// How many build jobs Bazel may run.
    #[arg(long, default_value_t = 4)]
    jobs: u32,
    /// A Bazel disk cache that only the referee writes.
    #[arg(long)]
    disk_cache: Option<PathBuf>,
    /// The seconds that each test may take, so that a recorded case with a
    /// large input fails for a port that is much slower than the original.
    /// The port's build files may then not say `args`, which would set it.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    test_seconds: Option<u32>,
    /// A JSON file of contracts that the task fixes: for each unit, the
    /// clauses that its `ensures` has to include, and the files of `specs/`
    /// that the port may not change. Such a contract needs no `accept`.
    #[arg(long = "contracts")]
    contracts: Option<PathBuf>,
    /// The seconds that the whole test run may take, whatever the port's
    /// build files say.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    run_seconds: Option<u32>,
    /// A program to run in place of Rattle's Bazel.
    #[arg(long, hide = true)]
    bazel: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match &cli.command {
        Command::Init(init) => initialize(&cli.home, init),
        Command::Units {
            original,
            root,
            features,
        } => listed(original, root, features),
        Command::Status => status(&cli.home),
        Command::Next { limit } => next(&cli.home, *limit),
        Command::Check => checked(&cli.home),
        Command::Accept { units, all, by } => accept(&cli.home, units, *all, by.as_deref()),
    };
    match result {
        Ok(said) => {
            if cli.json {
                println!("{}", said.json);
            } else {
                print!("{}", said.text);
            }
            ExitCode::from(said.exit)
        }
        Err(message) => {
            if cli.json {
                println!(
                    "{}",
                    json!({"error": {"code": "unusable", "message": message}})
                );
            } else {
                eprintln!("sistrum: {message}");
            }
            ExitCode::from(exit::UNUSABLE)
        }
    }
}

/// What a command says, both ways, and how it exits.
struct Said {
    text: String,
    json: Value,
    exit: u8,
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn initialize(home: &Path, init: &Init) -> Result<Said, String> {
    if store::config_path(home).exists() {
        return Err(format!(
            "{}: there is already a referee here",
            home.display()
        ));
    }
    let original = absolute(&init.original)?;
    let (units, names) = match &init.units {
        Some(path) => {
            let listing = units::read(path)?;
            (listing.units, listing.names)
        }
        None => {
            let found = scan::scan_crate(&original.join(&init.root), &init.features)?;
            (found.units(), BTreeMap::new())
        }
    };
    if units.is_empty() {
        return Err(format!("{}: no public function found", original.display()));
    }
    let case_files: Vec<PathBuf> = init
        .cases
        .iter()
        .map(|path| absolute(path))
        .collect::<Result<_, _>>()?;
    let mut case_counts = BTreeMap::new();
    for path in &case_files {
        cases::read(path, &units)?.count_into(&mut case_counts);
    }
    let fixed = match &init.contracts {
        Some(path) => fixed::Fixed::read(path, &units, &absolute(&init.port)?.join(&init.package))?,
        None => fixed::Fixed::default(),
    };
    let rattle = absolute(&init.rattle)?;
    let mut config = Config {
        original_digest: store::hex(&store::sha256_tree(&original)?),
        original,
        original_root: init.root.clone(),
        features: init.features.clone(),
        units,
        names,
        port: absolute(&init.port)?,
        package: init.package.clone(),
        library: init.library.clone(),
        test: init.test.clone(),
        rattle,
        rattle_commit: None,
        compiler_sha256: None,
        held_out: init
            .held_out
            .iter()
            .map(|path| absolute(path))
            .collect::<Result<_, _>>()?,
        cases: case_files,
        jobs: init.jobs,
        disk_cache: init.disk_cache.clone(),
        test_seconds: init.test_seconds,
        run_seconds: init.run_seconds,
        fixed,
        bazel: match &init.bazel {
            Some(path) => Some(absolute(path)?),
            None => None,
        },
    };
    // Pin the toolchain that is there now. Every later verdict has to use it.
    let compiler = config.rattle.join("build/rattle");
    if compiler.is_file() {
        config.compiler_sha256 = Some(store::hex(&store::sha256_file(&compiler)?));
    }
    config.rattle_commit = std::process::Command::new("git")
        .arg("-C")
        .arg(&config.rattle)
        .args(["rev-parse", "HEAD"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());

    fs::create_dir_all(home).map_err(|error| format!("{}: {error}", home.display()))?;
    let ledger = Ledger {
        version: 1,
        units: config
            .units
            .iter()
            .map(|unit| {
                (
                    unit.clone(),
                    Unit {
                        blocker: "not-ported".to_string(),
                        cases: case_counts.get(unit).copied().unwrap_or(0),
                        ..Unit::default()
                    },
                )
            })
            .collect(),
        ..Ledger::default()
    };
    store::write_json(&store::config_path(home), &config)?;
    store::write_json(&store::ledger_path(home), &ledger)?;
    Ok(Said {
        text: format!(
            "{} {} to port, listed in {}\n",
            config.units.len(),
            if init.units.is_some() {
                "units"
            } else {
                "public functions"
            },
            store::config_path(home).display()
        ),
        json: json!({"units": config.units, "rattle_commit": config.rattle_commit, "compiler_sha256": config.compiler_sha256}),
        exit: exit::PASS,
    })
}

/// The public functions of a Rust crate, in the form that `init --units` reads.
fn listed(original: &Path, root: &Path, features: &[String]) -> Result<Said, String> {
    let units = scan::scan_crate(&absolute(original)?.join(root), features)?.units();
    let mut text = String::new();
    for unit in &units {
        text.push_str(unit);
        text.push('\n');
    }
    Ok(Said {
        text,
        json: json!(units),
        exit: exit::PASS,
    })
}

fn rung_word(rung: Option<u8>) -> &'static str {
    match rung {
        None => "none",
        Some(number) => RUNGS.get(number as usize).copied().unwrap_or("unknown"),
    }
}

fn status(home: &Path) -> Result<Said, String> {
    let ledger = store::read_ledger(home)?;
    let mut by_rung: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_blocker: BTreeMap<String, usize> = BTreeMap::new();
    let with_cases = ledger.units.values().filter(|unit| unit.cases > 0).count();
    let cases: u32 = ledger.units.values().map(|unit| unit.cases).sum();
    for unit in ledger.units.values() {
        *by_rung.entry(rung_word(unit.rung)).or_default() += 1;
        if !unit.blocker.is_empty() {
            *by_blocker.entry(unit.blocker.clone()).or_default() += 1;
        }
    }
    let mut text = format!("{} units\n", ledger.units.len());
    text.push_str(&format!(
        "  {:<14}{}\n",
        "- none",
        by_rung.get("none").copied().unwrap_or(0)
    ));
    for (number, word) in RUNGS.iter().enumerate() {
        text.push_str(&format!(
            "  {:<14}{}\n",
            format!("{number} {word}"),
            by_rung.get(word).copied().unwrap_or(0)
        ));
    }
    if !by_blocker.is_empty() {
        text.push_str("blocked by\n");
        for (blocker, count) in &by_blocker {
            text.push_str(&format!("  {blocker:<14}{count}\n"));
        }
    }
    if cases > 0 {
        text.push_str(&format!(
            "{cases} recorded case(s) on {with_cases} of {} units\n",
            ledger.units.len()
        ));
    }
    text.push_str(&match ledger.last_passed {
        None => "no check yet: run `sistrum check`\n".to_string(),
        Some(true) => format!("check {} passed\n", ledger.checks),
        Some(false) => format!("check {} failed\n", ledger.checks),
    });
    Ok(Said {
        text,
        json: json!({
            "units": ledger.units.len(),
            "by_rung": by_rung,
            "by_blocker": by_blocker,
            "with_cases": with_cases,
            "checks": ledger.checks,
            "last_passed": ledger.last_passed,
        }),
        exit: exit::PASS,
    })
}

fn advice(blocker: &str) -> &'static str {
    use ladder::Blocker::*;
    [
        NotPorted,
        BuildFailed,
        TestsFailed,
        CasesFailed,
        NotProved,
        RustDialect,
        NotTotal,
        NoContract,
        NotAccepted,
        WrongContract,
        Nothing,
    ]
    .into_iter()
    .find(|known| known.code() == blocker)
    .map(|known| known.advice())
    .unwrap_or("Run `sistrum check`.")
}

/// The units that an agent can work on, those whose fixed contract is missing first and
/// then the lowest rung first, and those that wait for a person.
fn next(home: &Path, limit: usize) -> Result<Said, String> {
    let ledger = store::read_ledger(home)?;
    let names = store::read_config(home)?.names;
    let mut open: Vec<(&String, &Unit)> = ledger
        .units
        .iter()
        .filter(|(_, unit)| !unit.blocker.is_empty() && unit.blocker != "not-accepted")
        .collect();
    // A contract that the task fixes and that is not yet carried comes first:
    // it is what the task counts, whatever the rung.
    open.sort_by_key(|(name, unit)| {
        (
            unit.missing.is_empty(),
            unit.rung.map_or(0, |rung| rung + 1),
            (*name).clone(),
        )
    });
    let waiting: Vec<&String> = ledger
        .units
        .iter()
        .filter(|(_, unit)| unit.blocker == "not-accepted")
        .map(|(name, _)| name)
        .collect();
    let mut text = String::new();
    if ledger.last_passed.is_none() {
        text.push_str(
            "No check yet. Run `sistrum check` first: it finds what is already ported.\n",
        );
    }
    for (name, unit) in open.iter().take(limit) {
        text.push_str(&format!(
            "{name}{}  [{}{}]\n    {}\n",
            names
                .get(*name)
                .map(|port| format!(" (in the port: {port})"))
                .unwrap_or_default(),
            rung_word(unit.rung),
            unit.at
                .as_ref()
                .map(|at| format!(", {at}"))
                .unwrap_or_default(),
            advice(&unit.blocker)
        ));
        if !unit.missing.is_empty() {
            text.push_str(
                "    The task fixes its contract. Carry these clauses, word for word, in a build that proves them:\n",
            );
        }
        for clause in &unit.missing {
            text.push_str(&format!("    ensures {{ {clause} }}\n"));
        }
    }
    if open.len() > limit {
        text.push_str(&format!("and {} more\n", open.len() - limit));
    }
    if !waiting.is_empty() {
        text.push_str(&format!(
            "{} contract(s) wait for a person to accept them: `sistrum accept`\n",
            waiting.len()
        ));
    }
    if open.is_empty() && waiting.is_empty() {
        text.push_str("Nothing is left: every unit has its accepted contract proved.\n");
    } else if open.is_empty() {
        text.push_str("Nothing is left for an agent.\n");
    }
    Ok(Said {
        text,
        json: json!({
            "open": open.len(),
            "next": open.iter().take(limit).map(|(name, unit)| json!({
                "unit": name,
                "port": names.get(*name).unwrap_or(name),
                "rung": unit.rung,
                "blocker": unit.blocker,
                "at": unit.at,
                "advice": advice(&unit.blocker),
                "missing": unit.missing,
            })).collect::<Vec<_>>(),
            "waiting_for_a_person": waiting,
        }),
        exit: exit::PASS,
    })
}

fn checked(home: &Path) -> Result<Said, String> {
    let report = check::check(home)?;
    let mut text = String::new();
    for step in &report.steps {
        text.push_str(&format!(
            "{}: exit {} in {:.1} s\n",
            step.command,
            step.exit,
            step.milliseconds as f64 / 1000.0
        ));
    }
    for line in &report.feedback {
        text.push_str(&format!("  {line}\n"));
    }
    let mut raised = 0;
    for unit in &report.units {
        if unit.ruling != "allowed" {
            text.push_str(&format!(
                "refused: {} would go from {} to {} ({})\n",
                unit.unit,
                rung_word(unit.was),
                rung_word(unit.rung),
                unit.ruling
            ));
        } else if unit.rung.map_or(0, |rung| rung + 1) > unit.was.map_or(0, |rung| rung + 1) {
            raised += 1;
            text.push_str(&format!(
                "raised: {} from {} to {}\n",
                unit.unit,
                rung_word(unit.was),
                rung_word(unit.rung)
            ));
        }
    }
    if report.cases_run + report.cases_left_out > 0 {
        text.push_str(&format!(
            "recorded cases: {} run, {} left out until the units that they call are ported\n",
            report.cases_run, report.cases_left_out
        ));
    }
    for failure in &report.failures {
        text.push_str(&format!("failed [{}]: {}\n", failure.code, failure.message));
    }
    text.push_str(&format!(
        "{}: {raised} unit(s) raised. Receipt: {}\n",
        if report.passed { "passed" } else { "failed" },
        report.receipt.display()
    ));
    Ok(Said {
        text,
        json: serde_json::to_value(&report).map_err(|error| error.to_string())?,
        exit: if report.passed {
            exit::PASS
        } else {
            exit::FAILED
        },
    })
}

fn accept(home: &Path, units: &[String], all: bool, by: Option<&str>) -> Result<Said, String> {
    let mut ledger = store::read_ledger(home)?;
    let names: Vec<String> = if all {
        ledger
            .units
            .iter()
            .filter(|(_, unit)| unit.proposed.is_some() && unit.proposed != unit.contract)
            .map(|(name, _)| name.clone())
            .collect()
    } else {
        units.to_vec()
    };
    if names.is_empty() {
        return Err(
            "no contract to accept: name the units, or give `--all` after a check".to_string(),
        );
    }
    for name in &names {
        let unit = ledger
            .units
            .get_mut(name)
            .ok_or_else(|| format!("{name}: no such unit"))?;
        let proposed = unit
            .proposed
            .clone()
            .ok_or_else(|| format!("{name}: the port gives it no contract"))?;
        unit.contract = Some(proposed);
        unit.accepted_by = by.map(str::to_string);
    }
    store::write_json(&store::ledger_path(home), &ledger)?;
    Ok(Said {
        text: format!(
            "{} contract(s) accepted and frozen. Run `sistrum check` to record the rung.\n",
            names.len()
        ),
        json: json!({"accepted": names}),
        exit: exit::PASS,
    })
}
