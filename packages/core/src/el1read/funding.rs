//! A perp's hourly funding payments, up to a week of them, through the dispatcher at `0x8ef`.
//!
//! An hour in which nobody held the perp pays nothing and is not listed, so two payments next to each
//! other can be more than an hour apart.

use crate::client::read::Fields;
use crate::client::{Method, Read};
use crate::utils::Dec;

use super::anchor::{Anchor, anchor};
use super::history::{DISPATCHER, all_zero, of_perp};

const PAYMENT: &str = "int64 rate, uint64 timeMs, uint64 height";

pub const FUNDING_RATE: Method = Method::new("fundingRate(uint32)", PAYMENT);
pub const FUNDING_INFO: Method =
    Method::new("fundingInfo(uint32)", "bytes32 coin, uint64 first, uint64 next, uint64 height");
pub const FUNDING_HISTORY: Method =
    Method::new("fundingHistory(uint32,uint64)", "(int64 rate, uint64 timeMs, uint64 height)[] payments");
pub const FUNDING_ANCHOR: Method =
    Method::new("fundingAnchor()", "uint64 height, bytes32 digest, uint64 windowMs, uint64 maxItems, uint64 sinceMs");

/// The decimals of [`Funding::rate`].
pub const FUNDING_DECIMALS: u32 = 10;

/// One hour's payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Funding {
    /// The hour's rate with [`FUNDING_DECIMALS`] decimals. Positive when longs pay shorts.
    pub rate: i64,
    /// When it was paid, unix milliseconds.
    pub time_ms: u64,
    /// The HyperCore height it was paid at.
    pub height: u64,
}

impl Funding {
    /// The hour's rate as a fraction: `0.0000125` is 0.00125% an hour.
    #[must_use]
    pub fn hourly(&self) -> Option<Dec> {
        Dec::new(i128::from(self.rate), FUNDING_DECIMALS)
    }
}

/// A perp's newest funding payment, `None` when the last week has none. `perp` is a perp's index, as
/// [`perp_asset_info`](super::perp_asset_info) takes it.
#[must_use]
pub fn funding_rate(perp: u32) -> Read<Option<Funding>> {
    of_perp(&FUNDING_RATE, perp, &[], |answer| {
        let tokens = FUNDING_RATE.answer(answer)?;
        let mut fields = Fields::of("fundingRate", &tokens);
        let paid = Funding { rate: fields.i64()?, time_ms: fields.u64()?, height: fields.u64()? };
        Ok((!all_zero(&tokens)).then_some(paid))
    })
}

/// Which of a perp's funding payments can be read, from `first` up to but not including `next`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FundingInfo {
    /// The perp's name, such as `BTC` or `xyz:GOOGL`.
    pub coin: String,
    pub first: u64,
    pub next: u64,
    /// The HyperCore height the answer is current to.
    pub height: u64,
}

/// A perp's name and which of its funding payments can be read.
#[must_use]
pub fn funding_info(perp: u32) -> Read<FundingInfo> {
    of_perp(&FUNDING_INFO, perp, &[], |answer| {
        let tokens = FUNDING_INFO.answer(answer)?;
        let mut fields = Fields::of("fundingInfo", &tokens);
        Ok(FundingInfo { coin: fields.text()?, first: fields.u64()?, next: fields.u64()?, height: fields.u64()? })
    })
}

/// Up to ten of a perp's funding payments, oldest first. Payment `n` is on page `n / 10`.
#[must_use]
pub fn funding_history(perp: u32, page: u64) -> Read<Vec<Funding>> {
    of_perp(&FUNDING_HISTORY, perp, &[page], |answer| {
        let tokens = FUNDING_HISTORY.answer(answer)?;
        Fields::of("fundingHistory", &tokens)
            .structs(|paid| Ok(Funding { rate: paid.i64()?, time_ms: paid.u64()?, height: paid.u64()? }))
    })
}

/// How far back funding goes.
#[must_use]
pub fn funding_anchor() -> Read<Anchor> {
    Read::new(DISPATCHER, &FUNDING_ANCHOR, &[], anchor)
}

#[cfg(test)]
#[path = "tests/funding.rs"]
mod tests;
