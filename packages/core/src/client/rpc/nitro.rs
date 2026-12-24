//! The methods whose answers Nitro writes its own way, or that df-hyperliquid-core does not carry,
//! as [`Query`]s: receipts with their L1 gas, blocks with the outbox's send root and count,
//! transactions of Nitro's types, a block's receipts at once, and a send that answers with its
//! receipt. Every other method is df-hyperliquid-core's [`eth`](crate::client::rpc::eth).

use crate::client::Call;
use df_hyperliquid_core::client::evm::tx::AccessItem;

use crate::client::records::{Block, Receipt, Transaction};
use crate::client::rpc::query::{data, json, tag, word};
use crate::client::rpc::{BlockTag, Query};
use crate::utils::{Address, Json, hex, keccak256};
use crate::{B256, U256};

/// `eth_getTransactionReceipt`: `None` until it is in a block.
#[must_use]
pub fn receipt(hash: B256) -> Query<Option<Receipt>> {
    Query::new("eth_getTransactionReceipt", vec![word(hash)], json)
}

/// `eth_getTransactionByHash`: `None` for a hash the node does not know.
#[must_use]
pub fn transaction(hash: B256) -> Query<Option<Transaction>> {
    Query::new("eth_getTransactionByHash", vec![word(hash)], json)
}

/// `eth_getBlockByNumber`, with whole transactions when `full`.
#[must_use]
pub fn block(block: BlockTag, full: bool) -> Query<Option<Block>> {
    Query::new("eth_getBlockByNumber", vec![tag(block), Json::Bool(full)], json)
}

/// `eth_getBlockByHash`, with whole transactions when `full`.
#[must_use]
pub fn block_by_hash(hash: B256, full: bool) -> Query<Option<Block>> {
    Query::new("eth_getBlockByHash", vec![word(hash), Json::Bool(full)], json)
}

/// `eth_getBlockReceipts`: every receipt of one block, in order.
#[must_use]
pub fn block_receipts(block: BlockTag) -> Query<Option<Vec<Receipt>>> {
    Query::new("eth_getBlockReceipts", vec![tag(block)], json)
}

/// `eth_sendRawTransactionSync` (EIP-7966): the node holds the answer until the transaction is in
/// a block and answers with its receipt, or gives up after `timeout_ms` (its own default when
/// `None`), which Nitro takes as a JSON number, not a quantity. A give-up is a
/// [`crate::client::rpc::RpcError::Node`] whose data is the hash: the transaction may still land,
/// so look for its receipt before sending it again.
#[must_use]
pub fn send_raw_transaction_sync(raw: &[u8], timeout_ms: Option<u64>) -> Query<Receipt> {
    let mut params = vec![Json::String(hex::encode_prefixed(raw))];
    if let Some(timeout) = timeout_ms {
        params.push(Json::Number(timeout.to_string()));
    }
    Query::new("eth_sendRawTransactionSync", params, json)
}

/// `web3_clientVersion`: `nitro/...` on Elysium.
#[must_use]
pub fn client_version() -> Query<String> {
    Query::new("web3_clientVersion", Vec::new(), json)
}

/// `net_version`: the chain id in decimal.
#[must_use]
pub fn net_version() -> Query<String> {
    Query::new("net_version", Vec::new(), json)
}

/// One account's state changed for one `eth_call` only: its HYPE, and storage slots set while
/// the rest stay as they are (`stateDiff`). To simulate a token transfer before its approval is
/// sent, set the allowance's slot ([`mapping_slot`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateOverride {
    pub address: Address,
    /// Its balance, in wei; `None` leaves it.
    pub balance: Option<U256>,
    /// `(slot, value)` pairs.
    pub state_diff: Vec<(B256, B256)>,
}

/// The storage slot of `key` in a Solidity mapping at `slot`: `keccak256(key . slot)`, the key
/// padded to a word. A nested mapping's slot is the outer key's slot used as `slot` for the inner
/// key: `allowance[owner][spender]` is `mapping_slot(spender, mapping_slot(owner, slot))`.
#[must_use]
pub fn mapping_slot(key: Address, slot: B256) -> B256 {
    let mut both = [0u8; 64];
    both[..32].copy_from_slice(&B256::from_address(key).0);
    both[32..].copy_from_slice(&slot.0);
    B256(keccak256(&both))
}

/// `eth_call` of `call` from `from` with `overrides` applied for this call only (geth's third
/// parameter, which Nitro and HyperEVM's nodes take): what the call answers, or its revert.
#[must_use]
pub fn call_with_overrides(
    from: Option<Address>,
    call: &Call,
    block: BlockTag,
    overrides: &[StateOverride],
) -> Query<Vec<u8>> {
    let fields = transaction_fields(from, call);
    let accounts = overrides
        .iter()
        .map(|account| {
            let mut state = Vec::new();
            if let Some(balance) = account.balance {
                state.push(("balance".to_owned(), quantity(balance)));
            }
            if !account.state_diff.is_empty() {
                let slots =
                    account.state_diff.iter().map(|(slot, value)| (slot.to_hex(), Json::String(value.to_hex())));
                state.push(("stateDiff".to_owned(), Json::Object(slots.collect())));
            }
            (account.address.to_hex(), Json::Object(state))
        })
        .collect();
    Query::new("eth_call", vec![Json::Object(fields), tag(block), Json::Object(accounts)], data)
}

/// `call` as sent by `from`, as the fields of a transaction object.
fn transaction_fields(from: Option<Address>, call: &Call) -> Vec<(String, Json)> {
    let mut fields = Vec::new();
    if let Some(from) = from {
        fields.push(("from".to_owned(), Json::String(from.to_hex())));
    }
    if let Some(to) = call.to {
        fields.push(("to".to_owned(), Json::String(to.to_hex())));
    }
    if !call.value.is_zero() {
        fields.push(("value".to_owned(), quantity(call.value)));
    }
    fields.push(("data".to_owned(), Json::String(hex::encode_prefixed(&call.data))));
    fields
}

/// What `eth_createAccessList` answers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct AccessList {
    pub access_list: Vec<AccessItem>,
    /// Why the call failed with this list, if it did.
    #[serde(default)]
    pub error: Option<String>,
}

/// `eth_createAccessList`: the contracts and storage slots `call` touches when `from` sends it with
/// `gas`. On Elysium it includes the EL1Read reads the call makes, which a transaction must declare
/// ([`crate::el1read::access_list`]). `from` must hold enough HYPE for `gas`.
#[must_use]
pub fn create_access_list(from: Address, call: &Call, gas: u64, block: BlockTag) -> Query<AccessList> {
    let mut fields = transaction_fields(Some(from), call);
    fields.push(("gas".to_owned(), quantity(U256::from(gas))));
    Query::new("eth_createAccessList", vec![Json::Object(fields), tag(block)], json)
}

/// `eth_estimateGas` of `call` sent by `from` with `access_list`.
#[must_use]
pub fn estimate_gas_with(from: Address, call: &Call, access_list: &[AccessItem]) -> Query<U256> {
    let mut fields = transaction_fields(Some(from), call);
    let items = access_list.iter().map(|item| {
        let keys = item.storage_keys.iter().map(|key| Json::String(key.to_hex())).collect();
        Json::Object(vec![
            ("address".to_owned(), Json::String(item.address.to_hex())),
            ("storageKeys".to_owned(), Json::Array(keys)),
        ])
    });
    fields.push(("accessList".to_owned(), Json::Array(items.collect())));
    Query::new("eth_estimateGas", vec![Json::Object(fields)], json)
}

/// A JSON-RPC quantity: `0x` and the hex digits without leading zeros, `0x0` for zero.
fn quantity(value: U256) -> Json {
    let digits = hex::encode(&value.to_be_trimmed());
    let digits = digits.trim_start_matches('0');
    Json::String(format!("0x{}", if digits.is_empty() { "0" } else { digits }))
}
