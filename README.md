# Sistrum

A referee for agents that port libraries to [Rattle](https://github.com/anthropics/rattle).

The agent writes the port and the proofs. Sistrum decides what counts, keeps the ledger, and makes cheating impossible rather than detectable. A person reads only the specification.

**Status: a first version that runs.** `init`, `status`, `next`, `check` and `accept` work. On 2026-12-19 `check` ran against two agents' ports of `arrayvec` 0.7.9 on a real Rattle build, and what it recorded matched what had been checked by hand: one port had 57 of the 59 public functions, the other 18. See [what is missing](#what-is-missing) before relying on it. Agents have worked with it three times: once on that crate, and twice on a C library. Sistrum itself has not been built by Rattle.

## The name

A sistrum is an ancient rattle, and the root of *Sistrurus*, the genus of pygmy rattlesnakes. Shake it and listen for what rattles.

## What it ports

An existing library, one public function and one rung at a time. The original can be a Rust crate, which `init` reads, or a library in another language, whose functions and recorded behavior are given as files. Each has been tried on one library: `arrayvec` in Rust and `cwalk` in C.

For a Rust crate, Rattle's Rust dialect (`#![dialect(Rust)]`) accepts ordinary Rust sources, so one source tree builds with both `rustc` and Rattle, and behavior can be compared without a second implementation. A port from another language is a second implementation, with an API that a person has to fix first.

| Rung | A function or crate has reached it when |
|---|---|
| 0. Builds | Rattle compiles it without proofs |
| 1. Agrees | The port gives what the original gave on recorded and held-out inputs |
| 2. Safe | A proved build passes: no undefined behavior |
| 3. Total | It is proved not to panic and to terminate |
| 4. Contracted | Functional contracts, accepted by a person, are proved |

## Design

- **A referee, not a generator.** Sistrum never writes ports, contracts or proofs. It checks them.
- **State lives in files.** One ledger entry per function, with its rung and what blocks the next one. Any agent can pick up where another stopped. `next` names the next unit of work.
- **A ratchet.** A rung, once reached, is never given back. A contract, once a person accepts it, is frozen by hash. A change that lowers either fails.
- **Permissions, not a denylist.** The agent cannot write the specification, the recordings or the referee. Held-out inputs live where it cannot read them. Rattle already guarantees that proofs add no axioms and that specifications cannot depend on proofs, so the specification is the only thing left to guard.
- **Layered feedback.** Syntax and types in milliseconds, differential tests in seconds, proofs in minutes on a remote worker with a queue.
- **Output for machines.** JSON everywhere, stable exit codes, one page per error code.
- **A person reviews the specification only.** Sistrum shows how strong a contract is: which wrong implementations it still allows, with counterexamples.
- **An adversary built in.** One agent ports. Another looks for inputs the contract allows and the original would not, and each find is recorded.

## Layout

| Crate | What it holds |
|---|---|
| `sistrum-core` | The referee's rules as pure functions: no dependencies, no I/O. Written in a conservative subset of Rust so that Rattle's Rust dialect can build and prove it later. Which constructs the dialect accepts is still an assumption. |
| `sistrum` | The command line: files, processes, workers. Ordinary Rust, and it stays that way, since Rattle's standard library cannot start a process. |

```sh
cargo test    # the ratchet, the scanner, and the commands against a script that stands in for Bazel
```

Exit statuses are part of the interface: 0 every check passed, 1 a check failed, 2 the command could not run. Every command takes `--json`.

## Use

The referee keeps its files in one folder, its home, which is not in the port. Give it with `--home` or `SISTRUM_HOME`.

```sh
sistrum init --original path/to/crate --feature std \
    --port path/to/workspace --package arrayvec --library arrayvec --test arrayvec_test \
    --rattle path/to/rattle/rattle --held-out path/to/agreement.rt
sistrum check     # build a clean copy, and record what each unit reached
sistrum next      # what to work on, and what blocks it
sistrum status    # how many units are at each rung
sistrum accept Type::method --by "who read it"   # a person freezes a contract
```

For an original that is not a Rust crate, or one that the scanner cannot follow, give the units and the recorded cases as files:

```sh
sistrum units --original path/to/crate > units.json   # what `init` would list for a Rust crate
sistrum init --original path/to/original --units units.json --cases cases.json ...
sistrum init ... --cases cases.json --test-seconds 20 --run-seconds 1800   # the referee sets the time limits
sistrum init ... --contracts contracts.json   # contracts that the task fixes
```

```json
{"files": ["specs/Heap.antt"],
 "units": {"MinMaxHeap::len": ["result ≡ length self.now"]}}
```

```json
["double", {"unit": "counter_bump", "port": "Counter::bump"}]
```

```json
{"uses": ["crate::Counter"],
 "cases": [{"unit": "counter_bump", "needs": ["counter_new"],
            "run": "{ let mut c = Counter::new(); c.bump() }", "gives": "1"}]}
```

- **`init`** reads the original crate and lists the functions it exports. That list is what has to be ported, so a port of half the crate shows as half. It also pins the Rattle commit and the compiler's digest.
- **A list of units** stands in for the scanner. Each entry is a unit's name, or its name with the name of the function that ports it, for an original whose names the port cannot keep.
- **A recorded case** is an expression that calls the port and the value that the original gave for it, both in Rattle. Whatever runs the original writes the file. A case runs once the port has every unit that it calls.
- **A case of cost** is a recorded case with an input so large that the original finishes at once and a slower algorithm does not. `--test-seconds` sets how long each test may take, and `--run-seconds` how long the whole test run may, whatever the port's build files say. With `--test-seconds`, a Bazel file of the port may not say `args`, which would set it.
- **`check`** copies the port's package into a workspace of its own and runs the proved build there. If that fails, it builds the copy again with the proofs skipped, so that a port with an open goal still shows whether it compiles and whether it agrees. Then it adds the held-out test modules and the recorded cases to the copy and runs the tests. A unit whose recorded cases fail is held back, and a unit whose recorded cases all pass is not. A recorded case that does not compile against the port fails as well: when every compile error is in a case, those cases are taken out and the tests run again, up to three times, so that the rest are still judged. It refuses a Bazel file with `proved`, `unproved` or `axioms`, and an original that has changed. Then it reads each unit's rung from the port's sources and asks the ratchet in `sistrum-core` whether the ledger may take it. Each check leaves a receipt with the digests, the commands, their exit statuses and their logs.
- **A contract that the task fixes** is a list of clauses that the unit's `ensures` has to include, word for word, with files of `specs/` that the port may not change. The task accepts it in advance: a unit that carries it in a proved build needs no `accept`, and one that does not is held back with `wrong-contract`, and `next` lists the clauses that it lacks. The task's files are pinned by digest at `init`.
- **`accept`** freezes a unit's contract: its signature, its clauses, and everything in `specs/`. After that, a check in which any of them differs fails with `contract-changed`.

[skills/sistrum/SKILL.md](skills/sistrum/SKILL.md) is the page for an agent that works under the referee.

## What is missing

- **The ledger is a file.** Whoever can write the referee's home can edit it. Until the referee runs as another user or on another machine, the verdict that counts is a check that the harness runs itself, with a home that the agent cannot write.
- **`accept` does not know who runs it.** That is for the harness to keep from an agent.
- **Nothing records the cases.** A held-out module is written by hand, and a file of recorded cases by a program that someone writes for each original. Two such programs exist, for `arrayvec` and `cwalk`. They are not in this repository, since their inputs are the held-out cases.
- **Nothing writes the port's API.** For an original that is not Rust, a person fixes the port's signatures before anything is recorded.
- **Two originals have been tried,** one in Rust and one in C.
- **The proved build is all or nothing.** One function with an open goal keeps every unit at rung 1. The check prints the open goals, and does not say which units they belong to.
- **Agreement is judged unit by unit only where the referee has cases.** A unit with recorded cases is judged by them. A unit with none is held back whenever any test fails. Every unit is held back if the run reaches its time limit, if a case without a unit fails, or if a test fails that could be one of the referee's held-out tests. A case that fails because of a unit that it only calls is still laid on its own unit.
- **The port's tests write to the same log as the referee's cases.** A line that says a failed case passed changes nothing, since the case's own line is still there. Whether a test can cut the log short has not been tried.
- **The scanner is not a compiler.** It reads names, attributes and clauses. Where it cannot follow the source it gives a unit less, never more. It does not see what a macro writes, and the methods of trait `impl`s are not units.
- **What a function costs is checked only by cases of cost.** A port that replaces a heap with a scan gives the same results, so it agrees, and its contracts are easier to prove. Cases of cost catch that, but only for the calls that someone recorded, and only on the referee's machine, whose speed sets the limit.
- **A contract that says little still counts, unless the task fixes it.** `ensures { ⊤ }` is a contract, and a person who accepts it has to see that it says nothing. Showing a person how strong a contract is, by trying wrong implementations against it, is not built. A task can fix a contract instead, but someone has to write it in AnTT for each original.
- **No verdict is checked again with AnTT alone**, and there is no queue for a remote worker.

## First milestone

A CLI with `status`, `next`, `check` and `accept`, an Agent Skill, and the ledger. Done when one small real crate reaches rung 2 on an actual Rattle build, with the verdict recorded.

Reached on 2026-12-19. The first run of an agent with Sistrum followed on the same day, on the task where the same agent without it had ported 18 of 59 functions and stopped with 23 of its 60 minutes left. With it, the agent used the whole hour and ported 22, at twice the cost, and came to the referee only in the last five minutes. [The evaluation](docs/evaluation.md#the-first-run-with-the-referee) has the numbers and what they changed, and [a port from C](docs/evaluation.md#a-port-from-c) that followed.

## Evaluation

[docs/evaluation.md](docs/evaluation.md) says how we will know it works: the referee cannot be fooled, an agent climbs further with it at equal cost, and every proved verdict can be reproduced. It is a plan with three pilot runs and three runs with Sistrum behind it, and no experiment yet. [docs/port-experiments.md](docs/port-experiments.md) says how to check one port.

## Not goals

- Synthesizing proofs or contracts inside the tool.
- Reporting anything as proved that a real Rattle build did not prove.

## License

Sistrum is licensed under the [Apache License, Version 2.0](LICENSE).

Unofficial. Not affiliated with Anthropic. Rattle is a research preview that is not maintained and not security audited.
