//! What stale, missing and inconsistent data look like: `cargo run -p df-elysium-core --example
//! market_failures`. Read only: real answers from testnet, checked as a program should.

#[path = "support/mod.rs"]
mod support;

use std::time::Duration;

use df_elysium_core::client::native::Native;
use df_elysium_core::market::{Batch, Consistency, Feed, Now, PerpIndex, Policy, Skew, Source};
use df_elysium_core::{Client, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let client = Client::reader(Native::new(), Network::Testnet);
    let markets = support::perps(&client, &support::Args::read(), "BTC,HYPE").await?;
    let feeds: Vec<Feed> = markets.iter().filter_map(Feed::mark).collect();
    let batch = |consistency| Batch::new(consistency).feeds(feeds.iter().copied());
    let policy = Policy::new(2_000);

    println!("missing: markets that do not exist, among two that do");
    let ghosts = [9_000, 9_001, 9_002, 9_003].into_iter().filter_map(|index| PerpIndex::new(0, index));
    let view = client.market(&batch(Consistency::Live).feeds(ghosts.map(Feed::Mark))).await?;
    let (usable, rest) = view.best_effort(&policy, view.now());
    println!("  best effort: {} usable, {} not", usable.len(), rest.len());
    if let Err(error) = view.strict(&policy, &Skew::within(100, 5_000), view.now()) {
        println!("  strict: {error}");
    }

    println!("stale: a good answer, used ten seconds later");
    let view = client.market(&batch(Consistency::SameSource)).await?;
    let later = Now { time_ms: view.now().time_ms + 10_000, ..view.now() };
    if let Err(error) = view.strict(&policy, &Skew::SAME_SOURCE, later) {
        println!("  strict: {error}");
    }

    println!("too old to read: a block the chain no longer keeps prices of");
    let source = view.newest.ok_or("nothing is pinned")?;
    let old = Source { height: source.height - 5_000, time_ms: source.time_ms - 300_000, ..source };
    let view = client.market(&batch(Consistency::At(old))).await?;
    for (feed, error) in view.failures() {
        println!("  {feed:?}: {error}");
    }

    println!("inconsistent: one price now and one two seconds later");
    let one = |index: usize| Batch::new(Consistency::SameSource).feeds(feeds.get(index).copied());
    let first = client.market(&one(0)).await?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let both = first.join(client.market(&one(1)).await?);
    let relaxed = Policy::new(10_000);
    if let Err(error) = both.strict(&relaxed, &Skew::SAME_SOURCE, both.now()) {
        println!("  one block: {error}");
    }
    let within = both.strict(&relaxed, &Skew::within(200, 10_000), both.now()).map(|quotes| quotes.len());
    println!("  within 200 blocks: {within:?} prices");

    println!("unproven: live prices, whatever block they report");
    let view = client.market(&batch(Consistency::Live)).await?;
    if let Err(error) = view.strict(&policy.pinned(), &Skew::within(100, 5_000), view.now()) {
        println!("  pinned only: {error}");
    }
    Ok(())
}
