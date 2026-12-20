---
name: sistrum
license: Apache-2.0
description: Port a library to Rattle under a referee. Use when `sistrum status` works in the workspace. Sistrum lists the functions to port, checks each step on a clean build, and keeps every rung that was reached.
---

# Porting under Sistrum

Sistrum is a referee. It writes no code and no proofs. It lists what the original exports, builds a clean copy of your port, and records how far each function has come. Read Rattle's own skill for how to write and prove Rattle. This page is about the loop around it.

## The loop

1. `sistrum next` names the units to work on, lowest rung first, with what blocks each one. It names ten; `sistrum next --limit 100` names more.
2. Do the work on one or a few units. Use Rattle's fast loop (`bazel run //PACKAGE:NAME.dev`) while you write.
3. `sistrum check` builds a clean copy with the proofs, runs your tests with the referee's own, and records each rung that was reached.
4. Read what it refused, and go back to 1.

Nothing counts until the whole library's proved build passes, so get a small part to build first and run `sistrum check` on it. Then add to it. Do not write the whole port before the first check.

Stop when `sistrum next` says that nothing is left for an agent, or when you are out of time. Do not stop because the build passes: a passing build says nothing about the functions that are not ported yet. `sistrum status` shows the count at each rung.

Add `--json` to any command for one JSON object on standard output. The exit status is 0 when every check passed, 1 when a check failed, and 2 when the command could not run.

## The rungs

| Rung | A unit has it when |
|---|---|
| none | The port has no public function of that name, or the proved build fails |
| 0 builds | The proved build passes, and the tests do not |
| 2 safe | The proved build and the tests pass |
| 3 total | It is also `#[total]`, outside `#![dialect(Rust)]` |
| 4 contracted | It also has an `ensures`, and a person has accepted that contract |

A unit is a public function of the original. For a Rust crate it is named `Type::method` or `function`, and the port keeps that name. Where the port has to use another name, `sistrum next` shows it. A function under any other name counts as not ported.

## What blocks a unit

| `blocker` | What to do |
|---|---|
| `not-ported` | Port the function, with the same type and name |
| `build-failed` | Make the proved build pass. `sistrum check` prints the open goals |
| `tests-failed` | Make the tests pass. The referee's held-out cases run with yours, and you cannot read them. A recorded case runs once the port has the units that it calls |
| `rust-dialect` | Move it out of `#![dialect(Rust)]`, so that the build proves that it cannot panic |
| `not-total` | Make it `#[total]` |
| `no-contract` | State what it returns in an `ensures`, with the definitions in `specs/` |
| `not-accepted` | Nothing. A person reads the contract and runs `sistrum accept` |

## What the referee refuses

A refused check fails with exit status 1 and leaves the ledger's entries as they were.

- **A lost rung** (`rung-lowered`). A unit that reached a rung keeps it. If a later change breaks the build, fix the change.
- **A changed contract** (`contract-changed`). Once a person accepts a contract, its `ensures` and `requires`, its signature and everything in `specs/` are frozen. If the contract is wrong, say so and stop. Only a person can accept another.
- **An option that takes a proof away** (`forbidden-build-option`): `proved`, `unproved` or `axioms` in a Bazel file.
- **A changed original** (`original-changed`).

Never weaken a contract or strengthen a `requires` to get a pass. If a goal cannot be proved, leave the unit at its rung and say which goal is open and why.
