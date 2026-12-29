//! What reading live gives away: the same prices live and at the block the call reported, several times:
//! `cargo run -p df-elysium-core --example market_snapshot [-- --rounds 10]`. Read only.
//!
//! A live `eth_call` reports a HyperCore block, but its prices can be from another, or from several. When
//! a round differs, the live prices were not that block's. A round that does not differ proves nothing:
//! the prices may just not have moved.

#[path = "support/mod.rs"]
mod support;

use std::time::Duration;

use df_elysium_core::client::native::Native;
use df_elysium_core::market::{Batch, Consistency, Feed, Policy, Skew};
use df_elysium_core::{Client, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let client = Client::reader(Native::new(), Network::Testnet);
    let markets = support::perps(&client, &args, "BTC,ETH,SOL,HYPE").await?;
    let feeds: Vec<Feed> = markets.iter().flat_map(|one| [Feed::mark(one), Feed::oracle(one)]).flatten().collect();
    let (policy, rounds) = (Policy::new(3_000), args.parsed("rounds", 10u32)?);

    let mut different = 0;
    for round in 1..=rounds {
        let live = client.market(&Batch::new(Consistency::Live).feeds(feeds.iter().copied())).await?;
        let source = live.newest.ok_or("nothing is pinned")?;
        let pinned = client.market(&Batch::new(Consistency::At(source)).feeds(feeds.iter().copied())).await?;
        let moved: Vec<_> = feeds
            .iter()
            .filter(|feed| live.get(**feed).map(|quote| quote.value) != pinned.get(**feed).map(|quote| quote.value))
            .collect();
        different += u32::from(!moved.is_empty());
        println!(
            "{round:>2}  block {}  {} of {} live prices are not that block's",
            source.height,
            moved.len(),
            feeds.len()
        );
        if round == rounds {
            println!("\nlive    {:?}", live.guarantees());
            let checked = live.strict(&policy, &Skew::SAME_SOURCE, live.now()).map(|quotes| quotes.len());
            println!(
                "        strict: {}",
                checked.map_or_else(|error| error.to_string(), |all| format!("{all} prices"))
            );
            println!("pinned  {:?}", pinned.guarantees());
            let checked = pinned.strict(&policy, &Skew::SAME_SOURCE, pinned.now()).map(|quotes| quotes.len());
            println!(
                "        strict: {}",
                checked.map_or_else(|error| error.to_string(), |all| format!("{all} prices"))
            );
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    println!("\n{different} of {rounds} live calls had a price of another block");
    Ok(())
}
