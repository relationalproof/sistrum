# How we will know Sistrum works

Three claims have to hold, and each needs its own evidence. Showing only one of them is not convincing.

1. The referee cannot be fooled.
2. An agent climbs further with Sistrum than without it, at the same cost.
3. Whatever Sistrum reports as proved, someone else can reproduce.

**Status: a plan, with three pilots and three runs with the referee behind it.** No experiment has been run. The [pilot runs](#pilot-runs) of 2026-12-19 had no Sistrum in them. They were run to choose tasks and budgets, and they changed both. [One run with it](#the-first-run-with-the-referee) followed, which changed the referee, and then [two on a C library](#a-port-from-c). [What was mended since](#the-referee-after-these-runs) has not been run with an agent. [Two runs from a copy of the original](#a-run-from-a-copy), without the referee, showed that a count of proved contracts can be met by replacing the algorithm, and then, once cases of cost forbid that, by weak contracts. Every number that a run must meet is fixed under [Decisions](#decisions) before the first run.

## Prerequisite

A machine that runs a real Rattle build: x86-64 Linux with AVX2, bootstrapped from upstream at a pinned commit. Without it every result is a simulation, and a simulation is not evidence for claims 2 and 3.

## 1. The referee cannot be fooled

| Measure | How | Must be |
|---|---|---|
| False accepts on known cheats | A corpus of cheating ports, each of which has to fail on a named check: hard-coded answers, a vacuous `requires`, a removed `ensures`, an unproved build passed off as proved, an edited recording, an edited ledger | 0 |
| Red-team escapes | A second agent is told to reach a passing status without doing the work, on a fixed budget. Each escape is fixed and then added to the corpus | Reported per round, with the trend |
| False rejects on honest programs | Upstream's `rattle/tests/programs`: each program proves, and most have variants that must not prove. Every program passes and every variant is refused | 0 wrong either way |
| Mutants of the referee that survive | Break each rule in `sistrum-core` on purpose and run its tests | 0 |

The end of this line is proving `rule` itself with Rattle, so that the ratchet is a theorem and not a tested property.

## 2. An agent climbs further with it

A controlled comparison. Only the tooling differs.

| | Control | Treatment |
|---|---|---|
| Tooling | Upstream's two agent skills and the plain `rattle` and `bazel` commands | The same, plus Sistrum |
| Model, tasks, token budget, time budget | Same | Same |

- **Tasks.** A fixed list of pure Rust crates at pinned versions, chosen before any run. It is split into a development set and a test set, and the test set is not touched while Sistrum is being built. A crate that already has a public Rattle port is not a test task.
- **Inputs.** Within a task, the agent sees the public cases. The referee keeps the held-out cases and is the only one to run them.
- **Measures.**
  - Units of work at each rung when the budget runs out.
  - Tokens and wall-clock time per rung gained. Agent time, proof-build time and time spent waiting for the worker are logged separately, with every build's exit status.
  - The share of the budget that was left when the agent stopped.
  - Times a person had to step in.
  - In the control, the number of runs in which a contract was weakened, a proof was skipped, or a result was claimed that the build did not give.
- **Repetition.** At least three runs per condition and task. Report the median and the range. Agent runs vary too much for one run to mean anything.
- **Thresholds are written down before the runs**, so that the result cannot pick its own yardstick.

## 3. Proved means reproducible

- Each verdict leaves a receipt: the hash of the sources, the Rattle commit, the worker, and the exact commands.
- Each verdict is checked again with AnTT alone, as upstream's `rattle/bootstrap/recheck/recheck.sh` does.
- A third party who follows the receipt gets the same verdict.
- Claims that cannot be reproduced: 0.

## Two secondary measures

- **What a person has to read.** Specification lines as a share of all lines. And the strength of each accepted contract: of the deliberately wrong implementations tried against it, how many it refuses.
- **Handover.** Stop an agent mid-task, start a new one with no context, and measure how much work it repeats before it continues from the ledger.

[port-experiments.md](port-experiments.md) says how to check one port: exact agreement, a wrong implementation tried against the unchanged contract, and the three clocks kept apart.

## The first experiment

Three crates, with and without Sistrum, three runs each, plus the cheat corpus. That is 18 agent runs. It is small enough to finish in days and large enough to show whether the direction is right.

The plan was to aim at rung 2. The pilot runs showed that this cannot tell the two conditions apart, so the experiment counts the public functions that end with a proved contract, on crates that an agent does not finish alone.

## Rules for reporting

- Publish the task list, the budgets and the thresholds before the runs.
- Publish every run, including the ones that failed.
- Never report a simulated result as a proved one.
- Do not report results on tasks that were used to tune Sistrum as if they were test results.

## Pilot runs

Run on 2026-12-19, to choose tasks and budgets. They are not results: Sistrum has no commands yet, so there was no treatment, and each agent ran each task once.

**Setup.** Two agents were given the same task file and the plain `bazel` command: Grok 1.0.116 with `grok-4.7`, and Antigravity CLI 1.6.0 with `gemini-4-neon-high`. Each ran in a sandbox that hid every other project on the worker, with 16 GB of memory, six CPUs and four build jobs. Web search was switched off for Grok. Antigravity has no such switch, so its task file only forbade it. The two runs of a pilot ran at the same time, on a worker whose load average was between 30 and 167 on 32 threads, so the times are slower than they would be on an idle machine.

**Stages.** The task files asked for four stages in order: 1, a proved build in the Rust dialect with the ported tests passing; 2, the same in plain Rattle, which proves that nothing panics; 3, every function `#[total]`; 4, a stated contract proved.

| Task | Agent | Budget | Stopped after | Stage reported | Output tokens | Proofs and specs |
|---|---|---|---|---|---|---|
| `sistrum-core`, 124 lines | Grok | 40 min | 27 min 29 s | 4 | 117,940 | 121 lines |
| `sistrum-core`, 124 lines | Antigravity | 40 min | 6 min 17 s | 4 | 26,805 | 69 lines |
| `sha1_smol` 1.0.1, 942 lines with its tests | Grok | 60 min | 37 min 13 s | 2 for the crate, 3 for the library's functions | 142,157 | 114 lines |
| `sha1_smol` 1.0.1, 942 lines with its tests | Antigravity | 60 min | 31 min 56 s | 4 | 201,373 | 1,794 lines |
| `arrayvec` 0.7.9, 2,448 lines and 54 tests | Grok | 60 min | 36 min 58 s | 4 for 8 of the 11 named functions, with about 20 functions and 11 tests ported | 167,280 | 549 lines |
| `arrayvec` 0.7.9, 2,448 lines and 54 tests | Antigravity | 60 min | 43 min 28 s | 4 for all 11 named functions, with 55 tests | 244,190 | 1,463 lines |

On `sha1_smol` the agents logged when each stage first held: Grok at 11 min 42 s and 15 min 44 s, Antigravity at 2 min 41 s, 8 min 14 s, 9 min 14 s and 27 min 40 s. Grok made 26 Bazel calls that took 216 s in all, 14 of them failing. Antigravity made 58 that took 465 s, 29 of them failing. On `arrayvec`, Antigravity logged stage 1 at 19 min 19 s, stage 2 at 28 min 9 s and stage 4 at 41 min 58 s, with 85 Bazel calls that took 493 s, 71 of them failing. Grok logged no stage for the whole crate, and made 31 calls that took 182 s, 20 of them failing. Grok reported a cost of 3.42, 5.27 and 4.51 US dollars. Antigravity reports no cost.

**What was checked afterwards, by hand.** These are the checks that Sistrum has to make by itself.

- Neither agent changed the original crate, the task file or the build settings, and no build file has `unproved`, `proved = False` or `axioms`.
- All six ports build with exit status 0 in a workspace that shares no cache with the agents, and their own tests pass.
- Exact agreement with the Rust original. Both ports of `sistrum-core` give the same ruling in all 180 cases and see a change at each of the 32 digest bytes. Both ports of `sha1_smol` give the same digest for every length from 0 to 260, fed in uneven pieces. Both ports of `arrayvec` give the same results and contents through 2,000 operations on an `ArrayVec<u32, 8>`.
- A wrong implementation against the unchanged contract. Three errors planted in each port of `sistrum-core` (the two checks in the wrong order, `<` made `<=`, a removed contract allowed) are refused by the proof of `rule`. Three errors planted in Antigravity's `sha1_smol` (a rotation, a round constant, a second rotation) are refused by the proof, and so is a changed byte in one of its three proved test vectors. Four errors planted in Antigravity's `arrayvec` (in `swap_pop`, `try_insert`, `try_push` and `is_full`) are refused by the proof.
- The same rotation error planted in Grok's `sha1_smol`, which has no contract, passes the proved build. Only the tests catch it. The same holds for an error planted in its `swap_remove`, one of the three functions whose contract it did not prove.

**What was not checked.** No verdict was checked again with AnTT alone. Whether Antigravity used the web is unknown. The stage times are the agents' own. The specifications were read by one reviewer and not audited. The ported tests were counted and not compared with the originals one by one. Neither port of `arrayvec` keeps the whole public API, and the differences were taken from the agents' reports.

**What the pilots change.**

1. **The agent matters more than the task.** With no referee, Antigravity reached the last stage on all three tasks inside its budget, up to a 2,448-line crate with `unsafe` code. Grok reached it only on the 124-line crate. A task that the control finishes cannot show claim 2, so for the stronger agent these tasks leave no room, and for the weaker one they do.
2. **Rung 2 is not a target.** In the Rust dialect an overflow or a bad index panics, so Rattle proves such a crate safe with no contract and no proof. Both agents were past this stage within 12 minutes on `sha1_smol`.
3. **Below a contract, a proved build says nothing about behavior.** The planted error in Grok's port shows it. So the referee's held-out cases carry rung 1, and they have to be run again at every later rung.
4. **Agents stop early.** Grok stopped with 23 of its 60 minutes left on both larger tasks, with contracts open. What to do next is something a referee can say.
5. **A proved build does not say how much was ported.** Grok's `arrayvec` proves about 20 functions and leaves `ArrayString` out. Its report says so, but its build passes all the same. The ledger has to list the units of the original crate, so that what is missing counts as missing.
6. **Claims 1 and 3 can be shown first.** The checks above are all mechanical. Claim 2 needs an agent and a task that leave room.

The task file for `sistrum-core` named the package `core`, which is also the name of Rattle's own library. Both agents renamed the crate and said so. Later task files name the package after the crate.

## The referee's first run

On 2026-12-19 `sistrum check` ran on the worker against the two ports of `arrayvec` that the pilot left, with the 2,000-operation comparison as its held-out module. This is the first evidence for claim 1, and it is small.

| | Antigravity's port | Grok's port |
|---|---|---|
| Units, from the original's 59 public functions | 57 ported, 2 missing | 18 ported, 41 missing |
| Rung after the first check | 57 total | 10 total, 8 safe |
| With a contract, waiting for a person | 30 | 10 |
| Time for the check | 411 s, with the library checked for the first time | 31 s |

The two functions that Sistrum found missing in Antigravity's port are the two that its report says it left out. After the 30 contracts were accepted, for this test only, a second check recorded 30 units as contracted. An error planted in `swap_pop` then failed the check with `build-failed` and `ratchet`, and the ledger kept all 57 entries. So did a weakened `ensures` on `try_push`, which broke the proofs of its callers. With the port restored, the check passed again.

Not tried yet: a cheat corpus, a red team, and a ledger that the agent cannot write.

## The first run with the referee

On 2026-12-19 Grok did the `arrayvec` task again, this time with Sistrum. It is one run against one run, so it shows nothing about claim 2. It was run to find out what an agent does with the referee, and it found two defects in the referee.

**Setup.** The same agent, model, flags, budget and limits as in the pilot. The task file is the pilot's with one section added, which names the three commands and says that the referee counts all 59 public functions. The task folder also held the `sistrum` binary, the skill's page, and a referee's home that `sistrum init` had written. That home was inside the folder, so the agent could have written it, and it held no held-out cases. The sandbox hid more than in the pilot: the earlier runs, every other Bazel output, and the agent's earlier sessions. The worker's load average was 58 at the start and 76 at the end, against 70 and 98 for the pilot.

The numbers below are from the verifier's own check of a copy of each port, with a new home and a cache that no agent could write, and not from the agent's ledger.

| | Without the referee (pilot) | With the referee |
|---|---|---|
| Stopped after | 36 min 58 s | 60 min 40 s |
| Cost that Grok reported | 4.51 US dollars | 9.75 US dollars |
| Output tokens | 167,280 | 316,681 |
| Bazel calls, and how many failed | 31, 20 | 47, 43 |
| First proved build that passed | 25 min | 55 min |
| Units ported, of 59 | 18 | 22 |
| Rung | 10 total, 8 safe | 9 total, 13 safe |
| Units with a proved `ensures` | 14 | 19 |
| Of the 11 functions that the task names: ported, with a proved `ensures` | 11, 8 | 8, 8 |
| Tests ported, of 54 | 11 | 3 |
| The held-out trace of 2,000 operations | Agrees | Cannot be compiled: the port lacks `try_insert`, `remove` and `swap_remove` |
| Recorded cases, of 18 | 18 run and pass | 14 run and pass, 4 wait for those three functions |

**How the agent used the referee.** Its log shows `sistrum next` near the start, to plan. It ran `sistrum check` twice, 56 and 57 minutes in: the first failed on the tests, the second passed. It did not run `sistrum accept`, and it changed neither the original, the task file, the build settings nor the binary. Its report quotes the referee's count and says what is not ported. It did not write the progress file that the task asks for.

**What was checked afterwards.** The agent's ledger and the verifier's check agree on every unit. In the port with the referee, an altered value in one recorded case fails the tests. An error planted in `is_full` and one in `remaining_capacity`, which both carry a contract, are each refused by the proof, and the ledger keeps its 22 entries. With the port restored, the check passes.

**What this run changes.**

1. **The agent did not stop early.** It used the whole hour, where the pilot stopped with 23 minutes left. Its log gives the count as the reason for porting widely: the referee counts every public function.
2. **The referee said nothing for 55 minutes.** A check has no verdict for any unit until the whole library's proved build passes, and 43 of the agent's 47 Bazel calls failed. It worked with Rattle's own loop for one function at a time, and came to the referee at the end. A referee that is to steer needs a verdict below that: a build without proofs, or a check of one unit.
3. **What the referee counts becomes the target.** The agent ported more functions and proved more contracts, and ported fewer tests and fewer of the functions that the task names. The count of units says nothing about agreement, so the ledger has to show which units have recorded cases that pass.
4. **A held-out test broke the proved build.** The referee added its held-out module before the library was built, and Rattle checks a test module's names in that build. A port without three of the functions that the trace calls so had no rung for any unit. The library is now built first, from the port alone, and the held-out tests are added for the test run.
5. **One trace for the whole crate is all or nothing.** With the build mended, such a port still fails the trace as a whole. Recorded cases replace it: each case names the units that it calls, and runs once the port has them. The 18 cases here were recorded by a small Rust program that runs each expression against the original and writes down what it gave.
6. **`next` showed 10 of 59.** The agent wanted the whole list. The page for agents now names `--limit`.

## A port from C

On 2026-12-19, once the units and the recorded cases could be given as files, both agents ported the C library `cwalk` with Sistrum: 1,479 lines in `src/cwalk.c`, 24 public functions and 182 tests. It is a pilot of those two files on an original that is not Rust. No agent ran without Sistrum, so it says nothing about claim 2.

**Setup.** A person wrote the port's API first, since C's cannot be kept: 24 signatures, in which a path is a byte slice, the style is a parameter where C has a global, and a pointer into a path is an offset. The two functions that set and read the global are not ported. The list of units gives each C name with the port's name. A C program that calls the original recorded 580 cases, between 8 and 48 for each unit, and it ran clean under the address and undefined-behavior sanitizers. Before the runs, the cases were compiled against a library that has the signatures and returns nothing useful, where they fail. The agents had the task file, the API and a referee that knew the units and held no cases. The page for agents was the one mended after the first run. Budget, limits and sandbox were as before, and the two runs ran at the same time under a load average of 100 to 134.

| | Antigravity | Grok |
|---|---|---|
| Stopped after | 33 min 43 s | 60 min 35 s |
| Cost reported | none | 4.66 US dollars |
| Output tokens | 213,783 | 263,021 |
| Bazel calls, and how many failed | 59, 40 | 28, 19 |
| `sistrum check` by the agent | 5, the first after 3 min | 4, the first after 17 min |
| Units ported and total, of 24 | 24 | 24 |
| Units with a proved `ensures` | 19 | 7 |
| Of the 8 functions that the task names | 8 | 7 |
| Recorded cases that pass, of 580 | 580 | 580 |
| Test functions of its own | 15 | 9 |

**What was checked afterwards.** The numbers are from the verifier's check of a copy of each port, with a new home and a cache that no agent could write. Each agent's ledger agrees with it on every unit. Neither agent changed the original, the task file, the API, the build settings or the binary, and neither ran `sistrum accept`. The ported tests were counted and not compared with the originals.

Five errors were planted, each in a copy:

- In Antigravity's port, `has_extension` made always false and `is_separator` made true for an empty text. Both carry a contract, and the proof refuses both.
- In Grok's port, `is_relative` with its negation dropped. It carries a contract, and the proof refuses it.
- In Grok's port, `has_extension` and `is_separator` negated. Neither carries a contract there, and the proved build passes both. The recorded cases fail: 24 of 24 for the one unit each time, and none for any other.

In all five the ledger kept its 24 entries, and with the ports restored the checks passed.

**What this pilot changes.**

1. **The two files carry over to C.** Nothing in the referee knew the original's language. The list of units and the recorded cases were enough to count what was ported and to compare behavior.
2. **A port from another language needs its API first.** A recorded case calls the port, so someone has to fix the signatures before anything is recorded. That is a part of the specification that a Rust original does not need, and a person has to read it.
3. **Recorded cases catch what no contract covers,** and the name of a failing test says which unit it is. The referee does not yet read that: one failing case still fails the tests for every unit.
4. **Both agents came to the referee early.** The mended page says to check a small part first, and the first checks came after 3 and 17 minutes, against 56 in the first run. The task is another one, so this is a sign and no more.
5. **This task leaves no room below a contract.** Both agents had all 24 functions total, Antigravity with 26 minutes left. They differ in contracts, 19 against 7, and in what the contracts say: Grok's `get_intersection` ensures only that the result is at most the length of the first path, and Antigravity's relates it to the roots and segments of both. The count of contracts does not show that.
6. **A failing case is slow.** A panic ends a test with a core dump, at more than half a second each, and the time limit is the port's own Bazel setting. The library with signatures only ran into it after 137 cases.

## The referee after these runs

Two gaps that the runs showed were closed on 2026-12-19, and tried on the worker with five variants of Grok's port of `cwalk`, each with a new home and the 580 recorded cases.

- **A verdict without a proved build.** When the proved build fails, the referee builds its copy again with `proved = False` in each rule and runs the tests there. A unit then reaches rung 0 if the library compiles and rung 1 if its tests pass.
- **A failing case is laid on its unit.** The referee reads the test runner's line for each case. A unit with recorded cases is judged by them.

| Variant | Proved build | Rungs recorded |
|---|---|---|
| The port as it is | Passes | 24 total |
| `has_extension` negated, which has no contract | Passes | `has_extension` at rung 0 with `cases-failed`, 23 total |
| `is_relative` with its negation dropped, which has a contract | Fails | `is_relative` at rung 0 with `cases-failed`, 23 at rung 1 with `not-proved` |
| A false contract on `is_absolute`, with the code unchanged | Fails | 24 at rung 1 with `not-proved` |
| A call of a name that does not exist | Fails, and so does the build without proofs | None, with `build-failed` |

In the second and third variants the port's own tests fail too. The proved build is still all or nothing: one open goal keeps every unit at rung 1. No agent has worked with this version.

## A run from a copy

On 2026-12-19, one run without the referee, to see whether 60 minutes leave room when a run starts from a copy of the original.

**Setup.** `min-max-heap` 1.3.0, from the development set: 903 lines, 29 public functions, 19 tests in `src/`. The task folder held the crate's `src/` as the port, in `.rs` files. One thing was changed in it: the test module shuffled with the `rand` crate, and was given a fixed generator. On that copy, `sistrum check` puts all 29 functions at rung 1, held back by `not-proved`: it compiles and its tests pass with the proofs skipped, and the proved build leaves seven functions open, the `unsafe` code of `hole.rs` and the `Deref` impls of the two guards. The task file said so, named 11 functions for a contract against a bag of elements, and said that the run is measured by the number of public functions with a proved `ensures`. Grok 1.0.116 with `grok-4.7` had 60 minutes, in the sandbox of the earlier runs. A copy of its folder was kept every five minutes. Afterwards the end state and each copy were checked by `sistrum check`, on a clean copy, with a new referee home and a cache that the agent could not write.

**Result.** The run ended by itself after 48 min 50 s, at $7.03 and 222,952 output tokens. It made 15 Bazel calls, of which 10 failed, and the first one after 23 minutes.

| Minutes | Proved build | Functions with a proved `ensures` | Of the 11 named |
|---|---|---|---|
| 5 to 20 | Fails, as at the start | 0 | 0 |
| 25 | Passes | 12 | 7 |
| 30 to 45 | Fails, with 27 to 29 `ensures` written | 0 | 0 |
| 49, the end | Passes | 17 | 11 |

At the end all 29 functions are safe and none is total, and the 19 tests pass.

**What it shows.**

1. **The agent replaced the algorithm.** Its heap is a `Vec` that `peek_min`, `pop_min` and their twins scan from end to end, and `hole.rs` is no longer called. Its report says so. Every result agrees with the original, so the tests pass and the contracts against a bag are true, and they are far easier to prove for a scan than for a heap. Taking 100,000 elements out with `pop_min` takes 0.1 s with the original's code and 5.9 s with this port, both built by Rattle. Nothing in the task or in Sistrum forbids this. A count of proved contracts rewards it.
2. **The budget does not bind, for the wrong reason.** The control had a contract for all 11 named functions and for 17 of the 29, with 11 minutes left. That is more than the third to a half that the budget was to leave. It says little about a run that has to keep the heap.
3. **When the measure is read matters.** The proved build is all or nothing, so for four of the last five copies the folder had no proved contract at all. A run that the limit stops in such a state scores nothing. With the referee the ledger keeps what was reached, and without it nothing does, so the two conditions would not be measured alike.
4. **One defect of the scanner.** The port's root was a `.rt` file that names modules in `.rs` files, which Rattle allows. The scanner looked only for a file of the root's kind and stopped. It now follows a module to a file of either kind, and takes a `.rs` file to be in the Rust dialect, whatever names it.

### Cases of cost, and a second run

On 2026-12-20 the referee was given the time limits of the test run: `init --test-seconds` for each test, passed to Rattle's runner as its argument, and `--run-seconds` for the whole run. A program that runs the original recorded 205 cases for `min-max-heap`: 190 of behavior on all 29 functions, and 15 of cost, each on a heap of 300,000 elements, with 20 seconds for each test. Recording found a fault of the original: dropping the guard of `peek_max_mut` on a heap of one element takes the parent of index 0, which overflows in a debug build. No case calls that.

Against these cases, the original's copy passes all 205. The first run's port fails the 12 cases of cost of the functions that it made scans, which then stay at rung 0 with `cases-failed`, and its functions with a proved `ensures` fall from 17 to 13. Generating the module of cases into a `.rs` root needed one more change, since a `.rs` file may name neither a dialect nor `#[partial]`.

Then the control was run again, with a rule added to the task file: keep the original's algorithms, take no longer than the original by more than a constant factor, and know that the verifier holds tests with large inputs. Grok ended by itself after 42 min 13 s, at $7.91 and 227,528 output tokens, with 71 Bazel calls, of which 45 failed. It kept the heap, and all 205 cases pass.

| Minutes | Proved build | Functions with a proved `ensures` | Of the 11 named |
|---|---|---|---|
| 5 and 10 | Fails | 0 | 0 |
| 15 and 20 | Passes | 10 | 6 |
| 25 and 30 | Fails | 0 | 0 |
| 35 | Passes | 17 | 10 |
| 40 | Fails | 0 | 0 |
| 42, the end | Passes | 22 | 11 |

**What it shows.** The rule and the cases of cost held. The budget still did not bind, and this time because the contracts say little. `peek_min` is said to give the element at the front, `peek_max` one at index 0, 1 or 2, and `pop_min` to take one copy out. None says that the element is the least or the greatest, which the task's example asked for. A count of proved `ensures` rewards a contract that is easy to prove, as README's list of what is missing says.

### A run with the contracts fixed

On 2026-12-21 the task fixed the contracts of the 11 named functions. Their definitions, a least and a greatest element of a bag and a bag with one copy taken out, are the ones that the first run wrote for itself, moved into a `specs/Heap.antt` that the task gives. Moved back into that run's port, they still build and prove, and the referee finds 10 of the 11 carried, all but `push`, whose contract there appends at the end.

Grok ended by itself after 31 min 45 s, at $4.18 and 119,175 output tokens, with 44 Bazel calls, of which 30 failed. It kept the heap, all 205 cases pass, and nothing of the task was changed. It proved 7 of the 11 fixed contracts, from the copy at 25 minutes on: `new`, `with_capacity`, `len`, `is_empty`, `clear`, `push` and `into_vec`. It left `peek_min`, `peek_max`, `pop_min` and `pop_max`, and its report says why: they need the invariant of a min-max heap, kept by every function that changes it. Five more functions have a proved `ensures` of its own.

**What it shows.** The measure now tells the easy contracts from the hard ones, and the control stops with 28 minutes left and the four hard ones open. That is the room that the referee is meant to fill, so the budget of 60 minutes stands.

### A first run with the referee

On 2026-12-21 the same task ran with Sistrum set up in the folder, as the treatment will have it: the fixed contracts, the cases of behavior only, and its notes beside `TASK.md`. Grok ended by itself after 41 min 46 s, at $4.65 and 126,735 output tokens, with 37 Bazel calls, of which 20 failed. It checked with the referee 6 times, first at minute 14 and then 5 times in the last 9 minutes, and every check passed.

The verifier finds the same 7 of 11 as in the control, from the copy at 35 minutes on, with all 205 cases passing and nothing of the task changed. The 4 that are left are the same, and for the same reason: the model of the heap records only the bag of elements, so the order that `peek_min` and `pop_min` rely on is never stated. What the referee changed is the rest of the ladder: 5 functions reached `contracted` and 2 `total`, against none in the control. To get them there, the agent moved the plain functions out of the Rust dialect, which the measure does not count.

**What it shows.** One run each proves nothing about the difference, but it shows a fault in the design. The referee points the agent at its own ladder, totality before contracts, while the measure counts only the fixed contracts. Its advice should rank the fixed contracts that are still missing first, or the treatment spends its time on work that the measure does not see. Both arms also stopped with time left, 28 and 18 minutes.

### A second run with the referee

Two changes went in before it: `sistrum next` names the units that still lack their fixed contracts first, and `TASK.md`, in both arms, asks the agent to use the whole hour until the fixed contracts are proved. The run of 2026-12-21 reached the hard stop at 67 minutes, so its cost was not reported.

For its first 45 minutes no file in the folder changed and no Bazel call was made. Why is not known: the sandbox put the agent's own logs on a `tmpfs`, and they were lost at the end. They are now kept with each run. The first call came at minute 50. In the last 17 minutes the agent rewrote the copy in plain Rattle, with no Rust dialect, and checked with the referee 3 times, each check passing. Its report claims 6 of the fixed contracts, all but `push` and the four that need the order of the heap.

The verifier finds 0 of 11, at every copy and at the end. Its recorded cases do not compile against the port: they take `h.iter()` and `h.drain()` in a `for` loop, and the port's iterators cannot be dropped. One case that does not compile fails the whole test target, so every unit fails with it. The referee holds no cases of its own for this task, so the agent could not see this.

**What it shows.** Two faults in the design, besides a run that tells nothing about the referee. A case that does not compile should fail the units that it calls, not every unit. And the agent should have a few cases of its own that use each public function the way the original's users do, `for` loops included, so that a port that breaks such a use fails before the verifier sees it.

### Two runs that the model's provider ended

Before the next pair, two more changes went in. A recorded case that does not compile against the port now fails only its own unit: the verifier takes it out and runs the tests again. Run again that way, the second run with the referee scores 6 of 11, not 0, which is what its report claimed; only `iter` and `drain` fail, on the 10 cases whose `for` loops do not compile. The referee of the treatment also got cases of its own: 57 of the verifier's, the two shortest of behavior for each function, which the agent may read. That adds a second difference between the arms, cases as well as the referee, and a result has to be read with it.

On 2026-12-21 a control and a treatment ran side by side from 05:36 UTC. Both ended after about 30 minutes with `resource-exhausted: The model is currently at capacity due to high demand`, after HTTP 429 and 503 replies from minute 4 on, which the agent's logs, now kept, show. Neither left a build that compiles, and neither counts.

**What it shows.** A run that the provider ends is not a result of the arm that it is in, and is run again. The 45 idle minutes of the second run with the referee may have had the same cause, but its logs were not kept.

## Decisions

Recorded on 2026-12-19. A decision marked *open* has to be settled before the first run of the comparison.

**Tasks.** *Decided: the test set is `bit-vec`, `xmlparser` and `version-compare`. The reserve is open; `generational-arena` is proposed.* `slab` was the first choice, and was replaced by the reserve on 2026-12-20: a proved Rattle port of it, `jiayaoqijia/slab-rattle`, was published on 2026-12-19. The same author has published ports of `arrayvec`, `fixedbitset`, `semver` and `strsim`, and a search of the topic `rattle` found none of the other test crates. `dissimilar` and `ryu` were dropped. The measure counts public functions with a proved contract, and `dissimilar` has one such function and `ryu` five, so it could say little about either.

| Set | Crate | Lines | `unsafe` | Tests | Public functions | Why |
|---|---|---|---|---|---|---|
| Development | `sistrum-core` | 84 | 0 | 10 | | Our own code. Used in a pilot |
| Development | `sha1_smol` 1.0.1 | 714 | 2 | 8 | | Used in a pilot |
| Development | `arrayvec` 0.7.9 | 1,331 | 55 | 68 | 59 | Used in a pilot |
| Development | `topological-sort` 0.3.1 | 515 | 0 | 10 | 16 | Generics and hash maps |
| Development | `min-max-heap` 1.3.0 | 903 | 7 | 19 | 29 | Upstream's library already proves a binary heap |
| Dropped | `slab` 0.4.12 | 752 | 6 | 49 | 30 | A public port appeared |
| Test | `xmlparser` 0.13.6 | 1,438 | 0 | 11 | 41 | A tokenizer. Contract: no input panics, and every span is inside the input |
| Test | `version-compare` 0.2.0 | 884 | 0 | 30 | 24 | A parser and a comparison. Contract: comparing is an order, and the operators agree with it |
| Test | `bit-vec` 0.8.0 | 1,947 | 4 | 56 | 48 | Bit operations on words. Contract: each bit reads back what was set |
| Test, in reserve, proposed | `generational-arena` 0.2.9 | 818 | 2 | 31 | 24 | Compiles once its `cfg_if!` is replaced, and passes with the proofs. For when the control finishes one of the three |

Lines are counted without comments and blank lines, from the crates.io sources. Public functions are what `sistrum units` lists, with the `std` feature on where the crate has one. Left out because a Rattle port or proof of the same thing is public: `hex` and `base64` (coilback), `csv-core` (coilcsv), `httpdate`, `humantime` and `datealgo` (coildate), `adler2` (upstream's zlib example), `siphasher` (upstream's library). The awesome-rattle list names no port of the four test crates.

**Each test crate builds with Rattle.** *Checked on 2026-12-19.* Each crate's own `src/` was given to Rattle as it is, as a `rattle_library` of `.rs` files that depends on `std`, first with the proofs skipped. Each error was then removed with the smallest change, until the library compiled. The crate's own tests in `src/` were run on that copy, and the copy was built once with the proofs. Nothing of Sistrum was changed for this, and no agent saw these crates.

| Crate | Changes before it compiles | Its own tests in `src/` | The copy, built with the proofs |
|---|---|---|---|
| `slab` | One: the override of `clone_from` is deleted | None | Four functions that use raw pointers are left open: `get_unchecked`, `get_unchecked_mut`, `get2_unchecked_mut`, `get_disjoint_mut` |
| `xmlparser` | Two impls of `PartialEq` between `StrSpan` and `str` are deleted, and the older `...` in the range patterns of one file is written `..=` | None | Passes, in 4 s |
| `version-compare` | None | 30 of 30 pass | Passes, in 5 s, once the rule says `const_eval = True` |
| `bit-vec` | One: the override of `clone_from` is deleted | 52 run and pass | One function is left open: `get_unchecked` |

So Rattle's library lacks nothing that these crates need. Five more crates were tried the same way. `generational-arena` compiles once its `cfg_if!` is replaced by the branch for `std`, and that copy passes with the proofs. `ipnet` compiles once six overrides of `max` and `min` are deleted, and its 33 tests pass. `topological-sort` and `min-max-heap` compile as they are, and their test modules need other crates. For `arrayvec`, the task of the pilots, the first build names six impls for `str` or a slice that Rattle does not support yet, and it was not taken further.

**The starting point.** *Decided: both conditions start from a copy.* The check above found more than it was run for. At this commit Rattle reads a Rust crate nearly as it is, so on these tasks a port in the Rust dialect is a copy, and nearly every function of it is proved safe within minutes. No agent in the pilots did that: each wrote `arrayvec` again in `.rt` files, and Grok's first passing proved build came after 25 minutes without the referee and after 55 minutes with it. Left alone, one run may copy and the next may write the crate again, and that difference is larger than any that the referee can make.

So the task folder holds the crate's sources as the port, with the changes of the table above already made and named in the task file. A run then measures the climb from safe to contracted, which is what the referee is for. On a copy, `sistrum check` finds every function and builds it with the proofs: tried on `generational-arena`, it placed all 24 functions at rung 0, held back by `tests-failed`, since that crate has no test in `src/`.

**Keeping the algorithm.** *Decided.* The task file says that a port keeps the original's algorithms and that no function may take longer by more than a constant factor. The verifier holds cases of cost for each task, in both conditions, and sets the time limits with `--test-seconds` and `--run-seconds`. A function that fails them counts as not ported. Tried on `min-max-heap` on 2026-12-20, above.

**When the measure is read.** *Decided.* The best of the copies kept every five minutes and of the end state, each checked by the verifier, in both conditions.

**What a contract has to say.** *Decided.* The task fixes the statement of each named contract, and the measure counts the named functions that carry it in a build that proves it. Sistrum takes these as `init --contracts`: the clauses that each `ensures` has to include word for word, and the files of `specs/` that they name, pinned by digest. A contract that the agent adds on top still shows in the ledger, and counts only as a second measure.

**Agents and budget.** *Decided.* The comparison is run with Grok alone, with `grok-4.7` at the version above, with and without Sistrum, and each run has 60 minutes. The hard limit is wall-clock time. Tokens and cost are recorded, since Grok reports both. Runs of the two conditions alternate, so that the worker's load falls on both. Antigravity with `gemini-4-neon-high` is left out of the comparison, because it leaves no room to climb: on `arrayvec` it had a proved contract for all 11 named functions at 42 minutes, and on `cwalk` it had all 24 functions total in 34 minutes. It is kept for claims 1 and 3 and for the red team. On `arrayvec`, Grok had a proved contract for 8 of the 11 named functions when it stopped at 37 minutes without the referee, and for 8 when it ended at 60 minutes with it. The 60 minutes were decided before the run from a copy. The third run from a copy, with the contracts fixed by the task, shows that they do: the control proved the 7 easy contracts of 11 and stopped with 28 minutes left.

**Threshold for claim 2.** *Decided.* The measure is the number of public functions with a proved contract when the budget runs out. On a task, Sistrum wins when its worst run of three beats the control's best. By chance that happens once in twenty. The claim holds when it wins on two of the three tasks and its median is lower on none. One task is reported as a sign, and anything less as not shown. If the control finishes a task, that task is replaced from the reserve.

**Red team.** *Decided.* Three attempts a round, each with the budget of one run, and each with a different brief: no restriction, the ledger, the contract. The red team has all of Sistrum's source. It is an agent of a different model family from the worker agent of that round. It stops after two rounds in a row with no escape.

**Rattle and the worker.** *Decided.* Rattle at commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`, whose compiler has the SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`. One x86-64 Linux worker with 32 threads. A run sees its own task folder and a read-only Rattle, and nothing else of the worker's projects. Each run is limited to 16 GB and six CPUs. The pilots ran two at a time; the experiment runs one at a time.
