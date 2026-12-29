use crate::el1read::{bbo, health, height, mark_px, mark_px_at, oracle_px, position2};
use crate::transfer::multicall::eth_balance;

use super::*;

const USER: Address = Address::from_bytes([7; 20]);

#[test]
fn the_same_reads_give_the_same_list_in_any_order() {
    let one = AccessPlan::new().read(&mark_px(3)).read(&position2(USER, 3)).read(&mark_px(135)).read(&bbo(3));
    let other = AccessPlan::new()
        .read(&bbo(3))
        .with(AccessPlan::new().read(&mark_px(135)).read(&mark_px(3)))
        .read(&position2(USER, 3))
        .read(&mark_px(3));
    assert_eq!(one, other);
    assert_eq!(one.list().unwrap(), other.list().unwrap());
    assert_eq!(one.len(), 4, "a read twice is there once");
    let keys: usize = one.list().unwrap().iter().map(|item| item.storage_keys.len()).sum();
    assert_eq!(one.intrinsic_gas().unwrap(), 3 * 2_400 + keys as u64 * 1_900);
}

#[test]
fn only_reads_that_need_it_are_declared() {
    let plan = AccessPlan::new().read(&height()).read(&health()).read(&eth_balance(USER));
    assert!(plan.is_empty());
    assert_eq!(plan.list(), Ok(Vec::new()));
    let declared: Vec<_> = AccessPlan::new().read(&mark_px_at(3, 9)).read(&mark_px(3)).declared().collect();
    assert_eq!(declared.iter().map(|one| one.tier).collect::<Vec<_>>(), [Tier::Fast, Tier::Heavy]);
    assert_eq!(declared[0].calldata, mark_px(3).call.data);
}

#[test]
fn too_much_for_a_transaction_is_refused() {
    let fast = |count: u32| (0..count).fold(AccessPlan::new(), |plan, perp| plan.read(&mark_px(perp)));
    assert!(fast(32).list().is_ok());
    assert_eq!(fast(33).list(), Err(TooMuch::Reads(33)));
    let heavy = (0..9).fold(AccessPlan::new(), |plan, perp| plan.read(&mark_px_at(perp, 1)));
    assert_eq!(heavy.list(), Err(TooMuch::HeavyReads(9)));
}

#[test]
fn a_nodes_list_shows_what_is_missing() {
    let node = AccessPlan::new().read(&mark_px(3)).read(&mark_px(4)).read(&oracle_px(3)).list().unwrap();
    let plan = AccessPlan::new().read(&mark_px(3));
    let missing = plan.missing_from(&node).unwrap();
    assert_eq!(missing, AccessPlan::new().read(&mark_px(4)).read(&oracle_px(3)).list().unwrap());
    assert!(plan.read(&mark_px(4)).read(&oracle_px(3)).missing_from(&node).unwrap().is_empty());
}
