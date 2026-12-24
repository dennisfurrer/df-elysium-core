//! A user's orders as they stand: `0x8fb` to `0x8fd`. How they got there is in
//! [`user_order_statuses`](super::user_order_statuses).
//!
//! The answers can be up to 100 HyperCore blocks behind the prices of the same block. Each carries
//! the `height` it is current to: check it before acting on an order that is missing.

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::B256;
use crate::client::Read;
use crate::client::read::Fields;
use crate::utils::Address;

use super::at;
use super::words::{bare, tokens, uint};

/// `0x8fb`: one order by its client id ([`order_by_cloid`]).
pub const ORDER_BY_CLOID: Address = at(0x08, 0xfb);
/// `0x8fc`: a user's resting orders on one market ([`open_orders`]).
pub const OPEN_ORDERS: Address = at(0x08, 0xfc);
/// `0x8fd`: a user's resting orders on every market ([`user_open_orders`]).
pub const USER_OPEN_ORDERS: Address = at(0x08, 0xfd);

/// The most orders one [`open_orders`] answers.
pub const MAX_OPEN_ORDERS: u16 = 48;
/// The most orders one [`user_open_orders`] answers.
pub const MAX_USER_OPEN_ORDERS: u16 = 40;

/// Where an order stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OrderState {
    /// 0: nothing is known of it since the start of the history. It may still rest or arrive.
    Unknown,
    /// 1: open, or a trigger order that fired.
    Open,
    /// 2
    Filled,
    /// 3
    Canceled,
    /// 4
    Rejected,
    /// 5, for a status the others do not name: [`Order::status`] has it in words.
    Other(u8),
}

impl OrderState {
    #[must_use]
    pub const fn from_code(code: u8) -> OrderState {
        match code {
            0 => OrderState::Unknown,
            1 => OrderState::Open,
            2 => OrderState::Filled,
            3 => OrderState::Canceled,
            4 => OrderState::Rejected,
            other => OrderState::Other(other),
        }
    }

    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            OrderState::Unknown => 0,
            OrderState::Open => 1,
            OrderState::Filled => 2,
            OrderState::Canceled => 3,
            OrderState::Rejected => 4,
            OrderState::Other(other) => other,
        }
    }
}

/// An order, in the market's decimals ([`l2_book_info`](super::l2_book_info)).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Order {
    /// `0` for none.
    pub cloid: u128,
    pub oid: u64,
    pub is_buy: bool,
    /// What still rests: `0` once it is closed, however it closed.
    pub sz: u64,
    pub limit_px: u64,
    pub state: OrderState,
    /// HyperCore's own word for it: `open`, `filled`, `canceled`. Empty when unknown.
    pub status: String,
    pub orig_sz: u64,
    /// How much of it filled. Kinetiq's docs call it `orig_sz - sz`, which holds only while it is open:
    /// a canceled order was seen with 0 in both `sz` and `filled_sz`.
    pub filled_sz: u64,
    /// The HyperCore height its status last changed at.
    pub status_height: u64,
}

const ORDER: &str = "(uint128 cloid, uint64 oid, bool isBuy, uint64 sz, uint64 limitPx, uint8 state, \
    bytes32 status, uint64 origSz, uint64 filledSz, uint64 statusHeight)";

fn order(fields: &mut Fields<'_>) -> Result<Order, AbiError> {
    Ok(Order {
        cloid: fields.u128()?,
        oid: fields.u64()?,
        is_buy: fields.bool()?,
        sz: fields.u64()?,
        limit_px: fields.u64()?,
        state: OrderState::from_code(fields.u8()?),
        status: fields.text()?,
        orig_sz: fields.u64()?,
        filled_sz: fields.u64()?,
        status_height: fields.u64()?,
    })
}

/// What [`order_by_cloid`] knows of an order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct OrderReport {
    /// Whether it is open.
    pub working: bool,
    pub order: Order,
    /// The HyperCore height the answer is current to.
    pub height: u64,
    /// Since when every status change is covered, unix milliseconds. [`OrderState::Unknown`] says
    /// nothing about the time before it.
    pub complete_since_ms: u64,
}

/// `0x8fb`: the order a user placed on `asset`, a unified asset id, with `cloid`. A `cloid` of 0
/// always answers [`OrderState::Unknown`]. One whose latest status is on another market is refused.
///
/// Unknown is not proof that an order does not exist: it covers this user, market and cloid from
/// `complete_since_ms` to `height` only.
#[must_use]
pub fn order_by_cloid(user: Address, asset: u32, cloid: u128) -> Read<OrderReport> {
    bare(ORDER_BY_CLOID, &[B256::from_address(user), uint(asset), uint(cloid)], |answer| {
        let tokens = tokens(&format!("bool working, {ORDER} order, uint64 height, uint64 completeSinceMs"), answer)?;
        let mut fields = Fields::of("orderByCloid", &tokens);
        Ok(OrderReport {
            working: fields.bool()?,
            order: order(&mut fields.inner()?)?,
            height: fields.u64()?,
            complete_since_ms: fields.u64()?,
        })
    })
}

/// A user's resting orders on one market.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct OpenOrders {
    /// Oldest first.
    pub orders: Vec<Order>,
    /// The HyperCore height the answer is current to.
    pub height: u64,
    /// Whether more rest than were asked for.
    pub truncated: bool,
}

/// `0x8fc`: a user's resting orders on `asset`, a unified asset id, `limit` of them at most, and
/// never more than [`MAX_OPEN_ORDERS`].
#[must_use]
pub fn open_orders(user: Address, asset: u32, limit: u16) -> Read<OpenOrders> {
    bare(OPEN_ORDERS, &[B256::from_address(user), uint(asset), uint(limit)], |answer| {
        let tokens = tokens(&format!("{ORDER}[] orders, uint64 height, bool truncated"), answer)?;
        let mut fields = Fields::of("openOrders", &tokens);
        Ok(OpenOrders { orders: fields.structs(order)?, height: fields.u64()?, truncated: fields.bool()? })
    })
}

/// A resting order and its market.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct OpenOrder {
    /// The unified asset id.
    pub asset: u32,
    pub order: Order,
}

/// A page of a user's resting orders on every market.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct UserOpenOrders {
    /// By asset id, then oldest first.
    pub orders: Vec<OpenOrder>,
    /// The HyperCore height the answer is current to. Start again from 0 if it changes between pages.
    pub height: u64,
    /// How many rest in all.
    pub total: u32,
}

/// `0x8fd`: a user's resting orders on every market, from `start`, `limit` of them at most and never
/// more than [`MAX_USER_OPEN_ORDERS`]. The next page starts at `start` plus how many came, until that
/// is `total`.
#[must_use]
pub fn user_open_orders(user: Address, start: u32, limit: u16) -> Read<UserOpenOrders> {
    bare(USER_OPEN_ORDERS, &[B256::from_address(user), uint(start), uint(limit)], |answer| {
        let returns = format!("(uint32 asset, {ORDER} order)[] orders, uint64 height, uint32 total");
        let tokens = tokens(&returns, answer)?;
        let mut fields = Fields::of("userOpenOrders", &tokens);
        Ok(UserOpenOrders {
            orders: fields.structs(|one| Ok(OpenOrder { asset: one.u32()?, order: order(&mut one.inner()?)? }))?,
            height: fields.u64()?,
            total: fields.u32()?,
        })
    })
}

#[cfg(test)]
#[path = "tests/orders.rs"]
mod tests;
