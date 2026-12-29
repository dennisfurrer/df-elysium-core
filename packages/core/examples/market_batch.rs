//! Every perp's mark and oracle price in a few requests, and how many requests other ways take:
//! `cargo run -p df-elysium-core --example market_batch [-- --count 20 --at-height]`. Read only.
//!
//! `--at-height` reads all at one HyperCore block, 16 a request. Without it the values are live, 128 a
//! request, and can be from different blocks.

#[path = "support/mod.rs"]
mod support;

use std::time::{Duration, Instant};

use df_elysium_core::client::native::Native;
use df_elysium_core::market::{Backoff, Batch, Cache, Consistency, Feed, Policy, Symbols, retrying};
use df_elysium_core::{Client, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let count = args.parsed("count", 20)?;
    let consistency = if args.flag("at-height") { Consistency::SameSource } else { Consistency::Live };
    let client = Client::reader(Native::new(), Network::Testnet);
    let mut symbols = Symbols::new(client.network());
    println!("{} perps on testnet", client.load_perps(&mut symbols, 0).await?);

    let feeds = symbols.iter().take(count).flat_map(|market| [Feed::mark(market), Feed::oracle(market)]).flatten();
    let batch = Batch::new(consistency).feeds(feeds);
    let sleep = |ms| tokio::time::sleep(Duration::from_millis(ms));
    let start = Instant::now();
    let view = retrying(Backoff::default(), sleep, || client.market(&batch)).await?;
    println!("{} values, requests: {}, {} ms", batch.asked().len(), view.requests(), start.elapsed().as_millis());
    println!("one read each: {} requests\n", batch.asked().len());

    for quote in view.quotes().take(6) {
        let market = symbols.get(quote.feed.market()).ok_or("unknown market")?;
        println!("{:<8} {:?}  {}", market.symbol, quote.feed, market.price(quote.value.price().unwrap_or_default()));
    }
    for (feed, error) in view.failures() {
        println!("{feed:?}  {error}");
    }

    // The same values again, from memory while their blocks are young enough.
    let mut cache = Cache::new();
    cache.keep(&view);
    let policy = Policy::new(3_000);
    let need = |now| cache.missing(&batch, &policy, now).asked().len();
    let now = view.now();
    println!("\nto read again at once: {} of {}", need(now), batch.asked().len());
    let later = df_elysium_core::market::Now { time_ms: now.time_ms + 5_000, ..now };
    println!("to read again in 5 s:  {} of {}", need(later), batch.asked().len());
    println!("\n{:?}", view.guarantees());
    Ok(())
}
