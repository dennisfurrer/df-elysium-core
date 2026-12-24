//! Order changes against Elysium testnet's own answers, 2026-12-24, and cast's reading of them.

use crate::test_support::{address, by_cast, number, recorded};

use super::*;
use crate::el1read::ITEMS_PER_PAGE;

const TRADER: &str = "0x8ff01cfe4989a4e6891c4b4cdab5ef2de0a8f6d0";

#[test]
fn the_newest_page_of_changes_reads() {
    let window = recorded(&user_order_statuses_info(address(TRADER)), "reads", "userOrderStatusesInfo");
    assert_eq!((window.first, window.next), (146_419, 147_419));
    let page = (window.next - 1) / ITEMS_PER_PAGE;
    let changes = recorded(&user_order_statuses(address(TRADER), page), "reads", "userOrderStatuses");
    let cast = by_cast("reads", "userOrderStatuses");
    let cast = cast[0].as_array().unwrap();
    assert_eq!(changes.len(), cast.len());

    let canceled = &changes[0];
    assert_eq!(
        (canceled.status.as_str(), canceled.order_type.as_str(), canceled.tif.as_str()),
        ("canceled", "Limit", "Alo")
    );
    assert_eq!((canceled.asset, canceled.is_buy, canceled.limit_px, canceled.sz), (4, false, 154_890, 1_094));
    assert_eq!((canceled.time_ms, canceled.status_time_ms), (1_798_145_215_408, 1_798_145_274_634));
    assert_eq!((canceled.is_trigger, canceled.trigger_px, canceled.trigger_condition.as_str()), (false, 0, "N/A"));
    assert_eq!(changes[1].status, "open");
    for (change, want) in changes.iter().zip(cast) {
        assert_eq!((i128::from(change.oid), i128::from(change.height)), (number(&want[5]), number(&want[17])));
    }
}

#[test]
fn an_order_s_last_change_is_found_by_either_id() {
    let user = address(TRADER);
    assert_eq!(recorded(&order_status_by_oid(user, 67_757_756_825), "reads", "orderStatusByOid"), Some(147_103));
    let cloid = 325_936_400_449_989_648_513_887_982_055_048_450_272;
    assert_eq!(recorded(&order_status_by_cloid(user, cloid), "reads", "orderStatusByCloid"), Some(147_104));
    assert_eq!(order_status_by_oid(user, 1).decode(&[0; 64]).unwrap(), None);
}

#[test]
fn the_anchor_gives_the_limits() {
    let anchor = recorded(&order_statuses_anchor(), "reads", "orderStatusesAnchor");
    assert_eq!((anchor.window_ms, anchor.max_items), (3_600_000, 1_000), "an hour and 1,000 changes");
}
