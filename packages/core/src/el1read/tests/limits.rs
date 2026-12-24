//! What a transaction can declare, against the limits in Kinetiq's docs.

use crate::client::Read;
use crate::el1read::{
    ACCESS, bbo, core_block, delegations, fills_anchor, height, l2_book_info, mark_px, order_by_cloid, status,
    token_supply, user_order_statuses,
};

use super::*;

const USER: Address = Address::from_bytes([7; 20]);

fn check<T>(reads: &[Read<T>]) -> Result<(), TooMuch> {
    check_reads(reads.iter().map(|read| &read.call))
}

#[test]
fn reads_are_counted_by_tier() {
    let of = |call: &CallRequest| tier(call.to.unwrap());
    assert_eq!(of(&height().call), Some(Tier::Free));
    assert_eq!([of(&mark_px(0).call), of(&bbo(0).call)], [Some(Tier::Fast); 2]);
    assert_eq!([of(&delegations(USER).call), of(&token_supply(0).call)], [Some(Tier::Heavy); 2]);
    assert_eq!([of(&l2_book_info(0).call), of(&fills_anchor().call)], [Some(Tier::Heavy); 2]);
    assert_eq!([of(&status().call), of(&core_block(0).call)], [None; 2], "0xe15 needs no declaration");
    assert_eq!(tier(super::super::at(0x08, 0x15)), None, "no read there");
}

#[test]
fn thirty_two_reads_pass_and_one_more_does_not() {
    let mut reads: Vec<_> = (0..32).map(mark_px).collect();
    assert_eq!(check(&reads), Ok(()));
    reads.push(mark_px(31));
    assert_eq!(check(&reads), Ok(()), "the same read twice counts once");
    reads.push(mark_px(32));
    assert_eq!(check(&reads), Err(TooMuch::Reads(33)));
}

#[test]
fn eight_heavy_reads_pass_and_one_more_does_not() {
    let mut reads: Vec<_> = (0..8).map(l2_book_info).collect();
    assert_eq!(check(&reads), Ok(()));
    reads.push(l2_book_info(8));
    assert_eq!(check(&reads), Err(TooMuch::HeavyReads(9)));
}

#[test]
fn long_calldata_is_refused() {
    let mut read = mark_px(0);
    read.call.data = vec![0; MAX_CALLDATA + 1];
    assert_eq!(check(&[read]), Err(TooMuch::Calldata { address: mark_px(0).call.to.unwrap(), length: 1_025 }));
}

/// Kinetiq's docs work this one out: `0x8fb`, 96 bytes, keys of 27, 30, 30 and 9 bytes.
#[test]
fn a_read_of_three_words_takes_four_keys() {
    let list = access_list([&order_by_cloid(USER, 3, 5).call]).unwrap();
    assert_eq!((list.len(), list[0].address), (1, ACCESS));
    let keys = &list[0].storage_keys;
    assert_eq!(keys.len(), 4);
    assert_eq!(keys[0].0[..5], [0x00, 0x00, 0xfb, 0x00, 0x60]);
    assert_eq!([keys[1].0[1], keys[2].0[1], keys[3].0[1]], [1, 2, 3]);
    assert_eq!(keys[3].0[11..], [0; 21], "the last key ends with 21 zero bytes");
    assert_eq!(keys[3].0[10], 5, "the cloid's last byte");
}

#[test]
fn a_read_without_calldata_still_takes_a_key() {
    let list = access_list([&fills_anchor().call, &user_order_statuses(USER, 1).call]).unwrap();
    let keys = &list[0].storage_keys;
    assert_eq!(keys[0].0[..5], [0, 0, 0xf5, 0, 0], "0x8f5 sorts before 0x8f6");
    assert_eq!((keys.len(), keys[1].0[0], keys[1].0[2]), (1 + 3, 1, 0xf6));
}
