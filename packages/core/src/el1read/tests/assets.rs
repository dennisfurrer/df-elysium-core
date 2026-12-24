//! The examples of Kinetiq's docs, and the edges of each range.

use super::*;

#[test]
fn a_perp_index_and_its_asset_id_go_both_ways() {
    for (perp, id) in [(0, 0), (3, 3), (9_999, 9_999), (10_001, 110_001), (99_899_999, 99_999_999)] {
        let asset = perp_asset(perp).unwrap();
        assert_eq!((asset.id(), perp_index(asset)), (id, Some(perp)));
    }
    assert_eq!(perp_asset(99_900_000), None, "it would be an outcome's id");
}

#[test]
fn spot_pairs_and_outcomes_have_no_perp_index() {
    let spot = Asset::spot(1).unwrap();
    assert_eq!((spot.id(), perp_index(spot)), (10_001, None));
    let outcome = Asset::outcome(7, OutcomeSide::No).unwrap();
    assert_eq!((outcome.id(), perp_index(outcome)), (100_000_071, None));
    assert_eq!(perp_index(Asset::from_id(100_005)), None, "no dex has this id");
}
