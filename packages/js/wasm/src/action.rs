//! An action object as the payload a lane takes.

use df_elysium_core::el1write::{Action, Modify, Order};
use wasm_bindgen::prelude::*;

use crate::argument::{Bad, FromJs, Properties, named};
use crate::value::{Hex, ToJs};

impl FromJs for Order {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        let mut order = Properties::of(value)?;
        let read = read_order(&mut order)?;
        order.finish()?;
        Ok(read)
    }
}

fn read_order(from: &mut Properties) -> Result<Order, Bad> {
    let (asset, is_buy) = (from.required("asset")?, from.required("isBuy")?);
    let (price, size) = (from.required("price")?, from.required("size")?);
    let mut order = Order::new(asset, is_buy, price, size, from.required("tif")?).map_err(|bad| bad.to_string())?;
    order.reduce_only = from.required("reduceOnly")?;
    order.cloid = from.optional("cloid")?.unwrap_or_default();
    Ok(order)
}

impl FromJs for Modify {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        let mut modify = Properties::of(value)?;
        let read = Modify { target: modify.required("target")?, order: modify.required("order")? };
        modify.finish()?;
        Ok(read)
    }
}

/// `{ asset, <key> }`, what a batch of cancels lists.
fn pair<T: FromJs>(value: &JsValue, key: &'static str) -> Result<(u32, T), Bad> {
    let mut pair = Properties::of(value)?;
    let read = (pair.required("asset")?, pair.required(key)?);
    pair.finish()?;
    Ok(read)
}

fn read(value: &JsValue) -> Result<Action, Bad> {
    let mut from = Properties::of(value)?;
    let kind: String = from.required("type")?;
    let action = match kind.as_str() {
        "place" => Action::Place(from.required("order")?),
        "cancelByOid" => Action::CancelByOid { asset: from.required("asset")?, oid: from.required("oid")? },
        "cancelByCloid" => Action::CancelByCloid { asset: from.required("asset")?, cloid: from.required("cloid")? },
        "modify" => Action::Modify {
            modify: Modify { target: from.required("target")?, order: from.required("order")? },
            expires_after: from.optional("expiresAfter")?,
        },
        "batchPlace" => Action::BatchPlace {
            orders: from.list("orders", Order::from_js)?,
            expires_after: from.optional("expiresAfter")?,
        },
        "batchModify" => Action::BatchModify {
            modifies: from.list("modifies", Modify::from_js)?,
            expires_after: from.optional("expiresAfter")?,
        },
        "batchCancelByOid" => Action::BatchCancelByOid(from.list("orders", |order| pair(order, "oid"))?),
        "batchCancelByCloid" => Action::BatchCancelByCloid(from.list("orders", |order| pair(order, "cloid"))?),
        "updateLeverage" => Action::UpdateLeverage {
            asset: from.required("asset")?,
            is_cross: from.required("isCross")?,
            leverage: from.required("leverage")?,
        },
        "updateIsolatedMargin" => Action::UpdateIsolatedMargin {
            asset: from.required("asset")?,
            is_buy: from.required("isBuy")?,
            add: from.required("add")?,
            usd: from.required("usd")?,
        },
        "scheduleCancel" => Action::ScheduleCancel { time_ms: from.optional("timeMs")? },
        "usdClassTransfer" => {
            Action::UsdClassTransfer { usd: from.required("usd")?, to_perp: from.required("toPerp")? }
        }
        "subAccountTransfer" => Action::SubAccountTransfer {
            sub_account: from.required("subAccount")?,
            deposit: from.required("deposit")?,
            usd: from.required("usd")?,
        },
        "subAccountSpotTransfer" => Action::SubAccountSpotTransfer {
            sub_account: from.required("subAccount")?,
            deposit: from.required("deposit")?,
            token: from.required("token")?,
            wei: from.required("wei")?,
        },
        "createSubAccount" => Action::CreateSubAccount { name: from.required("name")? },
        "claimRewards" => Action::ClaimRewards,
        "setReferrer" => Action::SetReferrer { code: from.required("code")? },
        "toggleBigBlocks" => Action::ToggleBigBlocks { enable: from.required("enable")? },
        "borrowLend" => Action::BorrowLend {
            operation: from.required("operation")?,
            token: from.required("token")?,
            wei: from.required("wei")?,
        },
        "setAbstraction" => {
            Action::SetAbstraction { user: from.required("user")?, abstraction: from.required("abstraction")? }
        }
        "outcome" => Action::Outcome {
            operation: from.required("operation")?,
            question: from.required("question")?,
            outcome: from.required("outcome")?,
            wei: from.required("wei")?,
        },
        "agentSendAsset" => Action::AgentSendAsset {
            destination: from.required("destination")?,
            sub_account: from.required("subAccount")?,
            source_dex: from.required("sourceDex")?,
            destination_dex: from.required("destinationDex")?,
            token: from.required("token")?,
            wei: from.required("wei")?,
        },
        "requestEvmContract" => Action::RequestEvmContract {
            token: from.required("token")?,
            contract: from.required("contract")?,
            extra_wei_decimals: from.required("extraWeiDecimals")?,
        },
        other => return Err(format!("type: `{other}` is not an action")),
    };
    from.finish()?;
    Ok(action)
}

/// The payload of an action object, as hex.
#[wasm_bindgen]
pub fn payload(action: JsValue) -> Result<JsValue, JsError> {
    let action = named("action", read(&action)).map_err(|bad| JsError::new(&bad))?;
    Ok(Hex(&action.payload()?).to_js())
}
