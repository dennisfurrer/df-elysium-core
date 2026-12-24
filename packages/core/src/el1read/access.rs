//! The access list a transaction needs to make HyperCore reads.

use std::collections::{BTreeMap, BTreeSet};

use df_hyperliquid_core::client::evm::tx::AccessItem;

use crate::B256;
use crate::client::rpc::CallRequest;
use crate::utils::Address;

use super::{HEIGHT, at, is_read_address};

/// The address under which an access list declares reads whose calldata is not one word.
pub const ACCESS: Address = at(0x0e, 0x16);

/// The access list that declares `calls`, the reads a transaction makes, itself or through the
/// contracts it calls: `access_list([&mark_px(3).call, &position(user, 3).call])`. Without it,
/// Elysium reverts the transaction with "undeclared precompile read". An `eth_call` needs none, nor
/// does [`height`](super::height) or [`status`](super::status).
///
/// A read is declared with its exact arguments. When they are only known on-chain, ask the node for
/// the list instead: [`Client::prepare_reading`](crate::Client::prepare_reading).
///
/// - Calldata of one word is a storage key of the read's own address.
/// - Any other is packed into storage keys of [`ACCESS`], each starting with the read's number and
///   the key's number. The first key goes on with the low byte of the read's address and the
///   calldata's length in two bytes; the rest of every key is calldata.
///
/// The format is what `eth_createAccessList` answers on testnet for reads of one and two words,
/// which is every read in this module. Calls to other addresses are left out. `None` when the reads
/// do not fit the format: more than 256 to pack, or calldata of several kilobytes.
#[must_use]
pub fn access_list<'a>(calls: impl IntoIterator<Item = &'a CallRequest>) -> Option<Vec<AccessItem>> {
    let mut words: BTreeMap<[u8; 20], BTreeSet<[u8; 32]>> = BTreeMap::new();
    let mut packed: BTreeSet<(u8, &[u8])> = BTreeSet::new();
    for call in calls {
        let Some(to) = call.to.filter(|to| is_read_address(*to) && *to != HEIGHT) else { continue };
        match <[u8; 32]>::try_from(call.data.as_slice()) {
            Ok(word) => {
                words.entry(*to.bytes()).or_default().insert(word);
            }
            Err(_) => {
                packed.insert((to.bytes()[19], &call.data));
            }
        }
    }
    let mut list: Vec<AccessItem> = words
        .into_iter()
        .map(|(address, keys)| AccessItem {
            address: Address::from_bytes(address),
            storage_keys: keys.into_iter().map(B256).collect(),
        })
        .collect();
    let mut keys = Vec::new();
    for (index, (low, data)) in packed.into_iter().enumerate() {
        pack(u8::try_from(index).ok()?, low, data, &mut keys)?;
    }
    if !keys.is_empty() {
        list.push(AccessItem { address: ACCESS, storage_keys: keys });
    }
    Some(list)
}

/// One read's keys: its low address byte, its calldata's length and the calldata, 30 bytes a key.
fn pack(index: u8, low: u8, data: &[u8], keys: &mut Vec<B256>) -> Option<()> {
    let mut body = vec![low];
    body.extend_from_slice(&u16::try_from(data.len()).ok()?.to_be_bytes());
    body.extend_from_slice(data);
    for (part, bytes) in body.chunks(30).enumerate() {
        let mut key = [0u8; 32];
        key[0] = index;
        key[1] = u8::try_from(part).ok()?;
        key[2..2 + bytes.len()].copy_from_slice(bytes);
        keys.push(B256(key));
    }
    Some(())
}

#[cfg(test)]
#[path = "tests/access.rs"]
mod tests;
