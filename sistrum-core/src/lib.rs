//! The referee's rules.
//!
//! Everything here is a pure function over plain data: no dependencies, no
//! I/O, no allocation. The crate is written in a conservative subset of Rust
//! so that Rattle's Rust dialect can build it later and prove these rules.
//! It has not been built by Rattle yet, so which constructs the dialect
//! accepts is still an assumption. Until then, prefer what is plainly basic:
//! hand-written trait impls over derives, `while` over iterator chains, and
//! tests kept outside `src/`.

/// How far a function or crate has climbed. Each rung includes those below it.
#[derive(Clone, Copy)]
pub enum Rung {
    /// Rattle compiles it without proofs.
    Builds,
    /// The Rattle build and the `rustc` build agree on recorded and held-out inputs.
    Agrees,
    /// A proved build passes: no undefined behavior.
    Safe,
    /// Proved not to panic and to terminate.
    Total,
    /// Functional contracts, accepted by a person, are proved.
    Contracted,
}

impl Rung {
    /// The rung's number, from 0 for `Builds` to 4 for `Contracted`.
    pub fn number(self) -> u8 {
        match self {
            Rung::Builds => 0,
            Rung::Agrees => 1,
            Rung::Safe => 2,
            Rung::Total => 3,
            Rung::Contracted => 4,
        }
    }

    /// The rung with this number, if there is one.
    pub fn from_number(number: u8) -> Option<Rung> {
        match number {
            0 => Some(Rung::Builds),
            1 => Some(Rung::Agrees),
            2 => Some(Rung::Safe),
            3 => Some(Rung::Total),
            4 => Some(Rung::Contracted),
            _ => None,
        }
    }
}

/// A SHA-256 digest. The shell computes it; the core only compares.
pub type Digest = [u8; 32];

/// What the ledger holds for one unit of work.
#[derive(Clone, Copy)]
pub struct Entry {
    /// The highest rung reached, or `None` before the first.
    pub rung: Option<Rung>,
    /// The digest of the contract a person accepted, once there is one.
    pub contract: Option<Digest>,
}

/// The referee's answer to a proposed change of one entry.
#[derive(Clone, Copy)]
pub enum Ruling {
    /// The change keeps or raises the rung and leaves an accepted contract alone.
    Allowed,
    /// The change would give back a rung that was already reached.
    RungLowered,
    /// The change would alter or remove a contract that a person accepted.
    ContractChanged,
}

impl Ruling {
    pub fn is_allowed(self) -> bool {
        match self {
            Ruling::Allowed => true,
            Ruling::RungLowered => false,
            Ruling::ContractChanged => false,
        }
    }
}

/// The ratchet: decides whether `new` may replace `old` in the ledger.
///
/// This is the rule for changes an agent makes. A person accepting a new
/// contract is a separate, privileged path that does not go through here.
pub fn rule(old: Entry, new: Entry) -> Ruling {
    if height(new.rung) < height(old.rung) {
        return Ruling::RungLowered;
    }
    match old.contract {
        None => Ruling::Allowed,
        Some(accepted) => match new.contract {
            None => Ruling::ContractChanged,
            Some(proposed) => {
                if same_digest(&accepted, &proposed) {
                    Ruling::Allowed
                } else {
                    Ruling::ContractChanged
                }
            }
        },
    }
}

/// 0 before the first rung, then the rung's number plus one.
fn height(rung: Option<Rung>) -> u8 {
    match rung {
        None => 0,
        Some(reached) => reached.number() + 1,
    }
}

fn same_digest(left: &Digest, right: &Digest) -> bool {
    let mut at = 0;
    while at < 32 {
        if left[at] != right[at] {
            return false;
        }
        at += 1;
    }
    true
}
