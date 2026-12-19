//! From what a check saw to the rung a unit has reached, and to what blocks
//! the next one. Pure functions: the commands do the reading and the running.

use sistrum_core::{Digest, Rung};

use crate::scan::Function;

/// What one check saw of the whole port.
#[derive(Clone, Copy)]
pub struct Build {
    /// The proved build of the library passed.
    pub proved: bool,
    /// The port's tests and the referee's held-out cases passed.
    pub agrees: bool,
}

/// What blocks a unit's next rung. The words are part of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    NotPorted,
    BuildFailed,
    TestsFailed,
    RustDialect,
    NotTotal,
    NoContract,
    NotAccepted,
    Nothing,
}

impl Blocker {
    pub fn code(self) -> &'static str {
        match self {
            Blocker::NotPorted => "not-ported",
            Blocker::BuildFailed => "build-failed",
            Blocker::TestsFailed => "tests-failed",
            Blocker::RustDialect => "rust-dialect",
            Blocker::NotTotal => "not-total",
            Blocker::NoContract => "no-contract",
            Blocker::NotAccepted => "not-accepted",
            Blocker::Nothing => "",
        }
    }

    /// What to do about it, in one line.
    pub fn advice(self) -> &'static str {
        match self {
            Blocker::NotPorted => {
                "Port it: the original has this public function and the port does not."
            }
            Blocker::BuildFailed => {
                "Make the proved build pass. Run `sistrum check` for the open goals."
            }
            Blocker::TestsFailed => {
                "Make the tests pass. The referee's held-out cases run with them."
            }
            Blocker::RustDialect => {
                "Move it out of `#![dialect(Rust)]`, so that the build proves it cannot panic."
            }
            Blocker::NotTotal => "Make it `#[total]`.",
            Blocker::NoContract => {
                "State what it returns in an `ensures`, with the definitions in `specs/`."
            }
            Blocker::NotAccepted => "Ask a person to read the contract and run `sistrum accept`.",
            Blocker::Nothing => "Nothing: its accepted contract is proved.",
        }
    }
}

/// The rung that a unit has reached, and what blocks the next one.
///
/// `function` is the unit in the port, if the port has it. `contract` is the
/// digest of the contract it carries now, and `accepted` is the digest that
/// a person accepted, if one was.
pub fn reached(
    build: Build,
    function: Option<&Function>,
    contract: Option<Digest>,
    accepted: Option<Digest>,
) -> (Option<Rung>, Blocker) {
    let Some(function) = function else {
        return (None, Blocker::NotPorted);
    };
    if !build.proved {
        return (None, Blocker::BuildFailed);
    }
    if !build.agrees {
        return (Some(Rung::Builds), Blocker::TestsFailed);
    }
    if function.rust_dialect {
        return (Some(Rung::Safe), Blocker::RustDialect);
    }
    if !function.total {
        return (Some(Rung::Safe), Blocker::NotTotal);
    }
    let Some(contract) = contract else {
        return (Some(Rung::Total), Blocker::NoContract);
    };
    match accepted {
        Some(accepted) if accepted == contract => (Some(Rung::Contracted), Blocker::Nothing),
        _ => (Some(Rung::Total), Blocker::NotAccepted),
    }
}
