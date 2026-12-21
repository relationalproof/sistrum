//! From what a check saw to the rung a unit has reached, and to what blocks
//! the next one. Pure functions: the commands do the reading and the running.

use sistrum_core::{Digest, Rung};

use crate::scan::Function;

/// What one check saw of the whole port.
#[derive(Clone, Copy)]
pub struct Build {
    /// The library compiles: with its proofs, or at least with them skipped.
    pub compiles: bool,
    /// The proved build of the library passed.
    pub proved: bool,
}

/// What the tests say of one unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agreement {
    /// The port's tests and the referee's held-out cases passed.
    Agrees,
    /// Tests failed, and nothing says that this unit is not the cause.
    TestsFailed,
    /// Only recorded cases failed, and some of them are this unit's.
    CasesFailed,
}

/// What blocks a unit's next rung. The words are part of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    NotPorted,
    BuildFailed,
    TestsFailed,
    CasesFailed,
    NotProved,
    RustDialect,
    NotTotal,
    NoContract,
    NotAccepted,
    WrongContract,
    Nothing,
}

impl Blocker {
    pub fn code(self) -> &'static str {
        match self {
            Blocker::NotPorted => "not-ported",
            Blocker::BuildFailed => "build-failed",
            Blocker::TestsFailed => "tests-failed",
            Blocker::CasesFailed => "cases-failed",
            Blocker::NotProved => "not-proved",
            Blocker::RustDialect => "rust-dialect",
            Blocker::NotTotal => "not-total",
            Blocker::NoContract => "no-contract",
            Blocker::NotAccepted => "not-accepted",
            Blocker::WrongContract => "wrong-contract",
            Blocker::Nothing => "",
        }
    }

    /// What to do about it, in one line.
    pub fn advice(self) -> &'static str {
        match self {
            Blocker::NotPorted => {
                "Port it: the original has this public function and the port does not."
            }
            Blocker::BuildFailed => "Make the library compile. Run `sistrum check` for the errors.",
            Blocker::TestsFailed => {
                "Make the tests pass. The referee's held-out cases run with them."
            }
            Blocker::CasesFailed => {
                "Make it give what the original gives: the referee's recorded cases for it fail."
            }
            Blocker::NotProved => {
                "Make the proved build pass. Run `sistrum check` for the open goals."
            }
            Blocker::RustDialect => {
                "Move it out of `#![dialect(Rust)]`, so that the build proves it cannot panic."
            }
            Blocker::NotTotal => "Make it `#[total]`.",
            Blocker::NoContract => {
                "State what it returns in an `ensures`, with the definitions in `specs/`."
            }
            Blocker::NotAccepted => "Ask a person to read the contract and run `sistrum accept`.",
            Blocker::WrongContract => {
                "The task fixes this contract: give it each clause that `sistrum next` lists, word for word, and keep the task's files of `specs/` as they are."
            }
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
    agreement: Agreement,
    function: Option<&Function>,
    contract: Option<Digest>,
    accepted: Option<Digest>,
) -> (Option<Rung>, Blocker) {
    let Some(function) = function else {
        return (None, Blocker::NotPorted);
    };
    if !build.compiles {
        return (None, Blocker::BuildFailed);
    }
    match agreement {
        Agreement::Agrees => {}
        Agreement::TestsFailed => return (Some(Rung::Builds), Blocker::TestsFailed),
        Agreement::CasesFailed => return (Some(Rung::Builds), Blocker::CasesFailed),
    }
    if !build.proved {
        return (Some(Rung::Agrees), Blocker::NotProved);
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
