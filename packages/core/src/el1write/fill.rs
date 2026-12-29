//! A fill report: the 120 bytes `onFillVerdict` carries about an order that rested. On its own it says what
//! it claims, not that it is true: [`FillAnswer::signer`](super::FillAnswer::signer) says who signed it.

use crate::B256;

/// How long a report is, in bytes.
pub const REPORT_LENGTH: usize = 120;

const FINAL: u8 = 1;
const CROSSED: u8 = 2;
const TERMINAL: u8 = 4;
const STOPPED: u8 = 8;

/// One report. Prices and sizes are what a person reads times 1e8.
///
/// Reports can come late, twice or out of order. Count from [`FillReport::cum_sz`]: keep the highest
/// seen for the order placed, and take only what a report adds to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FillReport {
    /// Which order of the batch, counted from 0; 0 for a single order.
    pub element: u8,
    /// The report's number, counted over all orders of the placement.
    pub seq: u16,
    /// Read with [`FillReport::is_final`] and the others.
    pub flags: u8,
    /// How many times the order had been replaced.
    pub step: u32,
    pub tid: u64,
    pub oid: u64,
    pub px: u64,
    pub sz: u64,
    /// What this order has traded so far.
    pub order_cum_sz: u64,
    /// What it and the orders it replaced have traded so far.
    pub cum_sz: u64,
    /// The same in quote currency, times 1e16. It can be an estimate.
    pub cum_quote: u128,
    /// Unix milliseconds.
    pub time_ms: u64,
    pub core_height: u64,
    /// The intent that put this version of the order there. Its agent signed the report.
    pub placed_by: B256,
}

impl FillReport {
    /// The report in the callback's `fill` bytes. `None` when they are not [`REPORT_LENGTH`] long.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<FillReport> {
        let bytes: &[u8; REPORT_LENGTH] = bytes.try_into().ok()?;
        Some(FillReport {
            element: bytes[0],
            seq: u16::from_be_bytes(part(bytes, 1)?),
            flags: bytes[3],
            step: u32::from_be_bytes(part(bytes, 4)?),
            tid: u64::from_be_bytes(part(bytes, 8)?),
            oid: u64::from_be_bytes(part(bytes, 16)?),
            px: u64::from_be_bytes(part(bytes, 24)?),
            sz: u64::from_be_bytes(part(bytes, 32)?),
            order_cum_sz: u64::from_be_bytes(part(bytes, 40)?),
            cum_sz: u64::from_be_bytes(part(bytes, 48)?),
            cum_quote: u128::from_be_bytes(part(bytes, 56)?),
            time_ms: u64::from_be_bytes(part(bytes, 72)?),
            core_height: u64::from_be_bytes(part(bytes, 80)?),
            placed_by: B256(part(bytes, 88)?),
        })
    }

    /// The order it reports on has filled in full.
    #[must_use]
    pub const fn is_final(&self) -> bool {
        self.flags & FINAL != 0
    }

    /// The fill took liquidity.
    #[must_use]
    pub const fn is_crossed(&self) -> bool {
        self.flags & CROSSED != 0
    }

    /// Nothing rests for this order any more, as far as the service saw. Read the order before placing
    /// another.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.flags & TERMINAL != 0
    }

    /// The service stopped watching. The order may still rest and trade.
    #[must_use]
    pub const fn is_stopped(&self) -> bool {
        self.flags & STOPPED != 0
    }
}

fn part<const N: usize>(bytes: &[u8; REPORT_LENGTH], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at + N)?.try_into().ok()
}

#[cfg(test)]
#[path = "tests/fill.rs"]
mod tests;
