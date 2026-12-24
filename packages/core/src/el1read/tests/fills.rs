//! Fills against Elysium testnet's own answers, 2026-12-24, and cast's reading of them.

use crate::test_support::{address, by_cast, el1, number, numbers, recorded};
use crate::utils::hex;

use super::*;

const TRADER: &str = "0x8ff01cfe4989a4e6891c4b4cdab5ef2de0a8f6d0";
const TWAPS: &str = "0x13dc9920f99913149bc520e0ad1d0c2aaea76029";

#[test]
fn the_newest_page_of_fills_reads() {
    let info = recorded(&user_fills_info(address(TRADER)), "reads", "userFillsInfo");
    assert_eq!((info.first, info.next, info.twap_first, info.twap_next), (1_572, 2_072, 0, 0));
    assert_eq!(info.height, 826_750_062);

    let page = (info.next - 1) / ITEMS_PER_PAGE;
    let fills = recorded(&user_fills(address(TRADER), page), "reads", "userFills");
    assert_eq!(fills.len(), 2, "numbers 2070 and 2071");
    let sell = &fills[0];
    assert_eq!((sell.asset, sell.px, sell.sz, sell.is_buy), (0, 598_210, 35, false));
    assert_eq!((sell.dir.as_str(), sell.start_position, sell.fee), ("Open Short", -867, -209));
    assert_eq!((sell.crossed, sell.oid, sell.tid), (false, 67_757_756_317, 880_720_890_944_544));
    assert_eq!(sell.cloid, 325_936_400_474_309_116_107_976_853_545_897_793_910);
    assert_eq!((sell.builder, sell.liquidated_user), (Address::from_bytes([0; 20]), Address::from_bytes([0; 20])));
    let buy = &fills[1];
    assert_eq!((buy.dir.as_str(), buy.closed_pnl, buy.time_ms), ("Close Short", -15_420, 1_798_145_273_409));

    let cast = by_cast("reads", "userFills");
    for (fill, want) in fills.iter().zip(cast[0].as_array().unwrap()) {
        assert_eq!(hex::encode_prefixed(&fill.hash.0), want[8].as_str().unwrap());
        assert_eq!((number(&want[10 + 1]), number(&want[7])), (fill.fee.into(), fill.closed_pnl.into()));
    }
}

#[test]
fn twap_slices_have_their_own_numbers() {
    let info = recorded(&user_fills_info(address(TWAPS)), "reads", "userFillsInfo twap");
    assert_eq!((info.first, info.next, info.twap_next), (0, 86, 0));
    assert_eq!(recorded(&user_twap_slice_fills(address(TWAPS), 0), "reads", "userTwapSliceFills"), []);
}

#[test]
fn the_anchor_gives_the_limits() {
    let anchor = recorded(&fills_anchor(), "reads", "fillsAnchor");
    assert_eq!((anchor.window_ms, anchor.max_items), (86_400_000, 500), "a day and 500 fills");
    assert_eq!((anchor.height, anchor.since_ms), (826_750_080, 1_798_079_341_860));
    assert_eq!(hex::encode_prefixed(&anchor.digest.0), by_cast("reads", "fillsAnchor")[1].as_str().unwrap());
}

#[test]
fn an_answer_of_another_shape_is_refused() {
    let entry = el1("reads", "userFills");
    let answer = crate::test_support::bytes(&entry["answer"]);
    let read = user_fills(address(TRADER), 0);
    assert!(read.decode(&answer[..answer.len() - 32]).is_err());
    assert!(read.decode(&[]).is_err(), "mainnet, where there is no code");
    assert_eq!(numbers(&by_cast("reads", "userFillsInfo").into()).len(), 5);
}
