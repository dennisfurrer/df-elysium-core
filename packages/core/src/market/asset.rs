//! Typed market ids, and prices and sizes between HyperCore's integers and exact decimals.

use crate::el1read::{Asset, DEX_SPAN, perp_asset, perp_index};
use crate::utils::{Dec, Round};

/// A perp's index as EL1Read's price reads take it: `dex * 10000 + index`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PerpIndex(u32);

impl PerpIndex {
    /// `None` when the index does not fit the dex, or the id would run into outcomes.
    #[must_use]
    pub const fn new(dex: u32, index: u32) -> Option<PerpIndex> {
        match Asset::perp_on(dex, index) {
            Some(_) if index < DEX_SPAN => Some(PerpIndex(dex * DEX_SPAN + index)),
            _ => None,
        }
    }

    /// From the number a read takes.
    #[must_use]
    pub const fn from_id(id: u32) -> Option<PerpIndex> {
        PerpIndex::new(id / DEX_SPAN, id % DEX_SPAN)
    }

    /// The number a read takes.
    #[must_use]
    pub const fn id(self) -> u32 {
        self.0
    }

    /// 0 for HyperCore's own perps, 1 and up for HIP-3.
    #[must_use]
    pub const fn dex(self) -> u32 {
        self.0 / DEX_SPAN
    }
}

/// A spot pair's index, without the 10,000 its asset id has more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpotIndex(u32);

impl SpotIndex {
    /// `None` from 90,000 up, where the ids of HIP-3 perps begin.
    #[must_use]
    pub const fn new(index: u32) -> Option<SpotIndex> {
        if index < 90_000 { Some(SpotIndex(index)) } else { None }
    }

    #[must_use]
    pub const fn id(self) -> u32 {
        self.0
    }
}

/// A market, with the kind of number it is known by, so a spot index cannot stand in for a perp's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MarketId {
    Perp(PerpIndex),
    Spot(SpotIndex),
}

impl MarketId {
    /// The unified asset id: what books, orders and EL1Write take.
    #[must_use]
    pub const fn asset(self) -> Option<Asset> {
        match self {
            MarketId::Perp(perp) => perp_asset(perp.0),
            MarketId::Spot(spot) => Asset::spot(spot.0),
        }
    }

    /// The market of a unified asset id. `None` for an outcome, or an id no market has.
    #[must_use]
    pub fn from_asset(asset: Asset) -> Option<MarketId> {
        match (perp_index(asset), asset.id()) {
            (Some(perp), _) => PerpIndex::from_id(perp).map(MarketId::Perp),
            (None, id @ 10_000..100_000) => SpotIndex::new(id - 10_000).map(MarketId::Spot),
            _ => None,
        }
    }
}

/// USDC's token index on HyperCore.
pub const USDC: u32 = 0;
/// The significant digits of a price HyperCore takes, unless it is a whole number.
const PRICE_DIGITS: u32 = 5;

/// A market's name and decimals. What reads answer and orders take are integers whose decimals differ
/// from market to market; this converts them exactly, or says why not.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Market {
    pub id: MarketId,
    /// The name HyperCore gives: `BTC`, `test:ABC` on a HIP-3 dex. For a spot pair, `HYPE/USDC`.
    pub symbol: String,
    pub sz_decimals: u8,
    px_decimals: u8,
    /// The token its prices are in: [`USDC`] for HyperCore's own perps. `None` when it is not known,
    /// as for a HIP-3 dex, whose collateral EL1Read does not say.
    pub quote: Option<u32>,
}

impl Market {
    /// A perp with the `szDecimals` of its [`perp_asset_info`](crate::el1read::perp_asset_info). `None`
    /// when they are more than the 6 a perp can have.
    #[must_use]
    pub fn perp(id: PerpIndex, symbol: impl Into<String>, sz_decimals: u8) -> Option<Market> {
        let quote = if id.dex() == 0 { Some(USDC) } else { None };
        let px_decimals = 6u8.checked_sub(sz_decimals)?;
        Some(Market { id: MarketId::Perp(id), symbol: symbol.into(), sz_decimals, px_decimals, quote })
    }

    /// A spot pair priced in token `quote`, with its base token's `szDecimals`. `None` when they are
    /// more than 8.
    #[must_use]
    pub fn spot(id: SpotIndex, symbol: impl Into<String>, sz_decimals: u8, quote: u32) -> Option<Market> {
        let px_decimals = 8u8.checked_sub(sz_decimals)?;
        Some(Market { id: MarketId::Spot(id), symbol: symbol.into(), sz_decimals, px_decimals, quote: Some(quote) })
    }

    /// The same market priced in token `quote`, for a HIP-3 dex whose collateral you know.
    #[must_use]
    pub fn quoted_in(self, quote: u32) -> Market {
        Market { quote: Some(quote), ..self }
    }

    /// How many decimals this market's integer prices have.
    #[must_use]
    pub const fn px_decimals(&self) -> u8 {
        self.px_decimals
    }

    /// An integer price as a decimal, exactly.
    #[must_use]
    pub fn price(&self, raw: u64) -> Dec {
        dec(raw, self.px_decimals)
    }

    /// An integer size as a decimal, exactly.
    #[must_use]
    pub fn size(&self, raw: u64) -> Dec {
        dec(raw, self.sz_decimals)
    }

    /// A price as this market's integer, exactly: more decimals than it has are refused.
    pub fn raw_price(&self, price: Dec) -> Result<u64, BadScale> {
        exact(price, self.px_decimals)
    }

    /// A price as this market's integer, rounded as asked.
    pub fn raw_price_rounded(&self, price: Dec, round: Round) -> Result<u64, BadScale> {
        rounded(price, self.px_decimals, round)
    }

    /// A size as this market's integer, exactly.
    pub fn raw_size(&self, size: Dec) -> Result<u64, BadScale> {
        exact(size, self.sz_decimals)
    }

    /// A size as this market's integer, rounded as asked.
    pub fn raw_size_rounded(&self, size: Dec, round: Round) -> Result<u64, BadScale> {
        rounded(size, self.sz_decimals, round)
    }

    /// The nearest price in the direction asked that HyperCore takes in an order: this market's
    /// decimals, and five significant digits unless it is a whole number.
    #[must_use]
    pub fn order_price(&self, price: Dec, round: Round) -> Dec {
        price.round(price.sig_places(PRICE_DIGITS).min(u32::from(self.px_decimals)), round)
    }
}

/// Both decimals are at most 8, inside what a [`Dec`] holds.
fn dec(raw: u64, decimals: u8) -> Dec {
    Dec::new(i128::from(raw), u32::from(decimals)).unwrap_or(Dec::ZERO)
}

fn exact(value: Dec, decimals: u8) -> Result<u64, BadScale> {
    if value.places() > u32::from(decimals) {
        return Err(BadScale::TooFine { places: value.places(), decimals });
    }
    rounded(value, decimals, Round::Down)
}

fn rounded(value: Dec, decimals: u8, round: Round) -> Result<u64, BadScale> {
    if value.is_negative() {
        return Err(BadScale::Negative);
    }
    let units = value.units_at(u32::from(decimals), round).ok_or(BadScale::TooLarge)?;
    u64::try_from(units).map_err(|_| BadScale::TooLarge)
}

/// Why a decimal is not one of a market's integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BadScale {
    #[error("the value is below zero")]
    Negative,
    #[error("the value has {places} decimals; this market keeps {decimals}")]
    TooFine { places: u32, decimals: u8 },
    #[error("the value does not fit 64 bits")]
    TooLarge,
}

#[cfg(test)]
#[path = "tests/asset.rs"]
mod tests;
