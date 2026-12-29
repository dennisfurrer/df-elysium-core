//! What one transaction can declare. Past these limits a transaction can still be included and pay for
//! its gas, with its reads failing, so check a set of reads before signing.

use std::collections::BTreeSet;

use crate::client::rpc::CallRequest;
use crate::utils::Address;

use super::{HEIGHT, access_list, is_read_address};

/// The most different reads one transaction declares. An `eth_call` has other limits:
/// [`MAX_LIVE_READS_PER_CALL`](super::MAX_LIVE_READS_PER_CALL) and
/// [`MAX_HEAVY_READS_PER_CALL`](super::MAX_HEAVY_READS_PER_CALL).
pub const MAX_READS: usize = 32;
/// The most of them that are [`Tier::Heavy`].
pub const MAX_HEAVY_READS: usize = 8;
/// The most storage keys the declarations take in the access list.
pub const MAX_SLOTS: usize = 256;
/// The longest calldata of a read, in bytes.
pub const MAX_CALLDATA: usize = 1_024;
/// The longest answer of a read, in bytes.
pub const MAX_ANSWER: usize = 16_384;

/// How EL1Read counts a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    /// No declaration needed: [`HEIGHT`].
    Free,
    /// HyperEVM's reads, but for two of them.
    Fast,
    /// [`delegations`](super::delegations), [`token_supply`](super::token_supply) and every read
    /// Elysium adds, at `0x8ef` and above. A transaction that declares one must come from an account without code, not
    /// set code itself, and keep its size and the longest answers it declares under a limit the
    /// network sets (47,500 bytes by default). A network can turn heavy reads off.
    Heavy,
}

/// How EL1Read counts reads of `address`. `None` when there is no read at it.
#[must_use]
pub fn tier(address: Address) -> Option<Tier> {
    match (is_read_address(address), address.bytes()[19]) {
        (true, 0x09) => Some(Tier::Free),
        (true, 0x04 | 0x0d | 0xef..) => Some(Tier::Heavy),
        (true, 0x00..=0x14) => Some(Tier::Fast),
        _ => None,
    }
}

/// Why a set of reads cannot be declared in one transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TooMuch {
    #[error("{0} different reads; a transaction declares at most {MAX_READS}")]
    Reads(usize),
    #[error("{0} heavy reads; a transaction declares at most {MAX_HEAVY_READS}")]
    HeavyReads(usize),
    #[error("the declarations take {0} storage keys; a transaction has at most {MAX_SLOTS}")]
    Slots(usize),
    #[error("a read of {address} has {length} bytes of calldata; the most is {MAX_CALLDATA}")]
    Calldata { address: Address, length: usize },
}

/// Whether one transaction can declare `calls`. The same read twice counts once, and calls to other
/// addresses are left out, as [`access_list`] leaves them out.
pub fn check_reads<'a>(calls: impl IntoIterator<Item = &'a CallRequest>) -> Result<(), TooMuch> {
    let mut reads: BTreeSet<([u8; 20], &[u8])> = BTreeSet::new();
    let mut declared = Vec::new();
    for call in calls {
        let Some(to) = call.to.filter(|to| is_read_address(*to) && *to != HEIGHT) else { continue };
        if call.data.len() > MAX_CALLDATA {
            return Err(TooMuch::Calldata { address: to, length: call.data.len() });
        }
        if reads.insert((*to.bytes(), &call.data)) {
            declared.push(call);
        }
    }
    if reads.len() > MAX_READS {
        return Err(TooMuch::Reads(reads.len()));
    }
    let heavy = reads.iter().filter(|(address, _)| tier(Address::from_bytes(*address)) == Some(Tier::Heavy)).count();
    if heavy > MAX_HEAVY_READS {
        return Err(TooMuch::HeavyReads(heavy));
    }
    // With at most 32 reads of 1,024 bytes the list always fits its own format.
    let slots = access_list(declared).unwrap_or_default().iter().map(|item| item.storage_keys.len()).sum();
    if slots > MAX_SLOTS {
        return Err(TooMuch::Slots(slots));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/limits.rs"]
mod tests;
