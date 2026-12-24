//! Funding against Elysium testnet's own answers, 2026-12-24: perp 3 is BTC, perp 0 SOL.

use crate::test_support::{by_cast, numbers, recorded};

use super::*;

#[test]
fn the_newest_payment_reads_with_its_sign() {
    let paid = recorded(&funding_rate(3), "reads", "fundingRate").unwrap();
    assert_eq!((paid.rate, paid.time_ms, paid.height), (125_000, 1_798_142_400_048, 826_705_615));
    assert_eq!(paid.hourly().unwrap().to_string(), "0.0000125", "0.00125% an hour");
    let paid = recorded(&funding_rate(0), "reads", "fundingRate negative").unwrap();
    assert_eq!((paid.rate, paid.hourly().unwrap().to_string()), (-1_644_051, "-0.0001644051".to_owned()));
}

#[test]
fn no_payment_in_the_week_is_none() {
    assert_eq!(funding_rate(3).decode(&[0; 96]).unwrap(), None);
}

#[test]
fn the_history_pages_by_number() {
    let info = recorded(&funding_info(3), "reads", "fundingInfo");
    assert_eq!((info.coin.as_str(), info.first, info.next, info.height), ("BTC", 0, 18, 826_750_080));
    let page = recorded(&funding_history(3, (info.next - 1) / 10), "reads", "fundingHistory");
    assert_eq!(page.len(), 8, "numbers 10 to 17");
    let cast = by_cast("reads", "fundingHistory");
    let want: Vec<Vec<i128>> = cast[0].as_array().unwrap().iter().map(numbers).collect();
    let got: Vec<Vec<i128>> = page.iter().map(|p| vec![p.rate.into(), p.time_ms.into(), p.height.into()]).collect();
    assert_eq!(got, want);
}

#[test]
fn the_anchor_gives_the_limits() {
    let anchor = recorded(&funding_anchor(), "reads", "fundingAnchor");
    assert_eq!((anchor.window_ms, anchor.max_items), (604_800_000, 168), "a week of hours");
}
