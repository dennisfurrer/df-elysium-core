//! What a callback says happened on HyperCore: one status for an action, or one for each element of a
//! batch.
//!
//! A receiver has to check the agent's signature before it believes any of this, which this crate does
//! not do ([the module's docs](super)).

use crate::client::Method;

/// The hook every receiver has: an action's outcome, or a batch's when it has none per element.
pub const ON_VERDICT: Method = Method::new("onVerdict(bytes32,uint8,uint64,uint128,bytes)", "");
/// A batch's outcome, element by element.
pub const ON_BATCH_VERDICT: Method =
    Method::new("onBatchVerdict(bytes32,uint8,uint64,uint8[],uint128[],uint64[],uint128[],bytes)", "");
/// A [`FillReport`](super::FillReport) for an order that rested.
pub const ON_FILL_VERDICT: Method = Method::new("onFillVerdict(bytes32,bytes,bytes)", "");

/// The outcome of an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Verdict {
    /// 1: HyperCore took it. An order may have traded in part, in full or not at all yet.
    Accepted,
    /// 2: HyperCore refused it.
    Rejected,
    /// 3: the signing service declined it: the approval, the policy or the timing.
    Refused,
    /// 4: it was never sent, and will not be.
    NotSubmitted,
    /// 5: reserved. Treat it as unresolved.
    Shed,
    /// 6: it may have happened, or still happen. Not a reason to send it again.
    Unknown,
    /// 7, for a batch: some elements worked and some did not.
    Partial,
    /// A code Kinetiq's docs do not name. Treat it as unresolved.
    Other(u8),
}

impl Verdict {
    #[must_use]
    pub const fn from_code(code: u8) -> Verdict {
        match code {
            1 => Verdict::Accepted,
            2 => Verdict::Rejected,
            3 => Verdict::Refused,
            4 => Verdict::NotSubmitted,
            5 => Verdict::Shed,
            6 => Verdict::Unknown,
            7 => Verdict::Partial,
            other => Verdict::Other(other),
        }
    }

    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Verdict::Accepted => 1,
            Verdict::Rejected => 2,
            Verdict::Refused => 3,
            Verdict::NotSubmitted => 4,
            Verdict::Shed => 5,
            Verdict::Unknown => 6,
            Verdict::Partial => 7,
            Verdict::Other(code) => code,
        }
    }

    /// Whether the action itself cannot happen any more: refused by HyperCore or the service, or never
    /// sent. The order a refused cancel or modification was for can still rest.
    #[must_use]
    pub const fn is_dead(self) -> bool {
        matches!(self, Verdict::Rejected | Verdict::Refused | Verdict::NotSubmitted)
    }
}

/// The outcome of one element of a batch. The codes are not [`Verdict`]'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ElementStatus {
    /// 1: the order rests.
    Resting,
    /// 2: it traded at once. What is left may rest.
    Filled,
    /// 3: it failed. A modification's old order may still rest.
    Error,
    /// 4: the order was canceled.
    Cancelled,
    /// 5: no order rested under that id. It may have filled.
    Gone,
    /// 6: not known.
    Unknown,
    /// 7: the old order was removed and its replacement failed.
    TargetGone,
    /// 8: the modification failed and the old order is as it was.
    TargetUntouched,
    /// A code Kinetiq's docs do not name.
    Other(u8),
}

impl ElementStatus {
    #[must_use]
    pub const fn from_code(code: u8) -> ElementStatus {
        match code {
            1 => ElementStatus::Resting,
            2 => ElementStatus::Filled,
            3 => ElementStatus::Error,
            4 => ElementStatus::Cancelled,
            5 => ElementStatus::Gone,
            6 => ElementStatus::Unknown,
            7 => ElementStatus::TargetGone,
            8 => ElementStatus::TargetUntouched,
            other => ElementStatus::Other(other),
        }
    }

    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            ElementStatus::Resting => 1,
            ElementStatus::Filled => 2,
            ElementStatus::Error => 3,
            ElementStatus::Cancelled => 4,
            ElementStatus::Gone => 5,
            ElementStatus::Unknown => 6,
            ElementStatus::TargetGone => 7,
            ElementStatus::TargetUntouched => 8,
            ElementStatus::Other(code) => code,
        }
    }
}

#[cfg(test)]
#[path = "tests/verdict.rs"]
mod tests;
