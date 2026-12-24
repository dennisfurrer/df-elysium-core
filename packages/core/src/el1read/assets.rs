//! The two ways HyperCore numbers markets, and how to go from one to the other.
//!
//! - A **perp index** is `dex * 10000 + index`, dex 0 being HyperCore's own:
//!   [`mark_px`](super::mark_px), [`oracle_px`](super::oracle_px),
//!   [`perp_asset_info`](super::perp_asset_info), [`position2`](super::position2) and funding take it.
//! - A **unified asset id** ([`Asset`]) also covers spot pairs and outcomes: [`bbo`](super::bbo),
//!   [`l2_book`](super::l2_book), orders, fills and every EL1Write order take it.
//!
//! The same number means different markets in each: 10001 is spot pair 1 as an asset id, and perp 1 of
//! dex 1 as a perp index. For HyperCore's own perps the two are equal.

pub use df_hyperliquid_core::utils::asset::{Asset, AssetKind, OutcomeSide};

/// How many perp indices each dex has.
pub const DEX_SPAN: u32 = 10_000;

/// The asset id of a perp index: itself on HyperCore's own dex, 100,000 more on a HIP-3 dex. `None`
/// when it would run into the ids of outcomes.
#[must_use]
pub const fn perp_asset(perp: u32) -> Option<Asset> {
    Asset::perp_on(perp / DEX_SPAN, perp % DEX_SPAN)
}

/// The perp index of an asset id. `None` for a spot pair or an outcome.
#[must_use]
pub const fn perp_index(asset: Asset) -> Option<u32> {
    match asset.kind() {
        AssetKind::Perp => Some(asset.id()),
        AssetKind::Hip3Perp => match asset.hip3_parts() {
            Some((dex, index)) => Some(dex * DEX_SPAN + index),
            None => None,
        },
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/assets.rs"]
mod tests;
