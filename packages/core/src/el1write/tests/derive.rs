//! The derivation against the agents three CoreAccounts of HyperEVM testnet approved, and against the
//! same code run locally with an emitter and an account that differ.

use crate::el1write::agent::{agent as known_agent, agent_on_chain, parent_key};
use crate::test_support::{address, recorded};

use super::*;

#[test]
fn it_gives_the_agents_hypercore_lists() {
    let first = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";
    let second = "0x2f15bca87b4657eea63b2cc1640e51d6a465206c";
    let known = [
        (first, 0x22ef, "0xf6856b2841dd14398c9618c625ab34dd3d1051e6", "agent 0x22ef"),
        (first, 0x7766, "0x52d9f04d89caa3edc0eed405886969aeaeb748e8", "agent 0x7766"),
        (second, 0x3d3f, "0x440c23c5d202ce898c5336ed0f161af1ff1d3256", "agent 0x3d3f"),
    ];
    for (account, r, want, name) in known {
        let account = address(account);
        assert_eq!(known_agent(account, account, r), Some(address(want)), "{name}");
        assert_eq!(recorded(&agent_on_chain(account, r), "accounts", name), address(want), "its own code");
    }
}

/// The CoreAccount code put into a local chain with account `0x11..11` and emitter `0x22..23`, which
/// tells their order apart. Its answers for agent number 5.
#[test]
fn the_emitter_comes_first_and_the_account_picks_the_shard() {
    let (emitter, account) =
        (address("0x2222222222222222222222222222222222222223"), address("0x1111111111111111111111111111111111111111"));
    let parent = parent_key(10).unwrap();
    assert_eq!(shard(account), 29, "the key is another shard's: the code takes any");
    let even = agent(&parent, emitter, account, 5);
    assert_eq!(even, Some(address("0x06cdd23c25b268a142754c2783143c24baaf2984")));
    let odd = agent(&ParentKey { odd: true, ..parent }, emitter, account, 5);
    assert_eq!(odd, Some(address("0xabfa505678f28679f118f3673738b12bbb5b3d68")));
    assert_ne!(agent(&parent, account, emitter, 5), even);
}

/// Half of all keys have an `x` above half the order, which recovery only takes mirrored. The curve's
/// base point is below it and its double above.
#[test]
fn both_halves_of_the_curve_recover() {
    let base = "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
    let double = "02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
    for (key, high) in [(base, false), (double, true)] {
        let parent = ParentKey::from_compressed(&crate::utils::hex::decode_array(key).unwrap()).unwrap();
        assert_eq!(parent.x[0] > 0x7f, high);
        // The parent's private key is known here (1 or 2), so the agent's is that plus the hash.
        let (emitter, account) = (Address::from_bytes([3; 20]), Address::from_bytes([4; 20]));
        let order = U256::from_be_bytes(ORDER);
        let tweak = U256::from_be_bytes(tweak(&parent, emitter, account, 1));
        let private = add_mod(tweak, U256::from(1 + u64::from(high)), order).unwrap();
        let secret = crate::utils::hex::encode_prefixed(&private.to_be_bytes());
        let signer = crate::account::LocalKey::from_hex(&secret).unwrap();
        assert_eq!(agent(&parent, emitter, account, 1), Some(crate::account::Signer::address(&signer)));
    }
}

#[test]
fn arithmetic_stays_below_the_order() {
    let order = U256::from_be_bytes(ORDER);
    let last = order.checked_sub(U256::from(1u64)).unwrap();
    assert_eq!(mul_mod(last, last, order), Some(U256::from(1u64)), "-1 squared");
    assert_eq!(mul_mod(last, U256::from(2u64), order), order.checked_sub(U256::from(2u64)));
    assert_eq!(
        (mul_mod(last, U256::ZERO, order), add_mod(last, U256::from(1u64), order)),
        (Some(U256::ZERO), Some(U256::ZERO))
    );
}

#[test]
fn what_is_not_a_point_has_no_agent() {
    let (emitter, account) = (Address::from_bytes([3; 20]), Address::from_bytes([4; 20]));
    for x in [[0; 32], [0xff; 32]] {
        assert_eq!(agent(&ParentKey { x, odd: false }, emitter, account, 1), None);
    }
    let mut five = [0; 32];
    five[31] = 5;
    assert_eq!(agent(&ParentKey { x: five, odd: false }, emitter, account, 1), None, "no point has x = 5");
}

/// Emitters on testnet in ten more shards, and who signed an answer to each, read on 2026-12-26.
#[test]
fn it_gives_who_signed_the_answers() {
    let signed: serde_json::Value = serde_json::from_str(include_str!("../../../vectors/el1_agents.json")).unwrap();
    let signed = signed.as_array().unwrap();
    assert_eq!(signed.len(), 10);
    for one in signed {
        let part = |name: &str| address(one[name].as_str().unwrap());
        let (emitter, account) = (part("emitter"), part("coreAccount"));
        let r = u32::try_from(one["r"].as_u64().unwrap()).unwrap();
        assert_eq!(u64::from(shard(account)), one["shard"].as_u64().unwrap());
        assert_eq!(known_agent(emitter, account, r), Some(part("agent")), "{one}");
        assert_ne!(known_agent(emitter, account, r + 1), Some(part("agent")));
    }
}

#[test]
fn every_shard_has_an_agent() {
    let emitter = Address::from_bytes([3; 20]);
    let mut agents = std::collections::HashMap::new();
    for seed in 0..=u16::MAX {
        let account = Address::from_bytes(keccak256(&seed.to_be_bytes())[..20].try_into().unwrap());
        agents.entry(shard(account)).or_insert_with(|| known_agent(emitter, account, 0).unwrap());
        if agents.len() == usize::from(crate::el1write::agent::SHARDS) {
            return;
        }
    }
    panic!("{} shards", agents.len());
}
