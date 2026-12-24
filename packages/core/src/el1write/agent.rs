//! The address of the agent that signs for an emitter: what the HyperCore account has to approve.
//!
//! **The way that works for every account** is to ask: a contract's intent that requests a verdict is
//! answered even before the account approved anything, and the agent signs the answer. On testnet it
//! came within 2 to 10 s, and [`Answer::signer`](super::Answer::signer) is the address. A plain
//! wallet's intent is taken too, but no answer to one was seen.
//!
//! The rest of this module works it out ahead, for the accounts whose shard has a public parent key.
//!
//! **Observed, not published.** Kinetiq's docs say the address is derived from the network's keys, the
//! chain, the emitter, the linked account and the agent's number, and that a CoreAccount works it out
//! itself. This is how the CoreAccount code on HyperEVM testnet does it
//! (`0xE2D3138f9fe9Ac023F9037ec5BAf5476597a7F85`, read on 2026-12-24). It gives the agents HyperCore
//! testnet lists for the accounts that had one. It may change without notice: compare it with
//! [`agent_on_chain`] where there is a CoreAccount, and with the account's agents on HyperCore after
//! approving.
//!
//! - A HyperCore account belongs to one of [`SHARDS`] shards, by its address ([`shard`]). The emitter
//!   plays no part in that.
//! - Each shard has a parent key of the service ([`parent_key`]). Only two of the 32 are public. The
//!   others cannot be worked out from signatures, since the hash contains the parent key itself.
//! - The agent's public key is the parent's plus a hash of the shard, the emitter, the account and the
//!   agent's number ([`agent()`]). Only the service holds the private key.

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::client::read::Fields;
use crate::client::rpc::CallRequest;
use crate::client::{Method, Read};
use crate::utils::{Address, hex, keccak256};
use crate::{B256, U256};

/// How many shards there are.
pub const SHARDS: u16 = 32;

/// The parent key of each shard whose key is public, compressed, for testnet's epoch 0. To add one, add
/// its row, by shard.
///
/// Read from [`account_state`] of accounts on HyperEVM testnet: shard 7 from
/// `0x2f15bca87b4657eea63b2cc1640e51d6a465206c`, 10 from
/// `0x33d185c9389587bd23a44d13e1f58270a4fff8f1`.
const PARENT_KEYS: &[(u16, &str)] = &[
    (7, "02df04b107ae113b0da50ad6086d0b200d611031ee5f715130e036ffb4bd46cc35"),
    (10, "02c87b493d3d3dbd8a12f5ba152411ea47fdc7739a477d5c4804820231da15a150"),
];

/// What the shard's hash starts with.
const SHARD_TAG: [u8; 32] = [
    0x85, 0x41, 0xd6, 0x55, 0x95, 0xc1, 0x86, 0xc9, 0x32, 0xc5, 0xdd, 0x78, 0xae, 0x36, 0x03, 0x95, 0xaa, 0xcd, 0x53,
    0x74, 0x2a, 0x68, 0xcb, 0x17, 0xf8, 0xb6, 0x83, 0x2a, 0xf0, 0xc7, 0x0a, 0xd0,
];

/// The shard of a HyperCore account.
#[must_use]
pub fn shard(core_account: Address) -> u16 {
    let mut input = [0u8; 52];
    input[..32].copy_from_slice(&SHARD_TAG);
    input[32..].copy_from_slice(core_account.bytes());
    let hash = keccak256(&input);
    u16::from_be_bytes([hash[0], hash[1]]) % SHARDS
}

/// A public key of the service, from which the agents of one shard are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParentKey {
    pub x: [u8; 32],
    /// Whether the point's `y` is odd.
    pub odd: bool,
}

impl ParentKey {
    /// From a compressed public key: `02` or `03`, then `x`.
    #[must_use]
    pub fn from_compressed(key: &[u8; 33]) -> Option<ParentKey> {
        let (tag, x) = key.split_first()?;
        let odd = match tag {
            2 => false,
            3 => true,
            _ => return None,
        };
        Some(ParentKey { x: x.try_into().ok()?, odd })
    }

    #[must_use]
    pub fn to_compressed(&self) -> [u8; 33] {
        let mut key = [2 + u8::from(self.odd); 33];
        key[1..].copy_from_slice(&self.x);
        key
    }
}

/// A shard's parent key on testnet, `None` when it is not known. [`account_state`] of any CoreAccount
/// of the shard has it.
#[must_use]
pub fn parent_key(shard: u16) -> Option<ParentKey> {
    let (_, key) = PARENT_KEYS.iter().find(|(known, _)| *known == shard)?;
    ParentKey::from_compressed(&hex::decode_array(key).ok()?)
}

/// `accountState()` of a CoreAccount, by position: the names are this crate's, from changing one stored
/// value at a time and seeing which answer moved.
pub const ACCOUNT_STATE: Method = Method::new(
    "accountState()",
    "address emitter, bool flag, uint32 epoch, uint256 shard, bytes32 parentX, bool parentOdd, uint8 model, \
     uint32 highestR, uint256 nextName, address lastAgent, uint32 lastAgentEpoch",
);

/// A CoreAccount: a contract on HyperEVM that owns a HyperCore account and approves its agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct AccountState {
    /// The contract on Elysium it trades for.
    pub emitter: Address,
    /// Which generation of the service's keys. `0` on testnet.
    pub epoch: u32,
    /// Its shard, the one [`shard`] gives for its own address.
    pub shard: u16,
    /// Its shard's parent key, as its owner set it. One account on testnet has the curve's base point
    /// here, which is no key of the service.
    pub parent: ParentKey,
    /// The last byte of the hash an agent is made with. `0` on testnet.
    pub model: u8,
    /// The highest agent number used.
    pub highest_r: u32,
    /// The agent approved last; zero before the first.
    pub last_agent: Address,
}

/// The state of the CoreAccount at `core_account`. Send it to HyperEVM, with
/// [`Client::parent`](crate::Client::parent), not to Elysium.
#[must_use]
pub fn account_state(core_account: Address) -> Read<AccountState> {
    Read::new(core_account, &ACCOUNT_STATE, &[], |answer| {
        let tokens = ACCOUNT_STATE.answer(answer)?;
        let mut fields = Fields::of("accountState", &tokens);
        let (emitter, _flag, epoch) = (fields.address()?, fields.bool()?, fields.u32()?);
        let shard = fields.u16()?;
        let parent = ParentKey { x: fields.word()?.0, odd: fields.bool()? };
        let (model, highest_r, _next_name) = (fields.u8()?, fields.u32()?, fields.uint()?);
        Ok(AccountState { emitter, epoch, shard, parent, model, highest_r, last_agent: fields.address()? })
    })
}

/// The function of a CoreAccount that answers an agent's address, whose name is not known.
const AGENT_OF: [u8; 4] = [0xd3, 0xd0, 0x3b, 0x33];

/// The agent numbered `r` of the CoreAccount at `core_account`, as its own code works it out. Send it
/// to HyperEVM, as [`account_state`].
#[must_use]
pub fn agent_on_chain(core_account: Address, r: u32) -> Read<Address> {
    let mut data = AGENT_OF.to_vec();
    data.extend_from_slice(&U256::from(r).to_be_bytes());
    Read::raw(CallRequest::to(core_account, data), |answer| {
        let word: [u8; 32] = answer.try_into().map_err(|_| AbiError::Short(answer.len()))?;
        B256(word).to_address().ok_or_else(|| AbiError::Type("agent: not an address".to_owned()))
    })
}

/// The agent's address for `emitter` trading for `core_account` with agent number `r`, on Elysium
/// testnet. `None` when the parent key of the account's shard is not known: ask instead, as the
/// module's docs say.
#[cfg(feature = "sign")]
#[must_use]
pub fn agent(emitter: Address, core_account: Address, r: u32) -> Option<Address> {
    agent_from(&parent_key(shard(core_account))?, emitter, core_account, r)
}

/// The same from a parent key read elsewhere, such as [`AccountState::parent`]. `None` when it is not a
/// point of the curve. A key of another shard gives an address nobody signs with.
#[cfg(feature = "sign")]
#[must_use]
pub fn agent_from(parent: &ParentKey, emitter: Address, core_account: Address, r: u32) -> Option<Address> {
    super::derive::agent(parent, emitter, core_account, r)
}

#[cfg(test)]
#[path = "tests/agent.rs"]
mod tests;
