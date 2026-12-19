//! Tests for the ratchet. They live outside `src/` so the crate's own sources
//! stay within what Rattle's Rust dialect is expected to accept.

use sistrum_core::{Digest, Entry, Rung, rule};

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

fn entry(rung: Option<Rung>, contract: Option<Digest>) -> Entry {
    Entry { rung, contract }
}

#[test]
fn numbers_round_trip() {
    for number in 0..=4u8 {
        let rung = Rung::from_number(number).expect("a rung for 0 to 4");
        assert_eq!(rung.number(), number);
    }
    for number in 5..=u8::MAX {
        assert!(Rung::from_number(number).is_none());
    }
}

#[test]
fn a_rung_is_never_given_back() {
    // Every ordered pair of rungs: allowed exactly when the new one is not lower.
    for (old_at, old) in RUNGS.iter().enumerate() {
        for (new_at, new) in RUNGS.iter().enumerate() {
            let ruling = rule(entry(*old, None), entry(*new, None));
            assert_eq!(
                ruling.is_allowed(),
                new_at >= old_at,
                "from {old_at} to {new_at}"
            );
        }
    }
}

#[test]
fn an_accepted_contract_is_frozen() {
    let rung = Some(Rung::Safe);
    assert!(rule(entry(rung, Some(A)), entry(rung, Some(A))).is_allowed());
    assert!(!rule(entry(rung, Some(A)), entry(rung, Some(B))).is_allowed());
    assert!(!rule(entry(rung, Some(A)), entry(rung, None)).is_allowed());
}

#[test]
fn one_differing_byte_is_a_change() {
    let rung = Some(Rung::Contracted);
    for at in 0..32 {
        let mut changed = A;
        changed[at] ^= 1;
        assert!(!rule(entry(rung, Some(A)), entry(rung, Some(changed))).is_allowed());
    }
}

#[test]
fn a_first_contract_may_appear() {
    // The ratchet does not decide who may add a contract; it only protects one that exists.
    let rung = Some(Rung::Total);
    assert!(rule(entry(rung, None), entry(rung, Some(A))).is_allowed());
}

#[test]
fn a_lowered_rung_is_reported_before_a_changed_contract() {
    let ruling = rule(
        entry(Some(Rung::Safe), Some(A)),
        entry(Some(Rung::Builds), Some(B)),
    );
    assert!(matches!(ruling, sistrum_core::Ruling::RungLowered));
}

#[test]
fn raising_the_rung_keeps_the_contract_check() {
    let ruling = rule(
        entry(Some(Rung::Safe), Some(A)),
        entry(Some(Rung::Total), Some(B)),
    );
    assert!(matches!(ruling, sistrum_core::Ruling::ContractChanged));
}
