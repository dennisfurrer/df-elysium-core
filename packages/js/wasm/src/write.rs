//! EL1Write's calls, and what its logs and callbacks say.

use df_elysium_core::client::{Call, Log};
use df_elysium_core::el1write::{self, Answer, BatchAnswer, FillAnswer, FillReport, Lane, LaneError, Link, Options};
use df_elysium_core::utils::{Address, hex};
use df_elysium_core::{B256, U256};
use js_sys::Array;
use wasm_bindgen::prelude::*;

use crate::argument::{Bad, FromJs, Properties, given, named};
use crate::value::{Hex, ToJs, object, set};

fn refuse(bad: Bad) -> JsError {
    JsError::new(&bad)
}

/// `{ to, data, value }`, what viem's `sendTransaction` takes.
fn transaction(call: &Call) -> JsValue {
    object! { "to": call.to, "data": Hex(&call.data), "value": call.value }
}

/// A call to a lane or the registry: `{ type, ... }`.
#[wasm_bindgen(js_name = writeCall)]
pub fn write_call(call: JsValue) -> Result<JsValue, JsError> {
    named("call", write(&call)).map(|call| transaction(&call)).map_err(refuse)
}

fn write(value: &JsValue) -> Result<Call, Bad> {
    let mut from = Properties::of(value)?;
    let kind: String = from.required("type")?;
    let call = match kind.as_str() {
        "emitIntent" => {
            let (lane, payload) = (from.required("lane")?, from.required::<Vec<u8>>("payload")?);
            let value = from.optional("value")?.unwrap_or(U256::ZERO);
            match from.optional("options")? {
                Some(options) => el1write::emit_intent_with_options(lane, &payload, &options, value),
                None if !value.is_zero() => return Err("value: only with options".to_owned()),
                None => el1write::emit_intent(lane, &payload),
            }
        }
        "setLink" => el1write::set_link(&Link {
            epoch: from.optional("epoch")?.unwrap_or_default(),
            highest_r: from.required("highestR")?,
            core_account: from.required("coreAccount")?,
        }),
        "advanceHighestR" => el1write::advance_highest_r(from.required("highestR")?),
        "fundCallbacks" => {
            el1write::fund_callbacks(from.required("lane")?, from.required("account")?, from.required("value")?)
        }
        "withdrawCallbacks" => el1write::withdraw_callbacks(from.required("lane")?, from.required("amount")?),
        "revokeSubmitter" => el1write::revoke_submitter(from.required("lane")?, from.required("notBeforeParent")?),
        "followOperator" => el1write::follow_operator(from.required("lane")?, from.required("notBeforeParent")?),
        other => return Err(format!("type: `{other}` is not a call")),
    };
    from.finish()?;
    Ok(call)
}

impl FromJs for Options {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        let mut from = Properties::of(value)?;
        let options = Options {
            confirmations: from.optional("confirmations")?.unwrap_or_default(),
            callback_to: from.optional("callbackTo")?,
            callback_gas_limit: from.optional("callbackGasLimit")?.unwrap_or_default(),
            callback_gas_price: from.optional("callbackGasPrice")?.unwrap_or_default(),
            callback_priority_fee: from.optional("callbackPriorityFee")?.unwrap_or_default(),
            max_verdict_fee: from.optional("maxVerdictFee")?.unwrap_or(U256::ZERO),
            max_fill_fee: from.optional("maxFillFee")?.unwrap_or(U256::ZERO),
            blocking: from.optional("blocking")?.unwrap_or_default(),
            max_fills: from.optional("maxFills")?.unwrap_or_default(),
            fill_gas_limit: from.optional("fillGasLimit")?.unwrap_or_default(),
            min_fill_notional: from.optional("minFillNotional")?.unwrap_or_default(),
            add_fills: from.optional("addFills")?.unwrap_or_default(),
        };
        from.finish()?;
        Ok(options)
    }
}

/// The wei an intent with `options` sets aside.
#[wasm_bindgen]
pub fn reserve(options: JsValue, modified: JsValue) -> Result<JsValue, JsError> {
    let options: Options = given("options", &options)?;
    options
        .reserve(given("modified", &modified)?)
        .map(|wei| wei.to_js())
        .ok_or_else(|| JsError::new("more wei than fits uint256"))
}

/// The intents in a receipt's logs: `{ address, topics, data }` each.
#[wasm_bindgen]
pub fn intents(logs: Array) -> Result<JsValue, JsError> {
    let read = |log: JsValue| -> Result<Log, Bad> {
        let get = |key: &str| js_sys::Reflect::get(&log, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED);
        let topics = get("topics");
        let topics: &Array = topics.dyn_ref().ok_or_else(|| "topics: not an array".to_owned())?;
        let address = named("address", Address::from_js(&get("address")))?;
        let topics: Vec<B256> = named("topics", topics.iter().map(|topic| B256::from_js(&topic)).collect())?;
        let data: Vec<u8> = named("data", Vec::from_js(&get("data")))?;
        // `Log` is only made from a node's JSON.
        let log = serde_json::json!({ "address": address, "topics": topics, "data": hex::encode_prefixed(&data) });
        serde_json::from_value(log).map_err(|bad| bad.to_string())
    };
    let logs = logs.iter().enumerate().map(|(at, log)| named(&format!("logs[{at}]"), read(log)));
    Ok(el1write::intents(&logs.collect::<Result<Vec<_>, _>>().map_err(refuse)?).to_js())
}

/// The client id of an order placed without one.
#[wasm_bindgen(js_name = cloidFor)]
pub fn cloid_for(intent: JsValue) -> Result<JsValue, JsError> {
    Ok(el1write::cloid_for(given("intent", &intent)?).to_js())
}

/// The client id of a batch's order placed without one.
#[wasm_bindgen(js_name = batchCloid)]
pub fn batch_cloid(intent: JsValue, index: JsValue) -> Result<JsValue, JsError> {
    Ok(el1write::batch_cloid(given("intent", &intent)?, given("index", &index)?).to_js())
}

/// A fill report from the bytes a callback carries.
#[wasm_bindgen(js_name = fillReport)]
pub fn fill_report(bytes: JsValue) -> Result<JsValue, JsError> {
    let report = FillReport::decode(&given::<Vec<u8>>("bytes", &bytes)?);
    report.map(|report| report.to_js()).ok_or_else(|| JsError::new("a fill report is 120 bytes"))
}

/// What a lane or the registry refused a call with, from the revert's data.
#[wasm_bindgen(js_name = laneError)]
pub fn lane_error(data: JsValue) -> JsValue {
    let error = Vec::from_js(&data).ok().and_then(|data| LaneError::decode(&data));
    error.map(|error| object! { "name": error.name(), "signature": error.signature }).to_js()
}

/// The shard of a HyperCore account.
#[wasm_bindgen]
pub fn shard(core_account: JsValue) -> Result<JsValue, JsError> {
    let account = given("coreAccount", &core_account)?;
    Ok(el1write::agent::shard(account).to_js())
}

/// A digest and a signature that recover to the agent's address. viem has the curve for it.
#[wasm_bindgen(js_name = agentRecovery)]
pub fn agent_recovery(emitter: JsValue, core_account: JsValue, r: JsValue) -> Result<JsValue, JsError> {
    let (emitter, account) = (given("emitter", &emitter)?, given("coreAccount", &core_account)?);
    let (digest, signature) = el1write::agent::agent_recovery(emitter, account, given("r", &r)?)
        .ok_or_else(|| JsError::new("no parent key for this account's shard"))?;
    Ok(object! { "digest": B256(digest), "signature": signature.to_vec() }.to_js())
}

/// An answer as an object with the digest its agent signed on `chain`.
fn signed(answer: &impl ToJs, digest: Option<[u8; 32]>) -> JsValue {
    let object = js_sys::Object::from(answer.to_js());
    set(&object, "digest", &digest.map(B256).to_js());
    object.into()
}

/// The answers a transaction to the dispatcher delivered to single actions.
#[wasm_bindgen]
pub fn dispatched(input: JsValue, chain: JsValue) -> Result<JsValue, JsError> {
    let (chain, answers) = (given("chainId", &chain)?, el1write::dispatched(&given::<Vec<u8>>("input", &input)?));
    Ok(answers.iter().map(|answer| signed(answer, Some(answer.digest(chain)))).collect::<Array>().into())
}

/// The answers it delivered to batches.
#[wasm_bindgen(js_name = dispatchedBatches)]
pub fn dispatched_batches(input: JsValue, chain: JsValue) -> Result<JsValue, JsError> {
    let (chain, answers) =
        (given("chainId", &chain)?, el1write::dispatched_batches(&given::<Vec<u8>>("input", &input)?));
    Ok(answers.iter().map(|answer| signed(answer, answer.digest(chain))).collect::<Array>().into())
}

/// The fill reports it delivered.
#[wasm_bindgen(js_name = dispatchedFills)]
pub fn dispatched_fills(input: JsValue, chain: JsValue) -> Result<JsValue, JsError> {
    let (chain, fills) = (given("chainId", &chain)?, el1write::dispatched_fills(&given::<Vec<u8>>("input", &input)?));
    Ok(fills.iter().map(|fill| signed(fill, Some(fill.digest(chain)))).collect::<Array>().into())
}

/// The fill report in the calldata of `receiver`'s `onFillVerdict`.
#[wasm_bindgen(js_name = fillAnswer)]
pub fn fill_answer(receiver: JsValue, calldata: JsValue, chain: JsValue) -> Result<JsValue, JsError> {
    let (receiver, chain) = (given("receiver", &receiver)?, given("chainId", &chain)?);
    let fill = FillAnswer::decode(receiver, &given::<Vec<u8>>("calldata", &calldata)?)?;
    Ok(signed(&fill, Some(fill.digest(chain))))
}

/// The answer in the calldata of `receiver`'s `onVerdict`.
#[wasm_bindgen]
pub fn answer(receiver: JsValue, calldata: JsValue, chain: JsValue) -> Result<JsValue, JsError> {
    let (receiver, chain) = (given("receiver", &receiver)?, given("chainId", &chain)?);
    let answer = Answer::decode(receiver, &given::<Vec<u8>>("calldata", &calldata)?)?;
    Ok(signed(&answer, Some(answer.digest(chain))))
}

/// The answer in the calldata of `receiver`'s `onBatchVerdict`.
#[wasm_bindgen(js_name = batchAnswer)]
pub fn batch_answer(receiver: JsValue, calldata: JsValue, chain: JsValue) -> Result<JsValue, JsError> {
    let (receiver, chain) = (given("receiver", &receiver)?, given("chainId", &chain)?);
    let answer = BatchAnswer::decode(receiver, &given::<Vec<u8>>("calldata", &calldata)?)?;
    Ok(signed(&answer, answer.digest(chain)))
}

/// A lane's address.
#[wasm_bindgen(js_name = laneAddress)]
pub fn lane_address(lane: JsValue) -> Result<JsValue, JsError> {
    Ok(given::<Lane>("lane", &lane)?.address().to_js())
}
