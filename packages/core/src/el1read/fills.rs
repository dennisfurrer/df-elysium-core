//! A user's fills, up to a day and 500 of them: `0x8f2` to `0x8f5`.
//!
//! Fills are numbered per user, oldest first, and read in pages of ten: number `n` is on page
//! `n / 10`. [`user_fills_info`] gives the numbers that can be read now. The answers can be up to 100
//! HyperCore blocks behind the prices of the same block: [`FillsInfo::height`] says how far they go.

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::B256;
use crate::client::Read;
use crate::client::read::Fields;
use crate::utils::Address;

use super::anchor::{Anchor, anchor};
use super::at;
use super::words::{bare, tokens, uint};

/// `0x8f2`: a page of a user's fills ([`user_fills`]).
pub const USER_FILLS: Address = at(0x08, 0xf2);
/// `0x8f3`: a page of a user's TWAP slices ([`user_twap_slice_fills`]).
pub const USER_TWAP_SLICE_FILLS: Address = at(0x08, 0xf3);
/// `0x8f4`: which fills can be read ([`user_fills_info`]).
pub const USER_FILLS_INFO: Address = at(0x08, 0xf4);
/// `0x8f5`: how far back fills go ([`fills_anchor`]).
pub const FILLS_ANCHOR: Address = at(0x08, 0xf5);

/// How many items a page of fills, order statuses or funding payments holds.
pub const ITEMS_PER_PAGE: u64 = 10;

/// One fill. Prices and sizes are in the market's decimals ([`l2_book_info`](super::l2_book_info)).
///
/// Money is USD with 6 decimals on a perp, whatever its collateral. On a spot or outcome market it is
/// the token's own decimals: the quote token's for `closed_pnl`, `fee_token`'s for the fees.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Fill {
    /// The unified asset id.
    pub asset: u32,
    pub px: u64,
    pub sz: u64,
    pub is_buy: bool,
    /// Unix milliseconds.
    pub time_ms: u64,
    /// The position before the fill, in size decimals; on spot, the base balance in its
    /// `weiDecimals`.
    pub start_position: i128,
    /// What it did, in words: `Open Long`, `Close Short`, `Buy`.
    pub dir: String,
    pub closed_pnl: i64,
    /// The HyperCore transaction.
    pub hash: B256,
    pub oid: u64,
    /// Whether it took liquidity.
    pub crossed: bool,
    /// Negative for a rebate. The builder's fee is in it.
    pub fee: i64,
    pub tid: u64,
    pub fee_token: u64,
    /// `0` for none.
    pub twap_id: u64,
    /// `0` for none.
    pub cloid: u128,
    pub builder_fee: i64,
    /// Zero unless the fill was a liquidation.
    pub liquidated_user: Address,
    /// Zero for none.
    pub builder: Address,
    pub deployer_fee: i64,
}

const FILLS: &str = "(uint32 asset, uint64 px, uint64 sz, bool isBuy, uint64 time, int128 startPosition, \
    bytes32 dir, int64 closedPnl, bytes32 hash, uint64 oid, bool crossed, int64 fee, uint64 tid, uint64 feeToken, \
    uint64 twapId, uint128 cloid, int64 builderFee, address liquidatedUser, address builder, int64 deployerFee)[] fills";

fn fills(answer: &[u8]) -> Result<Vec<Fill>, AbiError> {
    let tokens = tokens(FILLS, answer)?;
    Fields::of("fills", &tokens).structs(|fill| {
        Ok(Fill {
            asset: fill.u32()?,
            px: fill.u64()?,
            sz: fill.u64()?,
            is_buy: fill.bool()?,
            time_ms: fill.u64()?,
            start_position: fill.i128()?,
            dir: fill.text()?,
            closed_pnl: fill.i64()?,
            hash: fill.word()?,
            oid: fill.u64()?,
            crossed: fill.bool()?,
            fee: fill.i64()?,
            tid: fill.u64()?,
            fee_token: fill.u64()?,
            twap_id: fill.u64()?,
            cloid: fill.u128()?,
            builder_fee: fill.i64()?,
            liquidated_user: fill.address()?,
            builder: fill.address()?,
            deployer_fee: fill.i64()?,
        })
    })
}

/// `0x8f2`: up to ten of a user's fills, oldest first. A page with none is empty.
#[must_use]
pub fn user_fills(user: Address, page: u64) -> Read<Vec<Fill>> {
    bare(USER_FILLS, &[B256::from_address(user), uint(page)], fills)
}

/// `0x8f3`: the same for the fills of a user's TWAP orders, which are numbered apart.
#[must_use]
pub fn user_twap_slice_fills(user: Address, page: u64) -> Read<Vec<Fill>> {
    bare(USER_TWAP_SLICE_FILLS, &[B256::from_address(user), uint(page)], fills)
}

/// Which of a user's fills can be read: from `first` up to but not including `next`. The two are
/// equal when there are none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FillsInfo {
    pub first: u64,
    pub next: u64,
    pub twap_first: u64,
    pub twap_next: u64,
    /// The HyperCore height every fill read of the block is current to.
    pub height: u64,
}

/// `0x8f4`: which of a user's fills can be read.
#[must_use]
pub fn user_fills_info(user: Address) -> Read<FillsInfo> {
    bare(USER_FILLS_INFO, &[B256::from_address(user)], |answer| {
        let tokens = tokens("uint64 first, uint64 next, uint64 twapFirst, uint64 twapNext, uint64 height", answer)?;
        let mut fields = Fields::of("userFillsInfo", &tokens);
        Ok(FillsInfo {
            first: fields.u64()?,
            next: fields.u64()?,
            twap_first: fields.u64()?,
            twap_next: fields.u64()?,
            height: fields.u64()?,
        })
    })
}

/// `0x8f5`: how far back fills go.
#[must_use]
pub fn fills_anchor() -> Read<Anchor> {
    bare(FILLS_ANCHOR, &[], anchor)
}

#[cfg(test)]
#[path = "tests/fills.rs"]
mod tests;
