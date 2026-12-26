//! The address of the agent that signs for an emitter: what the HyperCore account has to approve.
//!
//! [`agent()`] works it out for every account on testnet, before anything is sent. Approve that address
//! and no other. The signer of an answer ([`Answer::signer`](super::Answer::signer)) should be the same
//! one, but does not show it alone: anyone can call a contract's `onVerdict` with an answer they signed.
//!
//! - A HyperCore account belongs to one of [`SHARDS`] shards, by its address ([`shard`]). The emitter
//!   plays no part in that.
//! - Each shard has a parent key of the service ([`parent_key`]), which Kinetiq publishes in
//!   `config/shards/testnet-99801.json` of <https://github.com/kinetiq-research/elysium-lib>.
//! - The agent's public key is the parent's plus a hash of the shard, the emitter, the account and the
//!   agent's number ([`agent()`]). Only the service holds the private key.
//!
//! The derivation is `AgentDerivation.sol` of the same library. The keys are testnet's for epoch 0: a
//! [`Link`](super::Link) with another epoch needs other keys, with [`agent_from`]. On 2026-12-26 the
//! result was the signer of answers to 29 emitters on testnet, in 12 of the shards.

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::client::read::Fields;
use crate::client::rpc::CallRequest;
use crate::client::{Method, Read};
use crate::utils::{Address, hex, keccak256};
use crate::{B256, U256};

/// How many shards there are.
pub const SHARDS: u16 = 32;

/// The parent key of each shard, compressed, for testnet's epoch 0, in order. From Kinetiq's
/// `config/shards/testnet-99801.json`, read on 2026-12-26.
const PARENT_KEYS: &[(u16, &str)] = &[
    (0, "0213ab7821763e55152be2ed5a3f39810e390531e3f6b62b6a761850215eb15be9"),
    (1, "028ab39566b1a003c5b8274389eac524465fd4d9cc1cd8efaafde41a722f5d361e"),
    (2, "02626e6e1173bc30c9274dbf0ee4dcbb81f0b91521d8bc214e12c3f4a842ba0f87"),
    (3, "02a7231f1b36607fe832acbdaf948fa67256910bc41cec777bfd16f4273f5d2fae"),
    (4, "022b4b4ea632b64382bbcb20c53229ef04ccb4954641c5a154e0af95b6eb437f73"),
    (5, "038b0a9201cc40a1e1e252681c1a1a11602188b545af8cbf2da78f978df82f7963"),
    (6, "02531f1791f7a725b125ea68749132255212b8b9736bd30e0e7dd8c02ac507a258"),
    (7, "02df04b107ae113b0da50ad6086d0b200d611031ee5f715130e036ffb4bd46cc35"),
    (8, "030189b6ca7030534e570eb162076adac193d8be2b9287c78594518ecdce4232d8"),
    (9, "03597e6efb3149f5159b6852166cf96c4594e77afef6be86ab64be9d44b8bc359e"),
    (10, "02c87b493d3d3dbd8a12f5ba152411ea47fdc7739a477d5c4804820231da15a150"),
    (11, "0219e83ec08bf46f0b691e2d102ca66db2a294adbe2ac72434ad99c8342b7b1b0d"),
    (12, "022fd4d72c07261fce9a7446973f9d4cd46ff43b27602e520f7072d07ea8d05e7e"),
    (13, "02feda82662b87223b5a1f3d8631b792ff54c78371867e2c0cafb83547d3d00a2e"),
    (14, "0275ce1e56511cfbb523b0e1b13943fadc0e3a72221ed1a7187ded9fc14bd60376"),
    (15, "03c53cea3c87a4de26b16f743e3490ca6e9f807968caf8766cc9727184997a6b60"),
    (16, "0338e5ee1949c56635957b92aaac23a8abe106695058133a06d32aa96623e10f24"),
    (17, "03a262c59a3c26c6695cccbf6021f90dd3b6e1711e04e8b08c82f06662bd6f3326"),
    (18, "02fa76ab60684e71d1f7b89e15b952298a0c4a106c2e36763d8158150a1219249b"),
    (19, "035e0e437af0920a1e97774800d0a2f9928e3e0bd813d64c9b812b286c5128bbd1"),
    (20, "02dcba91cede3192031542162ad171e4f217fdd4703b95e8211b404e29d045a91f"),
    (21, "03845212e8e2580ebae38c1442c8ef9e6920655e578e23245335750eb89965d2a1"),
    (22, "02a6176ea005227782e1c76a0a5afb153c9edf9fd437466b408fbf73332bb05e7c"),
    (23, "02a11aebef1409f2370fb5e636faa6ca03005d3b8b52854c322c66508a4a52cb35"),
    (24, "03512eca191179894d8988363b393e10caeb3b2ffda3f752116e62277b4e3e11e0"),
    (25, "02292755a67348fe896b4e747ab3ef4cb3649d635b884a24c4705f21e683bc77ed"),
    (26, "0305d8dff259eb8bafc919d1f2dd81dd4b02f07ff25daf5cac0a03a3a758967d85"),
    (27, "02a146605f88aadae7b08b8c1f4680108a8663401de12b720e0e9f5dc5d50686f9"),
    (28, "0290c41aa9831927e624b30080557f168862e50898dda2d3d7e8854271ce3ac0c8"),
    (29, "03dc9961b127075a925db7c6e3b6bc8495cb473fa2205c9ded26b3ce30e9d4881e"),
    (30, "03336ffffbbf7058ad7022b7a2f3763a63e0612836c1f2937ab730556e76e41234"),
    (31, "03b1f74807a415571b7620ada99899f0ff4e21f86d40d301fcf72395aa017b2f7b"),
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

/// A shard's parent key on testnet, for epoch 0. `None` from [`SHARDS`] up.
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
/// testnet in epoch 0. `r` is the `highest_r` of the emitter's [`Link`](super::Link).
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

/// A digest and a signature that recover to what [`agent()`] gives, for use with a curve of your own:
/// this needs no `sign`. The signature is `r`, `s` and `v`.
#[must_use]
pub fn agent_recovery(emitter: Address, core_account: Address, r: u32) -> Option<([u8; 32], [u8; 65])> {
    super::derive::recovery(&parent_key(shard(core_account))?, emitter, core_account, r)
}

#[cfg(test)]
#[path = "tests/agent.rs"]
mod tests;
