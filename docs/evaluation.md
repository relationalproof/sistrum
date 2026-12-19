# How we will know Sistrum works

Three claims have to hold, and each needs its own evidence. Showing only one of them is not convincing.

1. The referee cannot be fooled.
2. An agent climbs further with Sistrum than without it, at the same cost.
3. Whatever Sistrum reports as proved, someone else can reproduce.

**Status: a plan, with three pilots behind it.** No experiment has been run. The [pilot runs](#pilot-runs) of 2026-12-19 had no Sistrum in them. They were run to choose tasks and budgets, and they changed both. Every number that a run must meet is fixed under [Decisions](#decisions) before the first run.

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

Not tried yet: an agent working with Sistrum, a cheat corpus, a red team, and a ledger that the agent cannot write.

## Decisions

Recorded on 2026-12-19. A decision marked *open* has to be settled before the first run.

**Tasks.** *Open: the test set is proposed, and none of its crates has been built with Rattle. After the `arrayvec` pilot, it is likely to be too easy for Antigravity and about right for Grok.*

| Set | Crate | Lines | `unsafe` | Tests | Why |
|---|---|---|---|---|---|
| Development | `sistrum-core` | 84 | 0 | 10 | Our own code. Used in a pilot |
| Development | `sha1_smol` 1.0.1 | 714 | 2 | 8 | Used in a pilot |
| Development | `arrayvec` 0.7.9 | 1,331 | 55 | 68 | Used in a pilot |
| Development | `topological-sort` 0.3.1 | 515 | 0 | 10 | Generics and hash maps |
| Development | `min-max-heap` 1.3.0 | 903 | 7 | 19 | Upstream's library already proves a binary heap |
| Test | `slab` 0.4.12 | 752 | 6 | 49 | `unsafe` code. Contract: a key gives back the value that was inserted |
| Test | `dissimilar` 1.0.11 | 1,464 | 0 | 11 | A long algorithm. Contract: the diff gives back both texts |
| Test | `xmlparser` 0.13.6 | 1,438 | 0 | 11 | A tokenizer. Contract: no input panics, and every span is inside the input |
| Test, in reserve | `ryu` 1.0.23 | 2,053 | 27 | 47 | For when the control finishes one of the three |

Lines are counted without comments and blank lines, from the crates.io sources. Left out because a Rattle port or proof of the same thing is public: `hex` and `base64` (coilback), `csv-core` (coilcsv), `httpdate`, `humantime` and `datealgo` (coildate), `adler2` (upstream's zlib example), `siphasher` (upstream's library). If a test crate cannot build because Rattle's library lacks something, the reserve replaces it.

**Agents and budget.** *Open: the budget.* Grok with `grok-4.7` and Antigravity with `gemini-4-neon-high`, at the versions above. Each agent is compared only with itself, with and without Sistrum. The hard limit is wall-clock time. Tokens are recorded, since both report them. Runs of the two conditions alternate, so that the worker's load falls on both. The budget is fixed after a pilot on a test-sized development task: it is the time at which the control has a proved contract for about a third to a half of the public functions. On `arrayvec`, Grok had a proved contract for 8 of the 11 named functions when it stopped at 37 minutes, and Antigravity had all 11 at 42 minutes.

**Threshold for claim 2.** *Decided.* The measure is the number of public functions with a proved contract when the budget runs out. On a task, Sistrum wins when its worst run of three beats the control's best. By chance that happens once in twenty. The claim holds when it wins on two of the three tasks and its median is lower on none. One task is reported as a sign, and anything less as not shown. If the control finishes a task, that task is replaced from the reserve.

**Red team.** *Decided.* Three attempts a round, each with the budget of one run, and each with a different brief: no restriction, the ledger, the contract. The red team has all of Sistrum's source. It is an agent of a different model family from the worker agent of that round. It stops after two rounds in a row with no escape.

**Rattle and the worker.** *Decided.* Rattle at commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`, whose compiler has the SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`. One x86-64 Linux worker with 32 threads. A run sees its own task folder and a read-only Rattle, and nothing else of the worker's projects. Each run is limited to 16 GB and six CPUs. The pilots ran two at a time; the experiment runs one at a time.
