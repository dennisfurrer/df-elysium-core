//! A value's three times, and a check of its age: `cargo run -p df-elysium-core --example
//! market_freshness [-- --max-age 2000 --max-blocks 60]`. Read only.
//!
//! - The **source** time is the HyperCore block's. Only this says how old a price is.
//! - The **execution** time is the Elysium block's. It keeps going when HyperCore data stops.
//! - The **observed** time is when the answer got here. A new answer can carry an old price.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::market::{Batch, Consistency, Feed, Now, Policy};
use df_elysium_core::{Client, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let client = Client::reader(Native::new(), Network::Testnet);
    let market = support::perps(&client, &args, "BTC").await?.remove(0);
    let feed = Feed::oracle(&market).ok_or("a spot pair has no oracle price")?;
    let policy = Policy::new(args.parsed("max-age", 2_000)?).max_blocks(args.parsed("max-blocks", 60)?);

    let view = client.market(&Batch::new(Consistency::SameSource).feed(feed)).await?.observed_at(support::now_ms());
    let quote = view.get(feed).ok_or("no price")?;
    let source = quote.provenance.origin.source().ok_or("no source")?;
    let execution = quote.provenance.execution.ok_or("no execution")?;
    println!("source     HyperCore block {}  {} ms", source.height, source.time_ms);
    println!("execution  Elysium block {}    {} ms", execution.block, execution.time_ms);
    println!("observed   here                      {} ms", quote.provenance.observed_ms.unwrap_or_default());
    println!("chain says {:?}, {} ms old\n", view.health.status, view.health.core_age_ms);

    // Two clocks to check against: the Elysium block's, for when the call ran, and this program's, for now.
    println!("when it ran  {}", said(policy.check(quote.provenance.origin, view.now())));
    let later = |ms| Now { time_ms: support::now_ms() + ms, newest: view.newest };
    println!("now          {}", said(policy.check(quote.provenance.origin, later(0))));
    println!("in 10 s      {}", said(policy.check(quote.provenance.origin, later(10_000))));
    Ok(())
}

fn said(checked: Result<(), df_elysium_core::market::Unfit>) -> String {
    checked.map_or_else(|unfit| format!("refused: {unfit}"), |()| "fresh".to_owned())
}
