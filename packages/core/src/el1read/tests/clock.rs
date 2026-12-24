//! Pins, the clock and the price of a read against Elysium testnet's own answers, 2026-12-24.

use crate::el1read::{L2_BOOK, LEVELS_PER_PAGE};
use crate::test_support::recorded;

use super::*;

#[test]
fn a_pin_names_both_blocks() {
    let pin = recorded(&core_block(0), "reads", "coreBlock");
    assert_eq!((pin.height, pin.time_ms), (826_750_029, 1_798_145_277_091));
    assert_eq!((pin.pinned_at, pin.pinned_block, pin.epoch), (1_798_145_277, 38_078_788, 0));
    let earlier = recorded(&core_block_at(826_749_979), "reads", "coreBlockAt");
    assert_eq!(
        (earlier.height, earlier.pinned_block),
        (826_749_979, 38_078_777),
        "50 HyperCore blocks, 11 of Elysium's"
    );
}

#[test]
fn live_data_passes_with_its_height() {
    let live = recorded(&require_live(5_000), "reads", "requireLive");
    assert_eq!((live.height, live.time_ms), (826_750_152, 1_798_145_284_714));
    assert_eq!(recorded(&block_time_ms(), "reads", "blockTimeMs"), 1_798_145_285_394);
}

#[test]
fn a_full_page_of_the_book_costs_what_the_docs_say() {
    let cost = recorded(&read_cost(L2_BOOK, 96, 64 + LEVELS_PER_PAGE * 96), "reads", "readCost");
    assert_eq!((cost.gas, cost.calldata_gas), (69_640, 68_640));
    assert_eq!(cost.gas, 1_000 + 33 * (96 + 1_984));
}
