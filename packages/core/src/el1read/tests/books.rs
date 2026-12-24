//! Books against Elysium testnet's own answers, 2026-12-24, and cast's reading of them.

use crate::test_support::{by_cast, number, numbers, recorded};

use super::*;

#[test]
fn a_page_of_bids_reads_best_first() {
    let levels = recorded(&l2_book(4, Side::Bids, 0), "reads", "l2Book");
    let cast = by_cast("reads", "l2Book");
    let want: Vec<Vec<i128>> = cast[0].as_array().unwrap().iter().map(numbers).collect();
    let got: Vec<Vec<i128>> = levels.iter().map(|l| vec![l.px.into(), l.sz.into(), l.orders.into()]).collect();
    assert_eq!(got, want);
    assert_eq!(levels.len(), 20);
    assert!(levels.windows(2).all(|pair| pair[0].px > pair[1].px));
}

#[test]
fn a_page_past_the_end_is_empty() {
    assert_eq!(recorded(&l2_book(4, Side::Asks, 9_999), "reads", "l2Book past the end"), []);
}

#[test]
fn the_info_scales_prices_and_sizes() {
    let info = recorded(&l2_book_info(4), "reads", "l2BookInfo");
    let cast = by_cast("reads", "l2BookInfo");
    assert_eq!(u64::from(info.px_decimals), number(&cast[0]) as u64);
    assert_eq!((info.sz_decimals, info.bid_levels, info.ask_levels), (4, 282, 617));
    assert_eq!(info.price(154_170).unwrap().to_string(), "1541.7");
    assert_eq!(info.size(194_559).unwrap().to_string(), "19.4559");
}
