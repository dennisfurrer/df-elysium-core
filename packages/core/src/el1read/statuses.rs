//! How a user's orders changed, up to an hour and 1,000 changes: `0x8f6` to `0x8fa`.
//!
//! Changes are numbered per user, oldest first, and read in pages of ten, as fills are
//! ([`user_fills`](super::user_fills)). A resting order can outlive its last change here: for where it
//! stands now, [`order_by_cloid`](super::order_by_cloid).

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::B256;
use crate::client::Read;
use crate::client::read::Fields;
use crate::utils::Address;

use super::anchor::{Anchor, anchor};
use super::at;
use super::words::{bare, tokens, uint};

/// `0x8f6`: a page of a user's order changes ([`user_order_statuses`]).
pub const USER_ORDER_STATUSES: Address = at(0x08, 0xf6);
/// `0x8f7`: which changes can be read ([`user_order_statuses_info`]).
pub const USER_ORDER_STATUSES_INFO: Address = at(0x08, 0xf7);
/// `0x8f8`: an order's last change, by order id ([`order_status_by_oid`]).
pub const ORDER_STATUS_BY_OID: Address = at(0x08, 0xf8);
/// `0x8f9`: an order's last change, by client id ([`order_status_by_cloid`]).
pub const ORDER_STATUS_BY_CLOID: Address = at(0x08, 0xf9);
/// `0x8fa`: how far back changes go ([`order_statuses_anchor`]).
pub const ORDER_STATUSES_ANCHOR: Address = at(0x08, 0xfa);

/// One change of an order's status, in the market's decimals
/// ([`l2_book_info`](super::l2_book_info)).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct OrderStatus {
    /// The unified asset id.
    pub asset: u32,
    pub is_buy: bool,
    pub limit_px: u64,
    /// What was left of it.
    pub sz: u64,
    pub orig_sz: u64,
    pub oid: u64,
    /// When it was placed, unix milliseconds.
    pub time_ms: u64,
    /// When it changed, unix milliseconds.
    pub status_time_ms: u64,
    /// HyperCore's own word: `open`, `filled`, `canceled`, `rejected` and others.
    pub status: String,
    /// `Limit`, `Stop Market` and others.
    pub order_type: String,
    /// `Gtc`, `Alo`, `Ioc`; empty when it has none.
    pub tif: String,
    pub reduce_only: bool,
    /// `0` for none.
    pub cloid: u128,
    pub is_trigger: bool,
    /// `0` for none.
    pub trigger_px: u64,
    /// `N/A` for none.
    pub trigger_condition: String,
    /// Whether it is a take profit or stop loss on the whole position.
    pub is_position_tpsl: bool,
    /// The HyperCore height it changed at.
    pub height: u64,
}

const STATUSES: &str = "(uint32 asset, bool isBuy, uint64 limitPx, uint64 sz, uint64 origSz, uint64 oid, \
    uint64 timestamp, uint64 statusTimestamp, bytes32 status, bytes32 orderType, bytes32 tif, bool reduceOnly, \
    uint128 cloid, bool isTrigger, uint64 triggerPx, bytes32 triggerCondition, bool isPositionTpsl, \
    uint64 height)[] statuses";

/// `0x8f6`: up to ten of a user's order changes, oldest first. A page with none is empty.
#[must_use]
pub fn user_order_statuses(user: Address, page: u64) -> Read<Vec<OrderStatus>> {
    bare(USER_ORDER_STATUSES, &[B256::from_address(user), uint(page)], |answer| {
        let tokens = tokens(STATUSES, answer)?;
        Fields::of("userOrderStatuses", &tokens).structs(|one| {
            Ok(OrderStatus {
                asset: one.u32()?,
                is_buy: one.bool()?,
                limit_px: one.u64()?,
                sz: one.u64()?,
                orig_sz: one.u64()?,
                oid: one.u64()?,
                time_ms: one.u64()?,
                status_time_ms: one.u64()?,
                status: one.text()?,
                order_type: one.text()?,
                tif: one.text()?,
                reduce_only: one.bool()?,
                cloid: one.u128()?,
                is_trigger: one.bool()?,
                trigger_px: one.u64()?,
                trigger_condition: one.text()?,
                is_position_tpsl: one.bool()?,
                height: one.u64()?,
            })
        })
    })
}

/// Which items of a numbered history can be read: from `first` up to but not including `next`. The
/// two are equal when there are none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Window {
    pub first: u64,
    pub next: u64,
}

/// `0x8f7`: which of a user's order changes can be read.
#[must_use]
pub fn user_order_statuses_info(user: Address) -> Read<Window> {
    bare(USER_ORDER_STATUSES_INFO, &[B256::from_address(user)], |answer| {
        let tokens = tokens("uint64 first, uint64 next", answer)?;
        let mut fields = Fields::of("userOrderStatusesInfo", &tokens);
        Ok(Window { first: fields.u64()?, next: fields.u64()? })
    })
}

/// The number of a change, if one was found.
fn found(answer: &[u8]) -> Result<Option<u64>, AbiError> {
    let tokens = tokens("bool found, uint64 seq", answer)?;
    let mut fields = Fields::of("orderStatus", &tokens);
    let found = fields.bool()?;
    let seq = fields.u64()?;
    Ok(found.then_some(seq))
}

/// `0x8f8`: the number of an order's last change, for [`user_order_statuses`]. `None` when the history
/// has none; the order may still rest.
#[must_use]
pub fn order_status_by_oid(user: Address, oid: u64) -> Read<Option<u64>> {
    bare(ORDER_STATUS_BY_OID, &[B256::from_address(user), uint(oid)], found)
}

/// `0x8f9`: the same by client id. A `cloid` of 0 is never found.
#[must_use]
pub fn order_status_by_cloid(user: Address, cloid: u128) -> Read<Option<u64>> {
    bare(ORDER_STATUS_BY_CLOID, &[B256::from_address(user), uint(cloid)], found)
}

/// `0x8fa`: how far back order changes go.
#[must_use]
pub fn order_statuses_anchor() -> Read<Anchor> {
    bare(ORDER_STATUSES_ANCHOR, &[], anchor)
}

#[cfg(test)]
#[path = "tests/statuses.rs"]
mod tests;
