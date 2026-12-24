//! Reverts as Elysium testnet gave them, 2026-12-24.

use crate::test_support::{bytes, el1};
use crate::utils::hex;

use super::*;

fn reverted(name: &str) -> Vec<u8> {
    let entry = el1("reads", name);
    assert_eq!(entry["reverted"], true);
    bytes(&entry["answer"])
}

#[test]
fn recorded_reverts_read_their_reason() {
    assert_eq!(Refusal::decode(&reverted("coreBlock too far")), Some(Refusal::NotAvailable { at: 36_000 }));
    let late = Refusal::decode(&reverted("requireLive refused"));
    assert_eq!(late, Some(Refusal::NotLive { status: Condition::Live, age_ms: 273 }), "live, but older than 1 ms");
}

#[test]
fn the_others_read_by_their_selectors() {
    let unavailable = hex::decode(&format!("0xf879cf5f{:064x}", 2)).unwrap();
    assert_eq!(Refusal::decode(&unavailable), Some(Refusal::Unavailable { reason: 2 }));
    for (signature, want) in [("EL1ReadNoValue()", Refusal::NoValue), ("NotPinned()", Refusal::NotPinned)] {
        assert_eq!(Refusal::decode(&keccak256(signature.as_bytes())[..4]), Some(want));
    }
}

#[test]
fn anything_else_is_not_a_refusal() {
    assert_eq!(Refusal::decode(&[]), None, "an input HyperCore refused");
    assert_eq!(Refusal::decode(&[1, 2, 3, 4]), None);
    let mut long = reverted("coreBlock too far");
    long.push(0);
    assert_eq!(Refusal::decode(&long), None);
    long.truncate(36);
    long[4] = 1;
    assert_eq!(Refusal::decode(&long), None, "more than 64 bits");
}
