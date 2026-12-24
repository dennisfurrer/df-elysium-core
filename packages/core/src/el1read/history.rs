//! Prices at each of the latest 100 HyperCore heights: a range at `0x8fe` and `0x8ff`, or one height
//! through the dispatcher at `0x8ef`.
//!
//! A height outside the [`HEIGHTS`] latest is refused, on testnet with `EL1ReadUnavailable(2)`, and so
//! is a range when any height in it is missing. Heights only compare within one epoch ([`Snapshot::epoch`](super::Snapshot)).

use df_hyperliquid_core::client::evm::abi::{AbiError, Token};

use crate::client::read::{Fields, one};
use crate::client::{Arg, Method, Read};
use crate::utils::Address;
use crate::{B256, U256};

use super::words::{bare, tokens, uint};
use super::{at, reads};

/// `0x8ef`: the reads that take a selector: [`mark_px_at`], [`funding_rate`](super::funding_rate).
pub const DISPATCHER: Address = at(0x08, 0xef);
/// `0x8fe`: a price at each height of a range ([`price_range`]).
pub const PRICE_RANGE: Address = at(0x08, 0xfe);
/// `0x8ff`: the best bid and ask at each height of a range ([`bbo_range`]).
pub const BBO_RANGE: Address = at(0x08, 0xff);

/// How many HyperCore heights can be read, the block's own included.
pub const HEIGHTS: u64 = 100;

/// Which price [`price_range`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PriceKind {
    /// `0`: a perp's mark price.
    Mark,
    /// `1`: a perp's oracle price.
    Oracle,
    /// `2`: a spot pair's price.
    Spot,
}

impl PriceKind {
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            PriceKind::Mark => 0,
            PriceKind::Oracle => 1,
            PriceKind::Spot => 2,
        }
    }
}

/// A price at one HyperCore height, unscaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Point {
    pub value: u64,
    pub height: u64,
    /// That HyperCore block's time, unix milliseconds.
    pub time_ms: u64,
}

/// `0x8fe`: a price at every height `from` to `to`, both included, oldest first. `index` is a perp's
/// index, or a spot pair's for [`PriceKind::Spot`].
#[must_use]
pub fn price_range(kind: PriceKind, index: u32, from: u64, to: u64) -> Read<Vec<Point>> {
    bare(PRICE_RANGE, &[uint(kind.code()), uint(index), uint(from), uint(to)], |answer| {
        let tokens = tokens("(uint64 value, uint64 height, uint64 timestampMs)[] points", answer)?;
        Fields::of("priceRange", &tokens)
            .structs(|point| Ok(Point { value: point.u64()?, height: point.u64()?, time_ms: point.u64()? }))
    })
}

/// The best bid and ask at one HyperCore height, unscaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct BboPoint {
    pub bid: u64,
    pub ask: u64,
    pub height: u64,
    /// That HyperCore block's time, unix milliseconds.
    pub time_ms: u64,
}

/// `0x8ff`: the best bid and ask at every height `from` to `to`, both included, oldest first. `asset`
/// is a unified asset id.
#[must_use]
pub fn bbo_range(asset: u32, from: u64, to: u64) -> Read<Vec<BboPoint>> {
    bare(BBO_RANGE, &[uint(asset), uint(from), uint(to)], |answer| {
        let returns = "(uint64 bid, uint64 ask, uint64 height, uint64 timestampMs)[] points";
        let tokens = tokens(returns, answer)?;
        Fields::of("bboRange", &tokens).structs(|point| {
            Ok(BboPoint { bid: point.u64()?, ask: point.u64()?, height: point.u64()?, time_ms: point.u64()? })
        })
    })
}

/// The dispatcher's `at`: what a read answered at an earlier height.
pub const AT: Method = Method::new("at(address,uint64,bytes)", "bytes answer");

/// `read` at `height`, with the bytes it answered then read by `decode`.
fn earlier<T>(read: &Read<T>, height: u64, decode: fn(&[u8]) -> Result<T, AbiError>) -> Read<T> {
    let target = read.call.to.unwrap_or_default();
    Read::new(DISPATCHER, &AT, &[Arg::Address(target), Arg::u64(height), Arg::Bytes(&read.call.data)], decode)
}

/// The answer inside the dispatcher's `bytes`.
fn inner(answer: &[u8]) -> Result<Vec<u8>, AbiError> {
    one(&AT, answer, |token| token.as_bytes().map(<[u8]>::to_vec))
}

/// A perp's mark price at `height`, one of the latest [`HEIGHTS`].
#[must_use]
pub fn mark_px_at(perp: u32, height: u64) -> Read<u64> {
    earlier(&reads::mark_px(perp), height, |answer| reads::mark_px(0).decode(&inner(answer)?))
}

/// A perp's oracle price at `height`.
#[must_use]
pub fn oracle_px_at(perp: u32, height: u64) -> Read<u64> {
    earlier(&reads::oracle_px(perp), height, |answer| reads::oracle_px(0).decode(&inner(answer)?))
}

/// A spot pair's price at `height`.
#[must_use]
pub fn spot_px_at(spot: u32, height: u64) -> Read<u64> {
    earlier(&reads::spot_px(spot), height, |answer| reads::spot_px(0).decode(&inner(answer)?))
}

/// The best bid and offer at `height`. `asset` is a unified asset id.
#[must_use]
pub fn bbo_at(asset: u32, height: u64) -> Read<reads::Bbo> {
    earlier(&reads::bbo(asset), height, |answer| reads::bbo(0).decode(&inner(answer)?))
}

/// A dispatcher read of one perp.
pub(super) fn of_perp<T>(
    method: &Method,
    perp: u32,
    more: &[u64],
    decode: fn(&[u8]) -> Result<T, AbiError>,
) -> Read<T> {
    let mut args = vec![Arg::Uint(U256::from(perp))];
    args.extend(more.iter().map(|value| Arg::u64(*value)));
    Read::new(DISPATCHER, method, &args, decode)
}

/// Whether every value of an answer is zero, how a missing funding payment reads.
pub(super) fn all_zero(tokens: &[Token]) -> bool {
    tokens.iter().all(|token| match token {
        Token::Uint(value) | Token::Int(value) => value.is_zero(),
        Token::Fixed(bytes) => B256::default().0.starts_with(bytes),
        _ => false,
    })
}

#[cfg(test)]
#[path = "tests/history.rs"]
mod tests;
