# How to learn from a Rust port to Rattle

Use this checklist when a port raises a performance question. It is an optional
experiment for the person or agent doing the port. It adds no command, ledger
field or rung to Sistrum. A slow port can satisfy its contract. A fast port
still needs the same checks.

## Start with one decision

Write down the change, the workload that should benefit, the cost you expect to
remove and the result that would make you drop the idea. Pick the primary
measure before running anything. For example, use peak resident memory for a
smaller representation, elapsed time per request for a faster service, or time
to a checked verdict for a change to the proof workflow.

Keep three clocks separate. A faster binary, a shorter proof build and fewer
minutes of agent work are three different results. For proof work, log queue
time, build time, cache state and failed attempts separately. Compare agents
with the same task, model, budget and worker conditions. Keep the first failure
and the smallest public input that reproduces it for the next agent.

## Check behavior before spending worker time

1. Pin the original Rust revision, toolchains, features and input set. Write down
   which outputs matter, including errors, diagnostics and side effects. Let
   the referee own the recordings and run the held-out checks. Use public
   development cases for tuning and keep private inputs out of reports.
2. Run the cheapest checks first. Build the changed unit, replay public cases,
   then request the appropriate proof on the pinned worker. Keep the source
   digest, exact commands, exit statuses and proof receipt together. A failed
   worker launch leaves the proof open.
3. Try a deliberately wrong implementation in a disposable copy against the
   unchanged specification. Check that it fails for the intended reason. A
   syntax error tells you nothing about the strength of the contract.
4. Report agreement separately for each observable. If a required comparison
   fails, save the difference and stop the adoption decision. Preserve the
   original oracle. An earlier experiment can already disagree with it.

For a first exercise, use `sistrum-core::rule`. The old and new rungs each
have six possibilities including absence. Cross the 36 pairs with five
contract transitions (absent to absent, added, removed, unchanged, changed).
Compare all **180** public cases by the exact `Ruling`. A mutant that checks a
contract change before a lowered rung passes all 180 boolean permission
checks. Comparing the exact reason catches **30** wrong answers. Each of the
15 descending rung pairs can coincide with either removal or replacement of
a contract. In both cases the result must be `RungLowered`. Test a one-byte
change at every digest position separately. These finite checks leave the
general proof to Rattle and the contract review to a person.

## Locate the cause of a speed difference

| Build | What to hold fixed | Question |
|---|---|---|
| A | Original Rust with its deployed allocator and flags | What does a user pay today? |
| B | Port-compatible source built with rustc under comparable settings | What did adapting the source change? |
| C | The same port built with Rattle | What changed with the toolchain and runtime? |

Compare A with B, B with C, and A with C on identical inputs. Record any
allocator, representation or feature differences. If B cannot build, mark
that contrast unavailable. A versus C alone cannot isolate the compiler.
For a new optimization, also compare with the previous working version using
the same toolchain. Measure cumulative gains directly against A.

The [parser comparison][parser] found Rattle ahead on eight of nine inputs
with default allocators, but only three against the Rust CLI allocator.
The [evaluator comparison][eval] explains which parts of the port differed.
The performance experiments below kept Rust fixed. They offer ways to
investigate a port, without establishing a Rattle speed advantage.

## Run the smallest experiment that can disprove the idea

| Question | Cheap check | Evidence from sasso-rattle |
|---|---|---|
| Does the work cost enough to matter? | Count allocated bytes separately from calls. | [429,320 clones][storage] requested just 7,732 bytes on Bulma. |
| Does the path run in practice? | Measure the distribution of input sizes, depths and misses first. | [128 nested scopes][bindings] gave 16.30–16.68×. Real frameworks reached depths of nine and seven and gained 1.03–1.04×. |
| What really stays constant? | Keep the input shape and vary one key or argument. Compare whole-result caching with reuse of just the fixed work. | [Rotating the key][partial] removed a gain above 10×. Neither framework hit the fixed-key cache. |
| Do the checks pay for themselves? | Count extra lookups, invalidations and fallback work. Time a build without counters. | [Finer invalidation][bindings] raised direct reads on Bulma from 121,093 to 130,363 but added 0.57% user instructions. |
| What does a cache retain? | Replay fill, edit, revert, dependency change and a new session. Compare each result with a fresh run. | [Changing one binding][modules] was 59–67× faster than the previous warm session with the library unchanged. Initial construction still evaluated the library. |
| Did we compare every observable? | Collect output bytes, status and diagnostics independently, then inspect each difference. | [13,841 inputs][bindings] matched the previous driver on CSS and status. Four had different stack overflow diagnostics. |

Pair a representative workload with a stress case and a nearby case that
defeats the shortcut. If representative inputs never take the path, record
the limited scope before investing in more specialization. A negative result
should say what new evidence would justify trying again.

Time original and candidate in alternating order such as A, B, B, A. Repeat
and retain all samples. Report the median and range with the machine and
timer boundary. Separate fresh processes, repeated work in one process and
edits that reuse earlier results. State which I/O and cache setup are included.
Show time, instructions and memory independently. If timing reverses across
runs, report the uncertainty.

## Leave a handoff another agent can use

Copy this into the experiment report, outside the protected ledger. Link to
referee receipts where available. Leave missing checks explicit.

```text
Decision to make and criterion for stopping:
Unit, pinned revisions, toolchains, flags, allocator and worker:
Public workload, stress case and case that defeats the shortcut:
Observable results, omitted features and outstanding differences:
Commands, exit statuses, proof receipt and contract under review:
Baseline, previous version, candidate and measurement boundary:
Calls, hits, misses, fallback cost and input distribution:
Raw samples, elapsed time, instructions and peak memory:
Decision, uncertainty and smallest next check:
```

If the useful outcome is a change to the original Rust crate, replay its
checks on that exact revision. A proof for a Rattle implementation applies
only to the code and specification it checked.

[parser]: https://github.com/momiji-rs/sasso-rattle/blob/ecd9ecb82e319d1ae7492892f2bb09fa591fcfaa/results/parser/README.md
[eval]: https://github.com/momiji-rs/sasso-rattle/blob/ecd9ecb82e319d1ae7492892f2bb09fa591fcfaa/results/eval/README.md
[modules]: https://github.com/momiji-rs/sasso-rattle/blob/ecd9ecb82e319d1ae7492892f2bb09fa591fcfaa/results/modules/README.md
[storage]: https://github.com/momiji-rs/sasso-rattle/blob/ecd9ecb82e319d1ae7492892f2bb09fa591fcfaa/results/storage/README.md
[partial]: https://github.com/momiji-rs/sasso-rattle/blob/ecd9ecb82e319d1ae7492892f2bb09fa591fcfaa/results/partial/README.md
[bindings]: https://github.com/momiji-rs/sasso-rattle/blob/ecd9ecb82e319d1ae7492892f2bb09fa591fcfaa/results/bindings/README.md
