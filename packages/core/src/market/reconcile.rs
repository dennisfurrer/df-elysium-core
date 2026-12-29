//! A stream's prices held against the chain's.
//!
//! Hyperliquid's `bbo` and `l2Book` messages carry the time of the HyperCore block they are from, and so
//! does each point of [`bbo_range`](crate::el1read::bbo_range). On testnet no two blocks of a sample of
//! 410 had the same time, and all 27 `bbo` updates whose block was in the sample had the chain's exact
//! prices (2026-12-29). So those two can be compared block by block. A gRPC stream that gives the block
//! number can be too.
//!
//! `activeAssetCtx` (mark and oracle prices) and `allMids` carry neither. For them the most that can be
//! said is whether the chain had that price in a window of blocks ([`Basis::Window`]), which is not a
//! match.

use crate::el1read::{BboPoint, Point};
use crate::utils::Dec;

use super::feed::Value;
use super::source::Source;

/// How a stream's message says which HyperCore block it is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stamp {
    Height(u64),
    /// The block's own time, unix milliseconds: `time` of `bbo` and `l2Book`.
    BlockTime(u64),
    /// It does not say. The time it arrived is not one.
    None,
}

/// A price from a stream, in the market's integers ([`Market::raw_price`](super::Market::raw_price)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Observation {
    pub value: Value,
    pub stamp: Stamp,
    /// When it arrived by the program's clock, unix milliseconds.
    pub received_ms: u64,
}

/// A price the chain has, with its block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sample {
    pub value: Value,
    pub source: Source,
}

impl From<Point> for Sample {
    fn from(point: Point) -> Sample {
        let source = Source { height: point.height, time_ms: point.time_ms, epoch: None };
        Sample { value: Value::Price(point.value), source }
    }
}

impl From<BboPoint> for Sample {
    fn from(point: BboPoint) -> Sample {
        let source = Source { height: point.height, time_ms: point.time_ms, epoch: None };
        Sample { value: Value::Book { bid: point.bid, ask: point.ask }, source }
    }
}

/// What the two were compared on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Basis {
    /// The block with the same number.
    Height,
    /// The one block with the same time.
    BlockTime,
    /// No common block: the closest price among the blocks given. It can hide a real difference, and
    /// is no proof that the two agree.
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Status {
    /// The same price at the same block.
    Equal,
    /// Within the tolerance at the same block.
    Close,
    /// Further apart than the tolerance, at the same block.
    Diverged,
    /// The price is among the chain's of the window, within the tolerance. Not a match.
    Seen,
    /// No block of the window has a price within the tolerance.
    NotSeen,
    /// There is nothing to compare with.
    NotComparable(Why),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Why {
    /// No blocks were given, or none with this kind of value.
    NoSamples,
    /// Its block is older than the ones given.
    TooOld,
    /// Its block is newer: read the chain again.
    NotYet,
    /// Its block is among the others but was not given, or more than one has its time.
    NoSuchBlock,
    /// One side has a price of 0 or an empty book side, and the other does not.
    EmptySide,
}

/// How a stream's price compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Report {
    pub status: Status,
    pub basis: Option<Basis>,
    /// The chain's price it was compared with.
    pub sample: Option<Sample>,
    /// How far apart, in hundredths of a percent of the chain's price; of a book, the worse side.
    pub apart_bps: Option<Dec>,
    /// The newest block given minus the stream's block. Below zero when the stream is ahead.
    pub behind_chain_ms: Option<i64>,
    /// From the stream's block to its arrival. Two clocks are in it, so it can be a little off, or
    /// below zero.
    pub delivery_ms: Option<i64>,
}

/// Compares `seen` with the chain's prices of the same market, oldest first. `tolerance_bps` is how far
/// apart still counts as close.
#[must_use]
pub fn reconcile(seen: &Observation, chain: &[Sample], tolerance_bps: Dec) -> Report {
    let chain: Vec<&Sample> = chain.iter().filter(|sample| same_kind(sample.value, seen.value)).collect();
    let mut report = Report {
        status: Status::NotComparable(Why::NoSamples),
        basis: None,
        sample: None,
        apart_bps: None,
        behind_chain_ms: None,
        delivery_ms: None,
    };
    let (Some(first), Some(last)) = (chain.first(), chain.last()) else { return report };
    let (basis, key, of): (Basis, u64, fn(&Source) -> u64) = match seen.stamp {
        Stamp::Height(height) => (Basis::Height, height, |source| source.height),
        Stamp::BlockTime(ms) => (Basis::BlockTime, ms, |source| source.time_ms),
        Stamp::None => return window(seen, &chain, tolerance_bps, report),
    };
    let mut same = chain.iter().filter(|sample| of(&sample.source) == key);
    let found = same.next().filter(|_| same.next().is_none());
    let block_ms = match seen.stamp {
        Stamp::BlockTime(ms) => Some(ms),
        _ => found.map(|sample| sample.source.time_ms),
    };
    report.behind_chain_ms = block_ms.map(|ms| signed(last.source.time_ms, ms));
    report.delivery_ms = block_ms.map(|ms| signed(seen.received_ms, ms));
    let Some(sample) = found else {
        report.status = Status::NotComparable(match key {
            key if key < of(&first.source) => Why::TooOld,
            key if key > of(&last.source) => Why::NotYet,
            _ => Why::NoSuchBlock,
        });
        return report;
    };
    report.basis = Some(basis);
    report.sample = Some(**sample);
    report.apart_bps = apart(seen.value, sample.value);
    report.status = match report.apart_bps {
        _ if seen.value == sample.value => Status::Equal,
        None => Status::NotComparable(Why::EmptySide),
        Some(bps) if bps <= tolerance_bps => Status::Close,
        Some(_) => Status::Diverged,
    };
    report
}

/// The closest price of the window, the newest of equals.
fn window(seen: &Observation, chain: &[&Sample], tolerance_bps: Dec, mut report: Report) -> Report {
    let closest = chain.iter().rev().filter_map(|sample| Some((apart(seen.value, sample.value)?, **sample)));
    let Some((bps, sample)) = closest.min_by(|a, b| a.0.cmp(&b.0)) else {
        report.status = Status::NotComparable(Why::EmptySide);
        return report;
    };
    let status = if bps <= tolerance_bps { Status::Seen } else { Status::NotSeen };
    Report { status, basis: Some(Basis::Window), sample: Some(sample), apart_bps: Some(bps), ..report }
}

fn same_kind(a: Value, b: Value) -> bool {
    matches!((a, b), (Value::Price(_), Value::Price(_)) | (Value::Book { .. }, Value::Book { .. }))
}

fn signed(a: u64, b: u64) -> i64 {
    let distance = i64::try_from(a.abs_diff(b)).unwrap_or(i64::MAX);
    if a >= b { distance } else { -distance }
}

/// The difference in hundredths of a percent of the chain's price, to two decimals, rounded up so that
/// a difference is never shown as none.
fn apart(seen: Value, chain: Value) -> Option<Dec> {
    let one = |seen: u64, chain: u64| match (seen, chain) {
        (0, 0) => Some(Dec::ZERO),
        (0, _) | (_, 0) => None,
        (seen, chain) => {
            let hundredths = u128::from(seen.abs_diff(chain)) * 1_000_000;
            Dec::new(i128::try_from(hundredths.div_ceil(u128::from(chain))).ok()?, 2)
        }
    };
    match (seen, chain) {
        (Value::Price(a), Value::Price(b)) => one(a, b),
        (Value::Book { bid, ask }, Value::Book { bid: chain_bid, ask: chain_ask }) => {
            Some(one(bid, chain_bid)?.max(one(ask, chain_ask)?))
        }
        _ => None,
    }
}

/// A tolerance of so many hundredths of a percent: `bps(5)` is 0.05%.
#[must_use]
pub fn bps(count: u32) -> Dec {
    Dec::from_int(i64::from(count))
}

/// Follows one stream of one market: how long it has been silent, and which of the chain's changes it
/// did not deliver.
///
/// `bbo` is sent when the quote changes, so silence alone does not mean that anything is wrong: the
/// chain's own changes since the last message do ([`Watch::missed`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watch {
    last: Option<Observation>,
}

impl Watch {
    #[must_use]
    pub fn new() -> Watch {
        Watch::default()
    }

    /// Takes the stream's next message. `false` when it is older than the last, by block; it is then
    /// not kept.
    pub fn saw(&mut self, next: Observation) -> bool {
        let older = match (self.last.map(|last| last.stamp), next.stamp) {
            (Some(Stamp::BlockTime(last)), Stamp::BlockTime(next)) => next < last,
            (Some(Stamp::Height(last)), Stamp::Height(next)) => next < last,
            _ => false,
        };
        if !older {
            self.last = Some(next);
        }
        !older
    }

    #[must_use]
    pub const fn last(&self) -> Option<&Observation> {
        self.last.as_ref()
    }

    /// How long ago the last message arrived, by the program's clock.
    #[must_use]
    pub fn silent_ms(&self, now_ms: u64) -> Option<u64> {
        self.last.map(|last| now_ms.saturating_sub(last.received_ms))
    }

    /// The first of the chain's prices that differs from the last message, is from a later block, and
    /// is at least `grace_ms` older than the newest block given. The stream should have sent something
    /// by then. `None` when nothing was missed, or the stream does not say its blocks.
    #[must_use]
    pub fn missed(&self, chain: &[Sample], grace_ms: u64) -> Option<Sample> {
        let last = self.last?;
        let newest = chain.iter().map(|sample| sample.source.time_ms).max()?;
        let later = |source: &Source| match last.stamp {
            Stamp::Height(height) => source.height > height,
            Stamp::BlockTime(ms) => source.time_ms > ms,
            Stamp::None => false,
        };
        chain
            .iter()
            .filter(|sample| same_kind(sample.value, last.value) && later(&sample.source))
            .filter(|sample| sample.source.time_ms.saturating_add(grace_ms) <= newest)
            .find(|sample| sample.value != last.value)
            .copied()
    }
}

#[cfg(test)]
#[path = "tests/reconcile.rs"]
mod tests;
