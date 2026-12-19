//! Every case of `rule`, compared by the exact ruling.
//!
//! The old and the new entry each have six possible rungs: none, then the
//! five. That gives 36 pairs. Each is crossed with the five things that can
//! happen to a contract, which gives 180 cases. The expected ruling comes from
//! the table below and not from `rule`, so that the two can disagree.
//!
//! Comparing only `is_allowed` is not enough. A rule that checks the contract
//! before the rung allows and refuses the same 180 cases, and gives the wrong
//! reason in 30 of them. The last test here keeps those two numbers true.

use sistrum_core::{Digest, Entry, Ruling, Rung, rule};

const RUNGS: [Option<Rung>; 6] = [
    None,
    Some(Rung::Builds),
    Some(Rung::Agrees),
    Some(Rung::Safe),
    Some(Rung::Total),
    Some(Rung::Contracted),
];

const A: Digest = [0xaa; 32];
const B: Digest = [0xbb; 32];

const ALLOWED: u8 = 0;
const LOWERED: u8 = 1;
const CHANGED: u8 = 2;

/// What can happen to a contract, with the ruling when the rung is not lowered.
const MOVES: [(&str, Option<Digest>, Option<Digest>, u8); 5] = [
    ("absent", None, None, ALLOWED),
    ("added", None, Some(A), ALLOWED),
    ("removed", Some(A), None, CHANGED),
    ("unchanged", Some(A), Some(A), ALLOWED),
    ("changed", Some(A), Some(B), CHANGED),
];

fn code(ruling: Ruling) -> u8 {
    match ruling {
        Ruling::Allowed => ALLOWED,
        Ruling::RungLowered => LOWERED,
        Ruling::ContractChanged => CHANGED,
    }
}

/// The 180 cases: the positions of the old and new rungs in `RUNGS`, the
/// name of the move, the two entries, and the ruling that is expected.
fn cases() -> Vec<(usize, usize, &'static str, Entry, Entry, u8)> {
    let mut cases = Vec::new();
    for (old_at, old) in RUNGS.iter().enumerate() {
        for (new_at, new) in RUNGS.iter().enumerate() {
            for (name, before, after, kept) in MOVES {
                let expected = if new_at < old_at { LOWERED } else { kept };
                cases.push((
                    old_at,
                    new_at,
                    name,
                    Entry {
                        rung: *old,
                        contract: before,
                    },
                    Entry {
                        rung: *new,
                        contract: after,
                    },
                    expected,
                ));
            }
        }
    }
    cases
}

#[test]
fn every_case_gets_the_exact_ruling() {
    let mut counts = [0usize; 3];
    for (old_at, new_at, name, old, new, expected) in cases() {
        assert_eq!(
            code(rule(old, new)),
            expected,
            "from rung {old_at} to {new_at}, contract {name}"
        );
        counts[expected as usize] += 1;
    }
    // 15 of the 36 pairs lower the rung, whatever happens to the contract.
    assert_eq!(counts, [63, 75, 42]);
}

#[test]
fn a_change_in_any_bit_is_a_changed_contract() {
    for at in 0..32 {
        for bit in 0..8 {
            let mut changed = A;
            changed[at] ^= 1 << bit;
            let ruling = rule(
                Entry {
                    rung: None,
                    contract: Some(A),
                },
                Entry {
                    rung: None,
                    contract: Some(changed),
                },
            );
            assert_eq!(code(ruling), CHANGED, "byte {at}, bit {bit}");
        }
    }
}

/// The ratchet with its two checks in the wrong order.
fn contract_first(old: Entry, new: Entry) -> u8 {
    if let Some(accepted) = old.contract
        && new.contract != Some(accepted)
    {
        return CHANGED;
    }
    let height = |rung: Option<Rung>| rung.map_or(0, |reached| reached.number() + 1);
    if height(new.rung) < height(old.rung) {
        return LOWERED;
    }
    ALLOWED
}

#[test]
fn comparing_only_permission_would_miss_a_wrong_reason() {
    let mut permission_differs = 0;
    let mut reason_differs = 0;
    for (_, _, _, old, new, expected) in cases() {
        let wrong = contract_first(old, new);
        if (wrong == ALLOWED) != (expected == ALLOWED) {
            permission_differs += 1;
        }
        if wrong != expected {
            assert_eq!(expected, LOWERED);
            reason_differs += 1;
        }
    }
    assert_eq!(permission_differs, 0);
    // The 15 lowering pairs, each with a removed and with a changed contract.
    assert_eq!(reason_differs, 30);
}
