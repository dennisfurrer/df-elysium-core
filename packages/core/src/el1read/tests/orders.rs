//! Orders against Elysium testnet's own answers, 2026-12-24, and cast's reading of them.

use crate::test_support::{address, by_cast, number, recorded};

use super::*;

const TRADER: &str = "0x8ff01cfe4989a4e6891c4b4cdab5ef2de0a8f6d0";
const CLOID: u128 = 325_936_400_449_989_648_513_887_982_055_048_450_272;

#[test]
fn resting_orders_of_one_market_read_oldest_first() {
    let open = recorded(&open_orders(address(TRADER), 4, 3), "reads", "openOrders");
    assert_eq!((open.orders.len(), open.height, open.truncated), (3, 826_750_152, true));
    let first = &open.orders[0];
    assert_eq!((first.cloid, first.oid, first.is_buy), (CLOID, 67_757_756_825, true));
    assert_eq!((first.sz, first.orig_sz, first.filled_sz, first.limit_px), (1_606, 1_606, 0, 153_740));
    assert_eq!((first.state, first.status.as_str(), first.status_height), (OrderState::Open, "open", 826_746_906));
    let cast = by_cast("reads", "openOrders");
    let oids: Vec<i128> = cast[0].as_array().unwrap().iter().map(|order| number(&order[1])).collect();
    assert_eq!(open.orders.iter().map(|order| i128::from(order.oid)).collect::<Vec<_>>(), oids);
}

#[test]
fn resting_orders_of_every_market_name_theirs() {
    let page = recorded(&user_open_orders(address(TRADER), 0, 3), "reads", "userOpenOrders");
    assert_eq!((page.orders.len(), page.total, page.height), (3, 48, 826_750_157));
    assert!(page.orders.iter().all(|one| one.asset == 0 && one.order.state == OrderState::Open));
    assert_eq!(page.orders[0].order.limit_px, 596_410);
}

#[test]
fn a_canceled_order_keeps_its_size_but_nothing_rests() {
    let known = recorded(&order_by_cloid(address(TRADER), 4, CLOID), "reads", "orderByCloid");
    assert!(!known.working);
    assert_eq!((known.order.state, known.order.status.as_str()), (OrderState::Canceled, "canceled"));
    assert_eq!((known.order.sz, known.order.orig_sz, known.order.filled_sz), (0, 1_606, 0));
    assert_eq!((known.height, known.complete_since_ms), (826_750_179, 1_798_144_771_271));
}

#[test]
fn an_order_nobody_placed_is_unknown() {
    let nothing = recorded(&order_by_cloid(address(TRADER), 4, 7), "reads", "orderByCloid unknown");
    assert!(!nothing.working && nothing.order.status.is_empty());
    assert_eq!((nothing.order.state, nothing.order.oid), (OrderState::Unknown, 0));
    assert_eq!(nothing.height, 826_750_202);
}

#[test]
fn states_keep_their_codes() {
    for code in 0..=7 {
        assert_eq!(OrderState::from_code(code).code(), code);
    }
    assert_eq!(OrderState::from_code(5), OrderState::Other(5));
}
