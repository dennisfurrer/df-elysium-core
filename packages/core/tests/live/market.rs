//! Prices with their source on testnet: that reads at a height are that block's, that a refused read
//! leaves the others alone, that names give the right market, and that access lists are the node's.

use std::time::Duration;

use df_elysium_core::client::rpc::{BlockTag, nitro::create_access_list};
use df_elysium_core::client::{Call, Client, READING_GAS};
use df_elysium_core::el1read::{AccessPlan, PriceKind, gather, mark_px, price_range};
use df_elysium_core::market::{
    Backoff, Batch, Checks, Consistency, Feed, MarketError, Pair, PerpIndex, Policy, Skew, SpotIndex, Symbols, View,
    retrying,
};
use df_elysium_core::transfer::multicall::{Call3, MULTICALL3, aggregate3};
use df_elysium_core::utils::Round;
use df_elysium_core::{Network, U256};
use df_hyperliquid_core::client::native::Native;

use crate::support::address;

fn client() -> Client<Native> {
    Client::reader(Native::new(), Network::Testnet)
}

/// The public node takes a few requests a second.
async fn ask(client: &Client<Native>, batch: &Batch) -> Result<View, MarketError> {
    let sleep = |ms| tokio::time::sleep(Duration::from_millis(ms));
    retrying(Backoff { retries: 6, ..Backoff::default() }, sleep, || client.market(batch)).await
}

async fn symbols(client: &Client<Native>) -> Symbols {
    let mut symbols = Symbols::new(Network::Testnet);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(client.load_perps(&mut symbols, 0).await.unwrap() > 200);
    symbols
}

#[tokio::test]
#[ignore = "testnet"]
async fn prices_at_a_height_are_the_ones_of_that_block() {
    let client = client();
    let feeds = [0, 1, 3, 4, 135].map(|index| Feed::Mark(PerpIndex::new(0, index).unwrap()));
    let view = ask(&client, &Batch::new(Consistency::SameSource).feeds(feeds)).await.unwrap();
    let quotes = view.strict(&Policy::new(10_000).pinned(), &Skew::SAME_SOURCE, view.now()).unwrap();
    assert!(view.guarantees().same_source);
    for quote in quotes {
        let source = quote.provenance.origin.pinned().unwrap();
        let Feed::Mark(perp) = quote.feed else { panic!("{:?}", quote.feed) };
        let range = price_range(PriceKind::Mark, perp.id(), source.height, source.height);
        tokio::time::sleep(Duration::from_millis(400)).await;
        let point = client.read(&range).await.unwrap()[0];
        assert_eq!(Some(point.value), quote.value.price(), "{:?}", quote.feed);
        assert_eq!((point.height, point.time_ms), (source.height, source.time_ms), "the source is the block's own");
    }
}

#[tokio::test]
#[ignore = "testnet"]
async fn many_markets_that_do_not_exist_leave_the_others_alone() {
    let ids = [3, 9_000, 9_001, 9_002, 9_003, 9_004, 9_005, 9_006, 135];
    let feeds = ids.map(|index| Feed::Mark(PerpIndex::new(0, index).unwrap()));
    for consistency in [Consistency::Live, Consistency::SameSource] {
        let view = ask(&client(), &Batch::new(consistency).feeds(feeds)).await.unwrap();
        assert_eq!((view.quotes().count(), view.failures().count()), (2, 7), "{view:?}");
    }
}

#[tokio::test]
#[ignore = "testnet"]
async fn one_call_reads_as_many_as_we_say_and_no_more() {
    let reads: Vec<_> = (0..140).map(mark_px).collect();
    let read = gather(reads.iter().map(|read| &read.call)).unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let answered = client().read(&read).await.unwrap().iter().filter(|one| one.success).count();
    assert_eq!(answered, df_elysium_core::el1read::MAX_LIVE_READS_PER_CALL, "the node's limit has changed");
}

#[tokio::test]
#[ignore = "testnet"]
async fn names_find_their_markets_and_make_a_rate() {
    let client = client();
    let mut symbols = symbols(&client).await;
    let spot = SpotIndex::new(1035).unwrap();
    assert_eq!(client.load_spot(&mut symbols, &[spot]).await.unwrap(), 1);
    assert_eq!(symbols.spot("HYPE/USDC").unwrap().sz_decimals, 2);
    let (btc, hype) = (symbols.perp("BTC").unwrap(), symbols.perp("HYPE").unwrap());
    assert_eq!((btc.id, hype.sz_decimals), (df_elysium_core::market::MarketId::Perp(PerpIndex::new(0, 3).unwrap()), 2));
    let pair = Pair::new(btc.clone(), hype.clone()).unwrap();
    let (a, b) = (Feed::oracle(btc).unwrap(), Feed::oracle(hype).unwrap());
    let view = ask(&client, &Batch::new(Consistency::SameSource).feeds([a, b])).await.unwrap();
    let checks = Checks::new(Policy::new(10_000), Skew::SAME_SOURCE, view.now());
    let rate = pair.rate(view.get(a).unwrap(), view.get(b).unwrap(), &checks, 8, Round::Down).unwrap();
    println!("{} {}", pair.symbol(), rate.rate);
    assert!(rate.rate.is_positive() && rate.spread.same_source());
}

#[tokio::test]
#[ignore = "testnet"]
async fn a_plan_has_what_the_node_finds_and_nothing_else() {
    let client = client();
    let batch = Batch::new(Consistency::Live)
        .feeds([3, 4, 135].map(|index| Feed::Mark(PerpIndex::new(0, index).unwrap())))
        .oracle(PerpIndex::new(0, 3).unwrap());
    let plan = batch.access_plan().read(&df_elysium_core::el1read::l2_book_info(3));
    let calls: Vec<_> =
        plan.declared().map(|read| Call3 { target: read.address, allow_failure: true, data: read.calldata }).collect();
    let call = Call { to: Some(MULTICALL3), value: U256::ZERO, data: aggregate3(&calls).call.data };
    let payer = address("0xA16A365aE8f34EDaDB8157849d4ACe274bBa9164");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let node = client.run(create_access_list(payer, &call, READING_GAS, BlockTag::Latest)).await.unwrap();
    assert!(plan.missing_from(&node.access_list).unwrap().is_empty());
    let keys =
        |list: &[df_elysium_core::client::AccessItem]| list.iter().map(|item| item.storage_keys.len()).sum::<usize>();
    assert_eq!(keys(&node.access_list), keys(&plan.list().unwrap()), "nor more than the node's");
    assert!(!AccessPlan::new().missing_from(&node.access_list).unwrap().is_empty());
}
