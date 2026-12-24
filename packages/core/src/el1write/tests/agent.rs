//! Accounts on HyperEVM testnet, 2026-12-24, and the agents their own code answers.

use crate::test_support::{address, recorded};

use super::*;

/// Two accounts whose emitter has the same address, and the shard each is in.
const FIRST: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";
const SECOND: &str = "0x2f15bca87b4657eea63b2cc1640e51d6a465206c";

#[test]
fn the_shard_is_by_the_hypercore_account() {
    assert_eq!((shard(address(FIRST)), shard(address(SECOND))), (10, 7));
    assert_eq!(shard(address("0x2ee4d080da56050748177e3167d669774e651ff8")), 28);
}

#[test]
fn an_account_s_state_reads_its_shard_and_key() {
    let first = recorded(&account_state(address(FIRST)), "accounts", &format!("accountState {FIRST}"));
    assert_eq!((first.emitter, first.shard, first.epoch, first.model), (address(FIRST), 10, 0, 0));
    assert_eq!((first.highest_r, first.last_agent), (0x7766, address("0x52d9f04d89caa3edc0eed405886969aeaeb748e8")));
    let second = recorded(&account_state(address(SECOND)), "accounts", &format!("accountState {SECOND}"));
    assert_eq!((second.shard, second.highest_r), (7, 0x3d3f));
    for state in [first, second] {
        assert_eq!(parent_key(state.shard), Some(state.parent), "the table has what the account has");
    }
}

#[test]
fn the_account_s_own_code_names_its_agent() {
    for (number, name) in [(0x22ef, "agent 0x22ef"), (0x7766, "agent 0x7766")] {
        let agent = recorded(&agent_on_chain(address(FIRST), number), "accounts", name);
        assert_ne!(agent, Address::from_bytes([0; 20]));
    }
    assert!(agent_on_chain(address(FIRST), 0).decode(&[]).is_err(), "no such contract");
    assert!(agent_on_chain(address(FIRST), 0).decode(&[1; 32]).is_err(), "not an address");
}

/// What adding a row has to keep true.
#[test]
fn the_table_of_parent_keys_is_in_order_and_reads() {
    assert!(PARENT_KEYS.windows(2).all(|pair| pair[0].0 < pair[1].0), "sorted, no shard twice");
    for (shard, text) in PARENT_KEYS {
        let key = parent_key(*shard).unwrap_or_else(|| panic!("shard {shard}: not a compressed key"));
        assert!(*shard < SHARDS);
        assert_eq!(hex::encode(&key.to_compressed()), *text);
    }
    assert_eq!(parent_key(SHARDS), None);
    assert_eq!(ParentKey::from_compressed(&[4; 33]), None);
}
