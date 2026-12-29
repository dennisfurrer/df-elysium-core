//! Rust values as plain JavaScript ones.

use df_elysium_core::el1read::{
    AccountMarginSummary, Anchor, BasisAndValue, Bbo, BboPoint, BookInfo, BorrowLendReserveState, BorrowLendUserState,
    Condition, Delegation, DelegatorSummary, Fill, FillsInfo, Funding, FundingInfo, Health, Level, Live, OpenOrder,
    OpenOrders, Order, OrderReport, OrderState, OrderStatus, OutcomeState, OutcomeStatus, PerpAssetInfo, Point,
    Position, ReadCost, Reason, Refusal, Scanned, Snapshot, SpotBalance, SpotInfo, TokenInfo, TokenSupply, UserBalance,
    UserOpenOrders, UserVaultEquity, Window,
};
use df_elysium_core::el1write::agent::AccountState;
use df_elysium_core::el1write::{
    Answer, BatchAnswer, Element, ElementStatus, FillAnswer, FillReport, Intent, Lane, Link, Submitters, Verdict,
};
use df_elysium_core::utils::{Address, Dec};
use df_elysium_core::{B256, U256};
use js_sys::{Array, BigInt, Object, Reflect};
use wasm_bindgen::JsValue;

pub trait ToJs {
    fn to_js(&self) -> JsValue;
}

/// Sets `key` on a fresh object, which cannot fail.
pub fn set(object: &Object, key: &str, value: &JsValue) {
    let _ = Reflect::set(object, &JsValue::from_str(key), value);
}

/// An object with these properties. One whose value is `None` is set to `undefined`.
macro_rules! object {
    ($($key:literal: $value:expr),* $(,)?) => {{
        let object = js_sys::Object::new();
        $( $crate::value::set(&object, $key, &$crate::value::ToJs::to_js(&$value)); )*
        wasm_bindgen::JsValue::from(object)
    }};
}
pub(crate) use object;

macro_rules! numbers {
    ($($type:ty),*) => { $( impl ToJs for $type { fn to_js(&self) -> JsValue { JsValue::from_f64(f64::from(*self)) } } )* };
}
numbers!(u8, u16, u32, i8);

macro_rules! bigints {
    ($($type:ty),*) => { $( impl ToJs for $type { fn to_js(&self) -> JsValue { BigInt::from(*self).into() } } )* };
}
bigints!(u64, i64, u128, i128);

impl ToJs for U256 {
    fn to_js(&self) -> JsValue {
        BigInt::new(&JsValue::from_str(&self.to_string())).map_or(JsValue::UNDEFINED, JsValue::from)
    }
}

impl ToJs for bool {
    fn to_js(&self) -> JsValue {
        JsValue::from_bool(*self)
    }
}

impl ToJs for JsValue {
    fn to_js(&self) -> JsValue {
        self.clone()
    }
}

macro_rules! texts {
    ($($type:ty),*) => { $( impl ToJs for $type { fn to_js(&self) -> JsValue { JsValue::from_str(&self.to_string()) } } )* };
}
texts!(&str, String, Address, B256, Dec);

/// Bytes, as `0x` hex.
pub struct Hex<'a>(pub &'a [u8]);

impl ToJs for Hex<'_> {
    fn to_js(&self) -> JsValue {
        JsValue::from_str(&df_elysium_core::utils::hex::encode_prefixed(self.0))
    }
}

impl<T: ToJs> ToJs for Option<T> {
    fn to_js(&self) -> JsValue {
        self.as_ref().map_or(JsValue::UNDEFINED, ToJs::to_js)
    }
}

impl<T: ToJs> ToJs for [T] {
    fn to_js(&self) -> JsValue {
        self.iter().map(ToJs::to_js).collect::<Array>().into()
    }
}

impl<T: ToJs> ToJs for Vec<T> {
    fn to_js(&self) -> JsValue {
        self.as_slice().to_js()
    }
}

/// A code by its name, or as a number when this version has none for it.
macro_rules! names {
    ($type:ident { $($variant:ident => $name:literal),* $(,)? }) => {
        impl ToJs for $type {
            fn to_js(&self) -> JsValue {
                match self {
                    $( $type::$variant => JsValue::from_str($name), )*
                    other => other.code().to_js(),
                }
            }
        }
    };
}

names!(Condition { Live => "live", Lagging => "lagging", Down => "down", Halted => "halted" });
names!(Reason { None => "none", Upgrade => "upgrade", Stale => "stale", Unavailable => "unavailable" });
names!(OrderState {
    Unknown => "unknown", Open => "open", Filled => "filled", Canceled => "canceled", Rejected => "rejected",
});
names!(Verdict {
    Accepted => "accepted", Rejected => "rejected", Refused => "refused", NotSubmitted => "notSubmitted",
    Shed => "shed", Unknown => "unknown", Partial => "partial",
});
names!(ElementStatus {
    Resting => "resting", Filled => "filled", Error => "error", Cancelled => "canceled", Gone => "gone",
    Unknown => "unknown", TargetGone => "targetGone", TargetUntouched => "targetUntouched",
});

impl ToJs for Lane {
    fn to_js(&self) -> JsValue {
        JsValue::from_str(match self {
            Lane::Canonical => "canonical",
            Lane::Attested => "attested",
        })
    }
}

/// Structs as objects, each field under its name in camel case.
macro_rules! structs {
    ($($type:ident { $($key:literal: $field:ident),* $(,)? })*) => {
        $( impl ToJs for $type { fn to_js(&self) -> JsValue { object! { $($key: self.$field),* } } } )*
    };
}

structs! {
    Health {
        "status": status, "reason": reason, "since": since, "coreHeight": core_height, "coreTimeMs": core_time_ms,
        "blocksSincePin": blocks_since_pin, "coreAgeMs": core_age_ms, "epoch": epoch,
    }
    Snapshot {
        "height": height, "timeMs": time_ms, "pinnedAt": pinned_at, "pinnedBlock": pinned_block, "epoch": epoch,
    }
    Live { "height": height, "timeMs": time_ms }
    ReadCost { "gas": gas, "calldataGas": calldata_gas }
    Bbo { "bid": bid, "ask": ask }
    Position {
        "szi": szi, "entryNtl": entry_ntl, "isolatedRawUsd": isolated_raw_usd, "leverage": leverage,
        "isIsolated": is_isolated,
    }
    SpotBalance { "total": total, "hold": hold, "entryNtl": entry_ntl }
    UserVaultEquity { "equity": equity, "lockedUntilTimestamp": locked_until_timestamp }
    AccountMarginSummary {
        "accountValue": account_value, "marginUsed": margin_used, "ntlPos": ntl_pos, "rawUsd": raw_usd,
    }
    Delegation { "validator": validator, "amount": amount, "lockedUntilTimestamp": locked_until_timestamp }
    DelegatorSummary {
        "delegated": delegated, "undelegated": undelegated, "totalPendingWithdrawal": total_pending_withdrawal,
        "nPendingWithdrawals": n_pending_withdrawals,
    }
    PerpAssetInfo {
        "coin": coin, "marginTableId": margin_table_id, "szDecimals": sz_decimals, "maxLeverage": max_leverage,
        "onlyIsolated": only_isolated,
    }
    TokenInfo {
        "name": name, "spots": spots, "deployerTradingFeeShare": deployer_trading_fee_share, "deployer": deployer,
        "evmContract": evm_contract, "szDecimals": sz_decimals, "weiDecimals": wei_decimals,
        "evmExtraWeiDecimals": evm_extra_wei_decimals,
    }
    UserBalance { "user": user, "balance": balance }
    TokenSupply {
        "maxSupply": max_supply, "totalSupply": total_supply, "circulatingSupply": circulating_supply,
        "futureEmissions": future_emissions, "nonCirculatingUserBalances": non_circulating_user_balances,
    }
    BasisAndValue { "basis": basis, "value": value }
    BorrowLendUserState { "borrow": borrow, "supply": supply }
    BorrowLendReserveState {
        "borrowYearlyRateBps": borrow_yearly_rate_bps, "supplyYearlyRateBps": supply_yearly_rate_bps,
        "balance": balance, "utilizationBps": utilization_bps, "oraclePx": oracle_px, "ltvBps": ltv_bps,
        "totalSupplied": total_supplied, "totalBorrowed": total_borrowed,
    }
    Level { "px": px, "sz": sz, "orders": orders }
    BookInfo {
        "pxDecimals": px_decimals, "szDecimals": sz_decimals, "bidLevels": bid_levels, "askLevels": ask_levels,
    }
    Fill {
        "asset": asset, "px": px, "sz": sz, "isBuy": is_buy, "timeMs": time_ms, "startPosition": start_position,
        "dir": dir, "closedPnl": closed_pnl, "hash": hash, "oid": oid, "crossed": crossed, "fee": fee, "tid": tid,
        "feeToken": fee_token, "twapId": twap_id, "cloid": cloid, "builderFee": builder_fee,
        "liquidatedUser": liquidated_user, "builder": builder, "deployerFee": deployer_fee,
    }
    FillsInfo {
        "first": first, "next": next, "twapFirst": twap_first, "twapNext": twap_next, "height": height,
    }
    Anchor {
        "height": height, "digest": digest, "windowMs": window_ms, "maxItems": max_items, "sinceMs": since_ms,
    }
    Funding { "rate": rate, "timeMs": time_ms, "height": height }
    FundingInfo { "coin": coin, "first": first, "next": next, "height": height }
    Point { "value": value, "height": height, "timeMs": time_ms }
    BboPoint { "bid": bid, "ask": ask, "height": height, "timeMs": time_ms }
    Order {
        "cloid": cloid, "oid": oid, "isBuy": is_buy, "sz": sz, "limitPx": limit_px, "state": state, "status": status,
        "origSz": orig_sz, "filledSz": filled_sz, "statusHeight": status_height,
    }
    OrderReport { "working": working, "order": order, "height": height, "completeSinceMs": complete_since_ms }
    OpenOrders { "orders": orders, "height": height, "truncated": truncated }
    OpenOrder { "asset": asset, "order": order }
    UserOpenOrders { "orders": orders, "height": height, "total": total }
    OrderStatus {
        "asset": asset, "isBuy": is_buy, "limitPx": limit_px, "sz": sz, "origSz": orig_sz, "oid": oid,
        "timeMs": time_ms, "statusTimeMs": status_time_ms, "status": status, "orderType": order_type, "tif": tif,
        "reduceOnly": reduce_only, "cloid": cloid, "isTrigger": is_trigger, "triggerPx": trigger_px,
        "triggerCondition": trigger_condition, "isPositionTpsl": is_position_tpsl, "height": height,
    }
    Window { "first": first, "next": next }
    Link { "epoch": epoch, "highestR": highest_r, "coreAccount": core_account }
    Submitters { "inForce": in_force, "pending": pending, "notBeforeParent": not_before_parent }
    Element { "status": status, "key": key, "oid": oid, "filledSz": filled_sz }
}

impl ToJs for SpotInfo {
    fn to_js(&self) -> JsValue {
        object! { "name": self.name, "tokens": self.tokens.to_vec() }
    }
}

impl ToJs for OutcomeStatus {
    fn to_js(&self) -> JsValue {
        let state = match self.state() {
            OutcomeState::NeverExisted => "neverExisted".to_js(),
            OutcomeState::Active => "active".to_js(),
            OutcomeState::Settled => "settled".to_js(),
            OutcomeState::Pruned => "pruned".to_js(),
            _ => self.status.to_js(),
        };
        object! { "status": state, "settledValue": self.settled_value, "question": self.question }
    }
}

impl ToJs for Scanned {
    fn to_js(&self) -> JsValue {
        object! {
            "address": self.address, "success": self.success, "size": self.size, "data": Hex(&self.data),
            "unavailable": self.unavailable(),
        }
    }
}

impl ToJs for AccountState {
    fn to_js(&self) -> JsValue {
        object! {
            "emitter": self.emitter, "epoch": self.epoch, "shard": self.shard,
            "parent": Hex(&self.parent.to_compressed()), "model": self.model, "highestR": self.highest_r,
            "lastAgent": self.last_agent,
        }
    }
}

impl ToJs for Refusal {
    fn to_js(&self) -> JsValue {
        match self {
            Refusal::Unavailable { reason } => object! { "kind": "unavailable", "reason": *reason },
            Refusal::NoValue => object! { "kind": "noValue" },
            Refusal::NotPinned => object! { "kind": "notPinned" },
            Refusal::NotAvailable { at } => object! { "kind": "notAvailable", "at": *at },
            Refusal::NotLive { status, age_ms } => {
                object! { "kind": "notLive", "status": *status, "ageMs": *age_ms }
            }
            _ => object! { "kind": "unknown" },
        }
    }
}

impl ToJs for Intent {
    fn to_js(&self) -> JsValue {
        object! {
            "lane": self.lane, "account": self.account, "id": self.id, "link": self.link,
            "confirmations": self.confirmations, "blocking": self.blocking, "submitter": self.submitter,
            "txHash": self.tx_hash, "origin": self.origin, "nonce": self.nonce, "payload": Hex(&self.payload),
            "actionId": df_elysium_core::el1write::action_id(&self.payload), "cloid": self.cloid(),
        }
    }
}

impl ToJs for FillReport {
    fn to_js(&self) -> JsValue {
        object! {
            "element": self.element, "seq": self.seq, "isFinal": self.is_final(), "isCrossed": self.is_crossed(),
            "isTerminal": self.is_terminal(), "isStopped": self.is_stopped(), "step": self.step, "tid": self.tid,
            "oid": self.oid, "px": self.px, "sz": self.sz, "orderCumSz": self.order_cum_sz, "cumSz": self.cum_sz,
            "cumQuote": self.cum_quote, "timeMs": self.time_ms, "coreHeight": self.core_height,
            "placedBy": self.placed_by,
        }
    }
}

impl ToJs for Answer {
    fn to_js(&self) -> JsValue {
        object! {
            "receiver": self.receiver, "intent": self.intent, "status": self.status, "isDead": self.status.is_dead(),
            "coreHeight": self.core_height, "filledSz": self.filled_sz, "signature": Hex(&self.signature),
        }
    }
}

impl ToJs for BatchAnswer {
    fn to_js(&self) -> JsValue {
        object! {
            "receiver": self.receiver, "intent": self.intent, "status": self.status, "isDead": self.status.is_dead(),
            "coreHeight": self.core_height, "elements": self.elements, "signature": Hex(&self.signature),
        }
    }
}

impl ToJs for FillAnswer {
    fn to_js(&self) -> JsValue {
        object! {
            "receiver": self.receiver, "intent": self.intent, "report": self.report, "fill": Hex(&self.fill),
            "signature": Hex(&self.signature),
        }
    }
}
