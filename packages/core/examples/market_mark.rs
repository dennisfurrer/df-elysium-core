//! One perp's mark price by name, with its HyperCore block: `cargo run -p df-elysium-core --example
//! market_mark [-- --perps ETH]`. Read only.
//!
//! The price is read at the newest block, so it is certain which block it is from. It is a mark price:
//! what HyperCore values positions with, not one anybody has to trade at.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::market::{Batch, Consistency, Feed};
use df_elysium_core::{Client, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let client = Client::reader(Native::new(), Network::Testnet);
    let market = support::perps(&client, &support::Args::read(), "BTC").await?.remove(0);
    let feed = Feed::mark(&market).ok_or("a spot pair has no mark price")?;

    let view = client.market(&Batch::new(Consistency::SameSource).feed(feed)).await?;
    let quote = view.get(feed).ok_or("no price")?;
    let source = quote.provenance.origin.pinned().ok_or("no source")?;
    let raw = quote.value.price().ok_or("no price")?;
    println!("{} mark  {}  ({raw}, decimals: {})", market.symbol, market.price(raw), market.px_decimals());
    println!("HyperCore block {} at {} ms, {:?}", source.height, source.time_ms, market.id);
    Ok(())
}
