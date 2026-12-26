//! The arithmetic of [`agent_recovery`](super::agent::agent_recovery) and `agent_from`.

use crate::U256;
#[cfg(feature = "sign")]
use crate::account::{Signature, recover};
use crate::client::TESTNET_CHAIN_ID;
use crate::utils::{Address, keccak256};

use super::agent::{ParentKey, shard};

/// What the agent's hash starts with.
const TAG: [u8; 32] = [
    0xa8, 0x37, 0x72, 0x73, 0x93, 0xfa, 0x5a, 0xa4, 0xd2, 0x2d, 0x0b, 0xe6, 0x96, 0xa7, 0xd8, 0xc2, 0xf5, 0x98, 0x84,
    0xdd, 0x31, 0x7f, 0xaa, 0x26, 0x06, 0x3e, 0xd2, 0x9a, 0xef, 0xda, 0xb5, 0xdb,
];
/// The hash's last byte on testnet.
const MODEL: u8 = 0;
/// The order of secp256k1.
const ORDER: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xba, 0xae, 0xdc,
    0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c, 0xd0, 0x36, 0x41, 0x41,
];

/// The hash that is added to the parent key: the tag, the parent key compressed, the chain, the
/// shard, the emitter, the account, the agent's number and the model, packed.
pub(super) fn tweak(parent: &ParentKey, emitter: Address, core_account: Address, r: u32) -> [u8; 32] {
    let mut input = Vec::with_capacity(144);
    input.extend_from_slice(&TAG);
    input.extend_from_slice(&parent.to_compressed());
    input.extend_from_slice(&U256::from_u64(TESTNET_CHAIN_ID).to_be_bytes());
    input.extend_from_slice(&shard(core_account).to_be_bytes());
    input.extend_from_slice(emitter.bytes());
    input.extend_from_slice(core_account.bytes());
    input.extend_from_slice(&r.to_be_bytes());
    input.push(MODEL);
    keccak256(&input)
}

/// The address of `parent + tweak * G`.
#[cfg(feature = "sign")]
pub(super) fn agent(parent: &ParentKey, emitter: Address, core_account: Address, r: u32) -> Option<Address> {
    let (digest, signature) = recovery(parent, emitter, core_account, r)?;
    let ([x, s], [.., v]) = (signature.as_chunks::<32>().0, signature) else { return None };
    recover(&digest, &Signature::from_parts(*x, *s, v)).ok()
}

/// A digest and a signature made up so that `parent + tweak * G` recovers from them: with `r` and `s`
/// both the parent's `x`, and `-tweak * x` signed, the key that recovers is that sum. The CoreAccount
/// does the same with the EVM's `ecrecover`.
pub(super) fn recovery(
    parent: &ParentKey,
    emitter: Address,
    core_account: Address,
    r: u32,
) -> Option<([u8; 32], [u8; 65])> {
    let order = U256::from_be_bytes(ORDER);
    let x = U256::from_be_bytes(parent.x);
    if x.is_zero() || x >= order {
        return None;
    }
    let tweak = U256::from_be_bytes(tweak(parent, emitter, core_account, r));
    let tweak = tweak.checked_sub(order).unwrap_or(tweak);
    let product = mul_mod(tweak, x, order)?;
    let digest = if product.is_zero() { product } else { order.checked_sub(product)? };
    // Recovery takes only the lower of `s` and `-s`; the other one flips the parity.
    let mirrored = order.checked_sub(x)?;
    let (s, odd) = if mirrored < x { (mirrored, !parent.odd) } else { (x, parent.odd) };
    let mut signature = [27 + u8::from(odd); 65];
    signature[..32].copy_from_slice(&parent.x);
    signature[32..64].copy_from_slice(&s.to_be_bytes());
    Some((digest.to_be_bytes(), signature))
}

/// `a * b mod order`, for `a` and `b` below `order`: double and add.
fn mul_mod(a: U256, b: U256, order: U256) -> Option<U256> {
    b.to_be_bytes().into_iter().flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 == 1)).try_fold(
        U256::ZERO,
        |sum, set| {
            let doubled = add_mod(sum, sum, order)?;
            if set { add_mod(doubled, a, order) } else { Some(doubled) }
        },
    )
}

/// `a + b mod order` without passing 256 bits.
fn add_mod(a: U256, b: U256, order: U256) -> Option<U256> {
    let room = order.checked_sub(b)?;
    if a >= room { a.checked_sub(room) } else { a.checked_add(b) }
}

#[cfg(test)]
#[path = "tests/derive.rs"]
mod tests;
