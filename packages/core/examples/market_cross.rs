//! BTC/HYPE and ETH/HYPE, their inverse, and what the books come to: `cargo run -p df-elysium-core
//! --example market_cross [-- --perps BTC,ETH,HYPE]`, the last one being what the others are priced in.
//! Read only.
//!
//! A rate from two mark prices is a **reference**: nobody has to trade at it. The implied bid and ask are
//! what the best orders of the two books come to. Trading there takes two orders that can fill apart, for
//! no more than the size at the top, and fees come on top.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::market::{Batch, Checks, Consistency, Feed, Pair, Policy, Skew};
use df_elysium_core::utils::Round;
use df_elysium_core::{Client, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let client = Client::reader(Native::new(), Network::Testnet);
    let markets = support::perps(&client, &support::Args::read(), "BTC,ETH,HYPE").await?;
    let (quote, bases) = markets.split_last().ok_or("name at least two perps")?;

    let feeds = markets.iter().flat_map(|market| [Feed::mark(market), Some(Feed::Bbo(market.id))]).flatten();
    let view = client.market(&Batch::new(Consistency::SameSource).feeds(feeds)).await?;
    // Both prices at most 2 s old when they were read, and proven to be from one HyperCore block.
    let checks = Checks::new(Policy::new(2_000), Skew::SAME_SOURCE, view.now());

    for base in bases {
        let pair = Pair::new(base.clone(), quote.clone())?;
        let price = |market| view.get(Feed::mark(market)?);
        let (a, b) = (price(base).ok_or("no price")?, price(quote).ok_or("no price")?);
        let rate = pair.rate(a, b, &checks, 8, Round::Down)?;
        let inverse = pair.clone().inverse().rate(b, a, &checks, 12, Round::Down)?;
        println!("{:<9} {}  reference, from two mark prices", pair.symbol(), rate.rate);
        println!("inverse   {}", inverse.rate);
        let book = |market: &df_elysium_core::market::Market| view.get(Feed::Bbo(market.id));
        match (book(base), book(quote)) {
            (Some(a), Some(b)) => match pair.implied_book(a, b, &checks, 8) {
                Ok(book) => println!("top       {} / {}  bid and ask the books come to", book.bid, book.ask),
                Err(error) => println!("top       none: {error}"),
            },
            _ => println!("top       none: a book was not read"),
        }
        let source = rate.base.provenance.origin.source().ok_or("no source")?;
        println!("both from HyperCore block {}: {}\n", source.height, rate.spread.same_source());
    }
    Ok(())
}
