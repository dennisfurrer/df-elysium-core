//! How far back a history goes: the answer of [`fills_anchor`](super::fills_anchor),
//! [`order_statuses_anchor`](super::order_statuses_anchor) and
//! [`funding_anchor`](super::funding_anchor).

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::B256;
use crate::client::read::Fields;

use super::words::tokens;

/// The declared return of the three anchor reads.
const RETURNS: &str = "uint64 height, bytes32 digest, uint64 windowMs, uint64 maxItems, uint64 sinceMs";

/// What a history covers at one HyperCore height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Anchor {
    /// The HyperCore height the history is current to.
    pub height: u64,
    /// Opaque.
    pub digest: B256,
    /// The longest the history can go back, in milliseconds. It may go back less.
    pub window_ms: u64,
    /// The most items kept for one user, or one perp for funding.
    pub max_items: u64,
    /// Where the history starts, HyperCore time in unix milliseconds.
    pub since_ms: u64,
}

pub(super) fn anchor(answer: &[u8]) -> Result<Anchor, AbiError> {
    let tokens = tokens(RETURNS, answer)?;
    let mut fields = Fields::of("anchor", &tokens);
    Ok(Anchor {
        height: fields.u64()?,
        digest: fields.word()?,
        window_ms: fields.u64()?,
        max_items: fields.u64()?,
        since_ms: fields.u64()?,
    })
}
