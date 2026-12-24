//! Elysium testnet, read only: the reads EL1Read adds to HyperEVM's, at `0x8ef` to `0x8ff`, and the
//! pins, clock and prices at `0xe15`. Each is held against another read of the same thing.

use df_elysium_core::client::rpc::nitro;
use df_elysium_core::client::{BlockTag, Call, Read, ReadError};
use df_elysium_core::el1read::{self, Condition, OrderState, PriceKind, Refusal, Side};
use df_elysium_core::{Address, U256};

use crate::tap::{patiently, reader};

/// A market maker on HyperCore testnet: orders resting on several markets, and fills all day.
const MAKER: &str = "0x8ff01cfe4989a4e6891c4b4cdab5ef2de0a8f6d0";
/// Holds a little HYPE on Elysium testnet.
const FUNDED: &str = "0x582528641b1eb420c57a335a747b374cd36d885d";
const BTC: u32 = 3;
const ETH: u32 = 4;

async fn try_read<T>(read: &Read<T>) -> Result<T, ReadError> {
    let client = reader();
    patiently(|| client.read(read)).await
}

async fn read<T>(name: &str, read: Read<T>) -> T {
    try_read(&read).await.unwrap_or_else(|error| panic!("{name}: {error}"))
}

#[tokio::test]
#[ignore = "testnet"]
async fn the_book_starts_at_the_best_prices() {
    let info = read("l2_book_info", el1read::l2_book_info(BTC)).await;
    let perp = read("perp_asset_info", el1read::perp_asset_info(BTC)).await;
    assert_eq!((info.sz_decimals, info.px_decimals), (perp.sz_decimals, 6 - perp.sz_decimals));
    let bids = read("bids", el1read::l2_book(BTC, Side::Bids, 0)).await;
    let asks = read("asks", el1read::l2_book(BTC, Side::Asks, 0)).await;
    assert!(bids.windows(2).all(|pair| pair[0].px > pair[1].px), "{bids:?}");
    assert!(asks.windows(2).all(|pair| pair[0].px < pair[1].px), "{asks:?}");
    assert!(bids.len() <= 20 && !bids.is_empty() && !asks.is_empty());
    let past = read("past the end", el1read::l2_book(BTC, Side::Bids, info.bid_levels / 20 + 1_000)).await;
    assert!(past.is_empty());
    let error = try_read(&el1read::l2_book(99_999, Side::Bids, 0)).await.expect_err("no such market");
    assert!(matches!(el1read::refusal(&error), None | Some(Refusal::Unavailable { reason: 2 })), "{error}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn fills_and_their_numbers_agree() {
    let user: Address = MAKER.parse().unwrap();
    let info = read("user_fills_info", el1read::user_fills_info(user)).await;
    let anchor = read("fills_anchor", el1read::fills_anchor()).await;
    assert!(anchor.height > 826_000_000 && anchor.max_items > 0 && anchor.window_ms > 0, "{anchor:?}");
    assert!(info.first <= info.next && info.next - info.first <= anchor.max_items, "{info:?}");
    if info.first < info.next {
        let fills = read("user_fills", el1read::user_fills(user, (info.next - 1) / 10)).await;
        assert!(!fills.is_empty() && fills.iter().all(|fill| fill.px > 0 && fill.sz > 0), "{fills:?}");
        assert!(fills.windows(2).all(|pair| pair[0].time_ms <= pair[1].time_ms));
    }
    let slices = read("user_twap_slice_fills", el1read::user_twap_slice_fills(user, info.twap_first / 10)).await;
    assert_eq!(slices.is_empty(), info.twap_first == info.twap_next);
}

#[tokio::test]
#[ignore = "testnet"]
async fn an_open_order_is_found_by_every_read() {
    let user: Address = MAKER.parse().unwrap();
    let all = read("user_open_orders", el1read::user_open_orders(user, 0, 40)).await;
    assert!(all.orders.len() <= 40 && all.total as usize >= all.orders.len(), "{all:?}");
    let open = read("open_orders", el1read::open_orders(user, ETH, 48)).await;
    assert!(open.orders.iter().all(|order| order.state == OrderState::Open && order.sz > 0), "{open:?}");
    let window = read("user_order_statuses_info", el1read::user_order_statuses_info(user)).await;
    let anchor = read("order_statuses_anchor", el1read::order_statuses_anchor()).await;
    assert!(window.next - window.first <= anchor.max_items, "{window:?} {anchor:?}");
    if window.first < window.next {
        let changes = read("statuses", el1read::user_order_statuses(user, (window.next - 1) / 10)).await;
        let last = changes.last().expect("the newest page is empty");
        let seq = read("by oid", el1read::order_status_by_oid(user, last.oid)).await;
        assert!(seq.is_some_and(|seq| seq >= window.first), "{seq:?}");
        if last.cloid != 0 {
            let seq = read("by cloid", el1read::order_status_by_cloid(user, last.cloid)).await;
            assert!(seq.is_some(), "{last:?}");
            let known = read("order_by_cloid", el1read::order_by_cloid(user, last.asset, last.cloid)).await;
            assert_ne!(known.order.state, OrderState::Unknown, "{known:?}");
        }
    }
    let nothing = read("a cloid nobody used", el1read::order_by_cloid(user, ETH, 7)).await;
    assert_eq!((nothing.working, nothing.order.state), (false, OrderState::Unknown));
    assert_eq!(read("no such cloid", el1read::order_status_by_cloid(user, 7)).await, None);
}

#[tokio::test]
#[ignore = "testnet"]
async fn earlier_prices_agree_in_both_forms() {
    let head = read("core_block", el1read::core_block(0)).await.height;
    let (from, to) = (head - 6, head - 2);
    let marks = read("price_range", el1read::price_range(PriceKind::Mark, BTC, from, to)).await;
    assert_eq!(marks.iter().map(|point| point.height).collect::<Vec<_>>(), (from..=to).collect::<Vec<_>>());
    assert_eq!(read("mark_px_at", el1read::mark_px_at(BTC, to)).await, marks[4].value);
    let oracle = read("price_range", el1read::price_range(PriceKind::Oracle, BTC, to, to)).await;
    assert_eq!(read("oracle_px_at", el1read::oracle_px_at(BTC, to)).await, oracle[0].value);
    let spot = read("price_range", el1read::price_range(PriceKind::Spot, 1035, to, to)).await;
    assert_eq!(read("spot_px_at", el1read::spot_px_at(1035, to)).await, spot[0].value);
    let quotes = read("bbo_range", el1read::bbo_range(BTC, to, to)).await;
    let quote = read("bbo_at", el1read::bbo_at(BTC, to)).await;
    assert_eq!((quote.bid, quote.ask), (quotes[0].bid, quotes[0].ask));
    // Kinetiq's docs describe a revert with no reason here; on 2026-12-24 the node gave one.
    let error = try_read(&el1read::mark_px_at(BTC, head - 5_000)).await.expect_err("5,000 blocks back");
    assert!(matches!(el1read::refusal(&error), None | Some(Refusal::Unavailable { reason: 2 })), "{error}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn funding_reads_the_newest_payment() {
    let info = read("funding_info", el1read::funding_info(BTC)).await;
    let anchor = read("funding_anchor", el1read::funding_anchor()).await;
    assert_eq!(info.coin, "BTC");
    assert!(info.next - info.first <= anchor.max_items, "{info:?} {anchor:?}");
    let newest = read("funding_rate", el1read::funding_rate(BTC)).await.expect("no payment in a week");
    let page = read("funding_history", el1read::funding_history(BTC, (info.next - 1) / 10)).await;
    assert_eq!(page.last(), Some(&newest));
}

#[tokio::test]
#[ignore = "testnet"]
async fn the_pins_the_clock_and_the_health_agree() {
    let client = reader();
    let number = patiently(|| client.block_number()).await.unwrap() - 2;
    let at = BlockTag::Number(number);
    let pin = patiently(|| async { el1read::core_block(0).on(client.rpc(), at).await }).await.unwrap();
    let health = patiently(|| async { el1read::health().on(client.rpc(), at).await }).await.unwrap();
    let live = patiently(|| async { el1read::require_live(60_000).on(client.rpc(), at).await }).await.unwrap();
    let time = patiently(|| async { el1read::block_time_ms().on(client.rpc(), at).await }).await.unwrap();
    assert_eq!((pin.height, pin.time_ms, pin.epoch), (health.core_height, health.core_time_ms, health.epoch));
    assert_eq!((live.height, live.time_ms), (pin.height, pin.time_ms));
    assert_eq!(number - pin.pinned_block, health.blocks_since_pin);
    assert_eq!(time.saturating_sub(pin.time_ms), health.core_age_ms);
    assert!(health.status == Condition::Live && health.is_live(5_000), "{health:?}");
    let block = patiently(|| client.block(at, false)).await.unwrap().unwrap();
    assert_eq!(time / 1_000, block.timestamp);
    let earlier = read("core_block_at", el1read::core_block_at(pin.height - 100)).await;
    assert!(earlier.height <= pin.height - 100 && earlier.pinned_block < pin.pinned_block, "{earlier:?}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn refusals_say_why() {
    let error = try_read(&el1read::require_live(0)).await.expect_err("0 ms old");
    assert!(matches!(el1read::refusal(&error), Some(Refusal::NotLive { age_ms, .. }) if age_ms > 0), "{error}");
    let error = try_read(&el1read::core_block(el1read::PINS)).await.expect_err("past the oldest pin");
    assert_eq!(el1read::refusal(&error), Some(Refusal::NotAvailable { at: el1read::PINS }));
    let client = reader();
    let old = BlockTag::Number(patiently(|| client.block_number()).await.unwrap() - 1_000);
    let error = patiently(|| async { el1read::l2_book_info(BTC).on(client.rpc(), old).await }).await;
    assert_eq!(el1read::refusal(&error.expect_err("an old block")), Some(Refusal::Unavailable { reason: 2 }));
}

#[tokio::test]
#[ignore = "testnet"]
async fn reads_cost_what_they_are_quoted() {
    let cost = read("read_cost", el1read::read_cost(el1read::ORDER_BY_CLOID, 96, 13 * 32)).await;
    assert!(cost.gas > cost.calldata_gas && cost.calldata_gas > 0, "{cost:?}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn heavy_reads_are_declared_as_the_node_does() {
    let client = reader();
    let (from, user): (Address, Address) = (FUNDED.parse().unwrap(), MAKER.parse().unwrap());
    let reads = [
        el1read::order_by_cloid(user, ETH, 7).call,
        el1read::fills_anchor().call,
        el1read::funding_rate(BTC).call,
        el1read::l2_book_info(BTC).call,
    ];
    for read in reads {
        let call = Call { to: read.to, value: U256::ZERO, data: read.data.clone() };
        let ours = el1read::access_list([&read]).unwrap();
        assert_eq!(el1read::check_reads([&read]), Ok(()));
        let list = || client.run(nitro::create_access_list(from, &call, 500_000, BlockTag::Latest));
        let node = patiently(list).await.unwrap();
        assert_eq!((&node.access_list, &node.error), (&ours, &None), "{read:?}");
    }
}
