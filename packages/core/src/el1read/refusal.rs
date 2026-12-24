//! Why EL1Read refused a call, from the revert's data.
//!
//! An input HyperCore refuses, such as an unknown asset or a height out of range, reverts with no data
//! and uses all the gas it was given; that has no [`Refusal`].

use crate::client::ReadError;
use crate::client::rpc::RpcError;
use crate::utils::{hex, keccak256};

use super::health::Condition;
use super::unavailable_reason;

/// A refusal with a reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Refusal {
    /// `EL1ReadUnavailable(uint8)`: 1 when nothing is pinned, 2 when the read cannot be answered in
    /// this block, 3 when the calldata is too long. Never evidence that a value is absent.
    Unavailable { reason: u8 },
    /// `EL1ReadNoValue()`: the call carried value.
    NoValue,
    /// `NotPinned()`: no HyperCore block is pinned yet, or none since the last reset.
    NotPinned,
    /// `NotAvailable(uint64)`: no pin for what was asked, how many pins back or which height.
    NotAvailable { at: u64 },
    /// `NotLive(uint8,uint64)`, from [`require_live`](super::require_live).
    NotLive { status: Condition, age_ms: u64 },
}

impl Refusal {
    /// The refusal in a revert's data, if it is one.
    #[must_use]
    pub fn decode(data: &[u8]) -> Option<Refusal> {
        if let Some(reason) = unavailable_reason(data) {
            return Some(Refusal::Unavailable { reason });
        }
        let (selector, words) = data.split_first_chunk::<4>()?;
        let is = |signature: &str| keccak256(signature.as_bytes()).starts_with(selector);
        match words.len() {
            0 if is("EL1ReadNoValue()") => Some(Refusal::NoValue),
            0 if is("NotPinned()") => Some(Refusal::NotPinned),
            32 if is("NotAvailable(uint64)") => Some(Refusal::NotAvailable { at: small(words, 0)? }),
            64 if is("NotLive(uint8,uint64)") => {
                let status = Condition::from_code(u8::try_from(small(words, 0)?).ok()?);
                Some(Refusal::NotLive { status, age_ms: small(words, 32)? })
            }
            _ => None,
        }
    }
}

/// The word at `at`, if it fits 64 bits.
fn small(words: &[u8], at: usize) -> Option<u64> {
    let (high, low) = words.get(at..at + 32)?.split_at(24);
    let low: [u8; 8] = low.try_into().ok()?;
    high.iter().all(|byte| *byte == 0).then_some(u64::from_be_bytes(low))
}

/// Why a read failed, if EL1Read said so.
#[must_use]
pub fn refusal(error: &ReadError) -> Option<Refusal> {
    let ReadError::Rpc(RpcError::Node { error, .. }) = error else { return None };
    Refusal::decode(&hex::decode(error.data.as_deref()?).ok()?)
}

#[cfg(test)]
#[path = "tests/refusal.rs"]
mod tests;
