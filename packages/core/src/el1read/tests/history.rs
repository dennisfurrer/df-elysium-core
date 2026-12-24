//! Earlier prices against Elysium testnet's own answers, 2026-12-24: HyperCore heights 826750026 to
//! 826750029.

use crate::test_support::{by_cast, numbers, recorded};

use super::*;

const HEAD: u64 = 826_750_029;

#[test]
fn a_range_has_one_price_per_height() {
    let points = recorded(&price_range(PriceKind::Oracle, 3, HEAD - 3, HEAD), "reads", "priceRange");
    let cast = by_cast("reads", "priceRange");
    let want: Vec<Vec<i128>> = cast[0].as_array().unwrap().iter().map(numbers).collect();
    let got: Vec<Vec<i128>> = points.iter().map(|p| vec![p.value.into(), p.height.into(), p.time_ms.into()]).collect();
    assert_eq!(got, want);
    assert_eq!((points.len(), points[3].height), (4, HEAD), "both ends are included");
}

#[test]
fn a_range_of_quotes_has_both_sides() {
    let points = recorded(&bbo_range(3, HEAD - 3, HEAD), "reads", "bboRange");
    assert_eq!(points.len(), 4);
    let first = points[0];
    assert_eq!((first.bid, first.ask, first.height, first.time_ms), (483_770, 483_880, HEAD - 3, 1_798_145_276_882));
}

#[test]
fn the_dispatcher_answers_a_read_at_an_earlier_height() {
    assert_eq!(recorded(&mark_px_at(3, HEAD - 3), "reads", "at markPx"), 483_770);
    let quote = recorded(&bbo_at(3, HEAD - 3), "reads", "at bbo");
    assert_eq!((quote.bid, quote.ask), (483_770, 483_880), "what bboRange has for that height");
}

#[test]
fn each_price_goes_to_its_own_read() {
    let target = |read: Read<u64>| read.call.data[4 + 31];
    assert_eq!([target(mark_px_at(0, 1)), target(oracle_px_at(0, 1)), target(spot_px_at(0, 1))], [0x06, 0x07, 0x08]);
    assert_eq!(oracle_px_at(3, 9).call.data[..4], [0x57, 0xc0, 0xb1, 0x74]);
    assert_eq!([PriceKind::Mark, PriceKind::Oracle, PriceKind::Spot].map(PriceKind::code), [0, 1, 2]);
}
