//! Two mined intents of Elysium testnet, 2026-12-24: an order that asked for a verdict, and its cancel.

use crate::U256;
use crate::test_support::{address, by_cast, el1_logs, text};

use super::*;

const EMITTER: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";

#[test]
fn an_order_s_intent_reads() {
    let logs = el1_logs(0);
    let placed = intents(&logs);
    assert_eq!(placed.len(), 1);
    let placed = &placed[0];
    assert_eq!((placed.lane, placed.account), (Some(Lane::Canonical), address(EMITTER)));
    assert_eq!(placed.link, Some(Link { epoch: 0, highest_r: 0x22ef, core_account: address(EMITTER) }));
    assert_eq!((placed.confirmations, placed.blocking), (1, false));
    assert_eq!((placed.origin, placed.nonce), (address("0x88fc30efa686b3eafd24362cc1a85dc8cb5fbc8c"), 891));
    assert_eq!(Some(placed.tx_hash), logs[2].transaction_hash);
    assert_eq!(placed.cloid(), 0xaf26_ad01_ad6c_fd79_7b4c_8297_a13e_1e09, "HyperCore testnet lists the order under it");
}

#[test]
fn the_logs_around_it_read_what_was_set_aside() {
    let logs = el1_logs(0);
    let reserved = CALLBACK_ESCROW_RESERVED.decode(&logs[1]).unwrap();
    let funded = CALLBACK_ESCROW_FUNDED.decode(&logs[0]).unwrap();
    assert_eq!((funded[0].as_address(), funded[2].as_u256()), (Some(address(EMITTER)), reserved[1].as_u256()));
    let asked = CALLBACK_REQUESTED.decode(&logs[3]).unwrap();
    assert_eq!((asked[1].as_address(), asked[2].as_u64()), (Some(address(EMITTER)), Some(200_000)));
    assert_eq!(asked[5].as_u256(), Some(U256::from(73_082_400_000_000u64)));
    assert_eq!(asked[5].as_u256(), reserved[1].as_u256(), "the verdict's cap is all it set aside");
}

#[test]
fn other_contracts_logs_are_not_intents() {
    let mut logs = el1_logs(0);
    logs[2].address = address(EMITTER);
    assert_eq!(intents(&logs), []);
    assert_eq!(intent(&logs[2]).unwrap().lane, None, "it reads, but no lane logged it");
    assert_eq!(intent(&logs[0]), Err(BadLog::NotThisEvent("Intent")));
}

#[test]
fn flags_hold_the_depth_and_the_order() {
    let mut log = el1_logs(0)[2].clone();
    log.data[63] = 0x80 | 64;
    let flagged = intent(&log).unwrap();
    assert_eq!((flagged.confirmations, flagged.blocking), (64, true));
}

#[test]
fn client_ids_are_the_upper_half_of_a_hash() {
    let id: B256 = "0xaf26ad01ad6cfd797b4c8297a13e1e09c4021c54cd9388c5cd06542a49cffa27".parse().unwrap();
    let lane = &by_cast("writes", "lane cloidFor(bytes32)")[0];
    assert_eq!(cloid_for(id), text(lane).parse().unwrap());
    assert_eq!(cloid_for(B256::default()), 1, "never zero, which means none");
    assert_ne!(batch_cloid(id, 0), batch_cloid(id, 1));
    let mut packed = id.0.to_vec();
    packed.extend_from_slice(&[0, 0, 0, 1]);
    let hash = keccak256(&packed);
    assert_eq!(batch_cloid(id, 1).to_be_bytes(), hash[..16]);
}
