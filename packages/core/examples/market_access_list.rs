//! The access list for a contract that reads several prices, entry by entry, against the node's own:
//! `cargo run -p df-elysium-core --example market_access_list [-- --perps BTC,ETH,HYPE]`. Nothing is
//! sent.
//!
//! A list has the reads you name. When a contract picks its reads on-chain, take the node's list
//! (`Client::prepare_reading`): it has the reads of one simulated run, which can differ from the ones of
//! the transaction. Neither shows that the transaction will work: only a transaction reads under the
//! rules of one.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::client::rpc::{BlockTag, nitro::create_access_list};
use df_elysium_core::client::{Call, READING_GAS};
use df_elysium_core::el1read::{AccessPlan, require_live};
use df_elysium_core::market::{Batch, Consistency, Feed};
use df_elysium_core::transfer::multicall::{Call3, MULTICALL3, aggregate3};
use df_elysium_core::{Address, Client, Network, U256};

/// Any account with some HYPE: the node wants the gas to be affordable.
const PAYER: &str = "0xA16A365aE8f34EDaDB8157849d4ACe274bBa9164";

#[tokio::main]
async fn main() -> support::Result<()> {
    let client = Client::reader(Native::new(), Network::Testnet);
    let markets = support::perps(&client, &support::Args::read(), "BTC,ETH,HYPE").await?;
    let prices = Batch::new(Consistency::Live).feeds(markets.iter().filter_map(Feed::mark));
    let books = Batch::new(Consistency::Live).feeds(markets.iter().map(|market| Feed::Bbo(market.id)));

    // Plans join, a read in both counts once, and the order they are joined in does not matter.
    let plan: AccessPlan = prices.access_plan().with(books.access_plan()).with(prices.access_plan());
    for read in plan.declared() {
        println!("{:?}  {}  {} bytes of calldata", read.tier, read.address, read.calldata.len());
    }
    let list = plan.list()?;
    println!("\n{} reads, {} addresses, {} gas before it runs", plan.len(), list.len(), plan.intrinsic_gas()?);

    // Multicall3 stands in for your contract: it makes the same reads.
    let mut calls = vec![Call3::of(&require_live(60_000), true)];
    for feed in prices.asked().iter().chain(books.asked()) {
        let read = feed.live();
        calls.push(Call3 { target: read.to.unwrap_or(Address::ZERO), allow_failure: true, data: read.data });
    }
    let call = Call { to: Some(MULTICALL3), value: U256::ZERO, data: aggregate3(&calls).call.data };
    let node = client.run(create_access_list(PAYER.parse()?, &call, READING_GAS, BlockTag::Latest)).await?;
    let missing = plan.missing_from(&node.access_list)?;
    println!("the node's list has {} entries that the plan has not", missing.len());
    Ok(())
}
