//! Hyperliquid's websocket quotes against the chain's, block by block: `cargo run -p df-elysium-core
//! --example market_reconcile [-- --perps BTC --seconds 15]`. Read only.
//!
//! `bbo` messages carry their HyperCore block's time, so each can be held against the chain's quote at
//! that very block. Messages without a block time, such as `activeAssetCtx` with the mark price, cannot:
//! see `Stamp::None`.

#[path = "support/mod.rs"]
mod support;

use std::time::{Duration, Instant};

use df_elysium_core::client::native::Native;
use df_elysium_core::el1read::bbo_range;
use df_elysium_core::market::{Observation, Sample, Stamp, Status, Value, Watch, bps, newest_source, reconcile};
use df_elysium_core::{Client, Network};
use df_hyperliquid_core::client::native::socket::Feed as Socket;
use df_hyperliquid_core::live::{Event, Frame, Session, Subscription};
use df_hyperliquid_core::markets::Level;

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let client = Client::reader(Native::new(), Network::Testnet);
    let market = support::perps(&client, &args, "BTC").await?.remove(0);
    let asset = market.id.asset().ok_or("no asset id")?.id();
    let mut socket = Socket::start(Session::new(client.network().hyperliquid()));
    socket.subscribe(Subscription::Bbo { coin: market.symbol.clone() }).await?;

    let (mut watch, mut waiting, mut chain) = (Watch::new(), Vec::new(), Vec::<Sample>::new());
    let (mut equal, mut other) = (0, 0);
    let end = Instant::now() + Duration::from_secs(args.parsed("seconds", 15)?);
    let mut poll = tokio::time::interval(Duration::from_millis(2_000));
    while Instant::now() < end {
        tokio::select! {
            event = socket.next() => {
                let Some(event) = event else { return Err("the socket stopped".into()) };
                let Event::Frame(frame) = event else { continue };
                let Frame::Bbo(quote) = *frame else { continue };
                let raw = |side: &Option<Level>| match side {
                    Some(level) => market.raw_price(level.px),
                    None => Ok(0),
                };
                let value = Value::Book { bid: raw(&quote.bid)?, ask: raw(&quote.ask)? };
                let seen = Observation { value, stamp: Stamp::BlockTime(quote.time), received_ms: support::now_ms() };
                watch.saw(seen);
                waiting.push(seen);
            }
            _ = poll.tick() => {
                // The latest 90 of the 100 blocks the chain keeps; at 2 s a poll none is left out.
                let source = newest_source(client.rpc()).await?;
                let points = client.read(&bbo_range(asset, source.height - 89, source.height)).await?;
                chain = points.into_iter().map(Sample::from).collect();
                waiting.retain(|seen| {
                    let report = reconcile(seen, &chain, bps(1));
                    let Some(sample) = report.sample else { return report.behind_chain_ms.is_some_and(|ms| ms < 0) };
                    if report.status == Status::Equal { equal += 1 } else { other += 1 }
                    println!(
                        "block {}  {:?}  {} bps  arrived {} ms after its block",
                        sample.source.height,
                        report.status,
                        report.apart_bps.unwrap_or_default(),
                        report.delivery_ms.unwrap_or_default(),
                    );
                    false
                });
            }
        }
    }
    println!("\n{equal} equal, {other} not, {} not compared", waiting.len());
    println!("silent for {} ms", watch.silent_ms(support::now_ms()).unwrap_or_default());
    match watch.missed(&chain, 1_000) {
        Some(sample) => println!("the chain's quote changed at block {} and no message came", sample.source.height),
        None => println!("no change of the chain's quote was missed"),
    }
    Ok(())
}
