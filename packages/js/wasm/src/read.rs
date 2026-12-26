//! Every read, by name: the call that makes it, and how its answer reads.

use df_elysium_core::client::{CallRequest, Read};
use df_elysium_core::el1read::{self, PriceKind, Side};
use df_elysium_core::el1write::{self, Lane};
use df_elysium_core::utils::Address;
use df_elysium_core::{B256, U256};
use js_sys::Array;
use wasm_bindgen::prelude::*;

use crate::argument::{Any, FromJs, given, named};
use crate::value::{Hex, ToJs, object, set};

/// Reads whose Rust function borrows its bytes.
fn scan(calldata: Vec<u8>) -> Read<Vec<el1read::Scanned>> {
    el1read::scan(&calldata)
}
fn next_intent_id(lane: Lane, account: Address, payload: Vec<u8>) -> Read<B256> {
    el1write::next_intent_id(lane, account, &payload)
}
fn callback_cost(payload: Vec<u8>, gas_limit: u64, gas_price: u64) -> Read<U256> {
    el1write::callback_cost(&payload, gas_limit, gas_price)
}

/// `{ to, data, gas }`, each only when the call has it.
pub fn request(call: &CallRequest) -> JsValue {
    let object = js_sys::Object::new();
    if let Some(to) = call.to {
        set(&object, "to", &to.to_js());
    }
    set(&object, "data", &Hex(&call.data).to_js());
    if let Some(gas) = call.gas {
        set(&object, "gas", &gas.to_js());
    }
    object.into()
}

fn argument<T: FromJs>(args: &Array, at: &mut u32, name: &str) -> Result<T, JsError> {
    let value = args.get(*at);
    *at += 1;
    named(name, T::from_js(&value)).map_err(|bad| JsError::new(&bad))
}

macro_rules! reads {
    ($($name:literal: $read:path $(, $arg:ident: $type:ty)*;)*) => {
        /// The call that makes the read `name` with `args`: `{ to, data, gas }`.
        #[wasm_bindgen(js_name = readCall)]
        pub fn read_call(name: JsValue, args: Array) -> Result<JsValue, JsError> {
            #[allow(unused_mut, unused_variables)]
            let mut at = 0;
            let name: String = given("name", &name)?;
            match name.as_str() {
                $( $name => {
                    $( let $arg = argument::<$type>(&args, &mut at, stringify!($arg))?; )*
                    Ok(request(&$read($($arg),*).call))
                } )*
                _ => Err(JsError::new(&format!("`{name}` is not a read"))),
            }
        }

        /// The answer of the read `name`, given as hex.
        #[wasm_bindgen(js_name = readAnswer)]
        pub fn read_answer(name: JsValue, answer: JsValue) -> Result<JsValue, JsError> {
            let (name, answer): (String, Vec<u8>) = (given("name", &name)?, given("answer", &answer)?);
            match name.as_str() {
                $( $name => Ok($read($(<$type as Any>::any()),*).decode(&answer)?.to_js()), )*
                _ => Err(JsError::new(&format!("`{name}` is not a read"))),
            }
        }

        /// The names of all reads.
        #[wasm_bindgen(js_name = readNames)]
        pub fn read_names() -> Vec<String> {
            vec![$($name.to_owned()),*]
        }
    };
}

reads! {
    // 0xe15
    "health": el1read::health;
    "requireLive": el1read::require_live, max_age_ms: u64;
    "coreBlock": el1read::core_block, pins_ago: u64;
    "coreBlockAt": el1read::core_block_at, height: u64;
    "blockTimeMs": el1read::block_time_ms;
    "readCost": el1read::read_cost, read: Address, input: u64, output: u64;
    // 0x800 to 0x814
    "position": el1read::position2, user: Address, perp: u32;
    "spotBalance": el1read::spot_balance, user: Address, token: u64;
    "userVaultEquity": el1read::user_vault_equity, user: Address, vault: Address;
    "withdrawable": el1read::withdrawable, user: Address;
    "delegations": el1read::delegations, user: Address;
    "delegatorSummary": el1read::delegator_summary, user: Address;
    "markPx": el1read::mark_px, perp: u32;
    "oraclePx": el1read::oracle_px, perp: u32;
    "spotPx": el1read::spot_px, spot: u32;
    "height": el1read::height;
    "perpAssetInfo": el1read::perp_asset_info, perp: u32;
    "spotInfo": el1read::spot_info, spot: u32;
    "tokenInfo": el1read::token_info, token: u32;
    "tokenSupply": el1read::token_supply, token: u32;
    "bbo": el1read::bbo, asset: u32;
    "accountMarginSummary": el1read::account_margin_summary, perp_dex: u32, user: Address;
    "coreUserExists": el1read::core_user_exists, user: Address;
    "borrowLendUserState": el1read::borrow_lend_user_state, user: Address, token: u64;
    "borrowLendReserveState": el1read::borrow_lend_reserve_state, token: u64;
    "outcomeStatus": el1read::outcome_status, outcome: u32;
    // 0x8ef to 0x8ff
    "l2Book": el1read::l2_book, asset: u32, side: Side, page: u64;
    "l2BookInfo": el1read::l2_book_info, asset: u32;
    "userFills": el1read::user_fills, user: Address, page: u64;
    "userTwapSliceFills": el1read::user_twap_slice_fills, user: Address, page: u64;
    "userFillsInfo": el1read::user_fills_info, user: Address;
    "fillsAnchor": el1read::fills_anchor;
    "userOrderStatuses": el1read::user_order_statuses, user: Address, page: u64;
    "userOrderStatusesInfo": el1read::user_order_statuses_info, user: Address;
    "orderStatusByOid": el1read::order_status_by_oid, user: Address, oid: u64;
    "orderStatusByCloid": el1read::order_status_by_cloid, user: Address, cloid: u128;
    "orderStatusesAnchor": el1read::order_statuses_anchor;
    "orderByCloid": el1read::order_by_cloid, user: Address, asset: u32, cloid: u128;
    "openOrders": el1read::open_orders, user: Address, asset: u32, limit: u16;
    "userOpenOrders": el1read::user_open_orders, user: Address, start: u32, limit: u16;
    "priceRange": el1read::price_range, kind: PriceKind, index: u32, from: u64, to: u64;
    "bboRange": el1read::bbo_range, asset: u32, from: u64, to: u64;
    "markPxAt": el1read::mark_px_at, perp: u32, height: u64;
    "oraclePxAt": el1read::oracle_px_at, perp: u32, height: u64;
    "spotPxAt": el1read::spot_px_at, spot: u32, height: u64;
    "bboAt": el1read::bbo_at, asset: u32, height: u64;
    "fundingRate": el1read::funding_rate, perp: u32;
    "fundingInfo": el1read::funding_info, perp: u32;
    "fundingHistory": el1read::funding_history, perp: u32, page: u64;
    "fundingAnchor": el1read::funding_anchor;
    "scan": scan, calldata: Vec<u8>;
    // EL1Write's registry and lanes
    "linkOf": el1write::link_of, emitter: Address;
    "lanes": el1write::lanes;
    "isLane": el1write::is_lane, address: Address;
    "callbackCollector": el1write::callback_collector;
    "callbackCost": callback_cost, payload: Vec<u8>, gas_limit: u64, gas_price: u64;
    "fillCallbackCost": el1write::fill_callback_cost, gas_limit: u64, gas_price: u64;
    "minCallbackGas": el1write::min_callback_gas;
    "maxCallbackGas": el1write::max_callback_gas;
    "minCallbackGasPrice": el1write::min_callback_gas_price;
    "nextIntentId": next_intent_id, lane: Lane, account: Address, payload: Vec<u8>;
    "submitterInForce": el1write::submitter_in_force, lane: Lane, account: Address;
    "submitters": el1write::submitters, lane: Lane, account: Address;
    "followsOperator": el1write::follows_operator, lane: Lane, account: Address;
    "callbackBalance": el1write::callback_balance, lane: Lane, account: Address;
    "callbackRefundable": el1write::callback_refundable, lane: Lane, account: Address;
    // On HyperEVM
    "accountState": el1write::agent::account_state, core_account: Address;
    "agentOnChain": el1write::agent::agent_on_chain, core_account: Address, r: u32;
}

/// The calls of a list of `{ to, data }`.
fn calls(reads: &Array) -> Result<Vec<CallRequest>, JsError> {
    let mut calls = Vec::new();
    for (at, read) in reads.iter().enumerate() {
        let get = |key: &str| js_sys::Reflect::get(&read, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED);
        let to = get("to");
        let to = if to.is_undefined() { None } else { Some(Address::from_js(&to)) };
        let data = Vec::from_js(&get("data"));
        let read = to.transpose().and_then(|to| Ok(CallRequest { to, data: data?, ..CallRequest::default() }));
        calls.push(named(&format!("[{at}]"), read).map_err(|bad| JsError::new(&bad))?);
    }
    Ok(calls)
}

/// The access list that declares a transaction's reads, once they fit what one can declare.
#[wasm_bindgen(js_name = accessList)]
pub fn access_list(reads: Array) -> Result<JsValue, JsError> {
    let calls = calls(&reads)?;
    el1read::check_reads(&calls)?;
    let list = el1read::access_list(&calls).ok_or_else(|| JsError::new("the reads do not fit an access list"))?;
    let items = list.iter().map(|item| object! { "address": item.address, "storageKeys": item.storage_keys });
    Ok(items.collect::<Array>().into())
}

/// How EL1Read counts a read of `address`.
#[wasm_bindgen]
pub fn tier(address: JsValue) -> Result<JsValue, JsError> {
    let name = el1read::tier(given("address", &address)?).map(|tier| match tier {
        el1read::Tier::Free => "free",
        el1read::Tier::Fast => "fast",
        el1read::Tier::Heavy => "heavy",
    });
    Ok(name.to_js())
}

/// The refusal in a revert's data, if EL1Read made it.
#[wasm_bindgen]
pub fn refusal(data: JsValue) -> JsValue {
    Vec::from_js(&data).ok().and_then(|data| el1read::Refusal::decode(&data)).to_js()
}

/// The asset id of a perp index.
#[wasm_bindgen(js_name = perpAsset)]
pub fn perp_asset(perp: JsValue) -> Result<JsValue, JsError> {
    Ok(el1read::perp_asset(given("perp", &perp)?).map(|asset| asset.id()).to_js())
}

/// A raw perp price as a person reads it.
#[wasm_bindgen(js_name = perpPrice)]
pub fn perp_price(raw: JsValue, sz_decimals: JsValue) -> Result<JsValue, JsError> {
    Ok(el1read::perp_price(given("raw", &raw)?, given("szDecimals", &sz_decimals)?).to_js())
}

/// A raw spot price as a person reads it.
#[wasm_bindgen(js_name = spotPrice)]
pub fn spot_price(raw: JsValue, base_sz_decimals: JsValue) -> Result<JsValue, JsError> {
    Ok(el1read::spot_price(given("raw", &raw)?, given("baseSzDecimals", &base_sz_decimals)?).to_js())
}
