# Sistrum

A referee for agents that port Rust crates to [Rattle](https://github.com/anthropics/rattle).

The agent writes the port and the proofs. Sistrum decides what counts, keeps the ledger, and makes cheating impossible rather than detectable. A person reads only the specification.

**Status: a first version that runs.** `init`, `status`, `next`, `check` and `accept` work. On 2026-12-19 `check` ran against two agents' ports of `arrayvec` 0.7.9 on a real Rattle build, and what it recorded matched what had been checked by hand: one port had 57 of the 59 public functions, the other 18. See [what is missing](#what-is-missing) before relying on it. Sistrum itself has not been built by Rattle.

## The name

A sistrum is an ancient rattle, and the root of *Sistrurus*, the genus of pygmy rattlesnakes. Shake it and listen for what rattles.

## What it ports

Existing Rust crates, one rung at a time. Rattle's Rust dialect (`#![dialect(Rust)]`) accepts ordinary Rust sources, so one source tree builds with both `rustc` and Rattle, and behavior can be compared without a second implementation.

| Rung | A function or crate has reached it when |
|---|---|
| 0. Builds | Rattle compiles it without proofs |
| 1. Agrees | The Rattle build and the `rustc` build give the same results on recorded and held-out inputs |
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

- **`init`** reads the original crate and lists the functions it exports. That list is what has to be ported, so a port of half the crate shows as half. It also pins the Rattle commit and the compiler's digest.
- **`check`** copies the port's package into a workspace of its own, adds the held-out test modules to the copy, and runs the proved build and the tests there. It refuses a Bazel file with `proved`, `unproved` or `axioms`, and an original that has changed. Then it reads each unit's rung from the port's sources and asks the ratchet in `sistrum-core` whether the ledger may take it. Each check leaves a receipt with the digests, the commands, their exit statuses and their logs.
- **`accept`** freezes a unit's contract: its signature, its clauses, and everything in `specs/`. After that, a check in which any of them differs fails with `contract-changed`.

[skills/sistrum/SKILL.md](skills/sistrum/SKILL.md) is the page for an agent that works under the referee.

## What is missing

- **Rungs 0 and 1 are not told apart.** There is no build without proofs yet, so a unit whose proved build fails has no rung.
- **The ledger is a file.** Whoever can write the referee's home can edit it. Until the referee runs as another user or on another machine, the verdict that counts is a check that the harness runs itself, with a home that the agent cannot write.
- **`accept` does not know who runs it.** That is for the harness to keep from an agent.
- **Held-out cases are written by hand** for each crate, as Rattle test modules.
- **The scanner is not a compiler.** It reads names, attributes and clauses. Where it cannot follow the source it gives a unit less, never more. It does not see what a macro writes, and the methods of trait `impl`s are not units.
- **A contract that says little still counts.** `ensures { ⊤ }` is a contract. Showing a person how strong a contract is, by trying wrong implementations against it, is not built.
- **No verdict is checked again with AnTT alone**, and there is no queue for a remote worker.

## First milestone

A CLI with `status`, `next`, `check` and `accept`, an Agent Skill, and the ledger. Done when one small real crate reaches rung 2 on an actual Rattle build, with the verdict recorded.

Reached on 2026-12-19, apart from the skill, which no agent has used yet. The next step is the first run of an agent with Sistrum, on the task where an agent without it ported 18 of 59 functions and stopped with 23 of its 60 minutes left.

## Evaluation

[docs/evaluation.md](docs/evaluation.md) says how we will know it works: the referee cannot be fooled, an agent climbs further with it at equal cost, and every proved verdict can be reproduced. It is a plan with three pilot runs behind it, none of which had Sistrum in it. [docs/port-experiments.md](docs/port-experiments.md) says how to check one port.

## Not goals

- Porting from languages other than Rust.
- Synthesizing proofs or contracts inside the tool.
- Reporting anything as proved that a real Rattle build did not prove.

Unofficial. Not affiliated with Anthropic. Rattle is a research preview that is not maintained and not security audited.
