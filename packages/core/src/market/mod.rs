//! HyperCore prices for more than one market at a time, each with its source. **Testnet only**, as
//! [`el1read`](crate::el1read) is.
//!
//! ```no_run
//! # #[cfg(feature = "native")]
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! use df_elysium_core::market::{Batch, Checks, Consistency, Feed, Pair, Policy, Skew, Symbols};
//! use df_elysium_core::{Client, Network, client::native::Native, utils::Round};
//!
//! let client = Client::reader(Native::new(), Network::Testnet);
//! let mut symbols = Symbols::new(Network::Testnet);
//! client.load_perps(&mut symbols, 0).await?;
//! let pair = Pair::new(symbols.perp("BTC")?.clone(), symbols.perp("HYPE")?.clone())?;
//!
//! let (btc, hype) = (Feed::mark(pair.base()).ok_or("a perp")?, Feed::mark(pair.quote()).ok_or("a perp")?);
//! let view = client.market(&Batch::new(Consistency::SameSource).feeds([btc, hype])).await?;
//! let checks = Checks::new(Policy::new(2_000), Skew::SAME_SOURCE, view.now());
//! let (btc, hype) = (view.get(btc).ok_or("no price")?, view.get(hype).ok_or("no price")?);
//! println!("{} {}", pair.symbol(), pair.rate(btc, hype, &checks, 8, Round::Down)?.rate);
//! # Ok(())
//! # }
//! ```
//!
//! # What can be guaranteed
//!
//! Four things that are easy to take for one another:
//!
//! | | what it means | how to have it |
//! |---|---|---|
//! | same contract execution | one transaction made the reads | reads in one transaction all describe the block's pin, so they are from one HyperCore block |
//! | same Elysium block | the calls ran in one Elysium block | [`Guarantees::same_elysium_block`]; for an `eth_call` it says nothing about the HyperCore block |
//! | same HyperCore block | the prices existed together | [`Consistency::SameSource`] reads every one at one height |
//! | each one fresh | each source is young enough | [`Policy`]; the prices can still be from different blocks |
//!
//! **One `eth_call` is not one HyperCore block.** Near the head a node answers live reads with the data
//! it has at that moment. On testnet on 2026-12-29, 3 of 14 calls had a price that was not the one of the
//! height the same call reported, and in 1 of 16 no single block had all ten prices. This holds for a
//! contract's view function too, when it is called from outside a transaction.
//!
//! # Parts
//!
//! - [`Batch`] and [`View`]: many feeds in few requests, with an error for each feed that failed.
//! - [`Provenance`], [`Policy`], [`Skew`]: a value's source, how old it may be, and how far apart
//!   several may be.
//! - [`Market`], [`Symbols`]: typed ids, names, decimals and rounding.
//! - [`Pair`]: cross rates such as BTC/HYPE.
//! - [`Cache`], [`retrying`]: fewer requests, and waiting after a rate limit.
//! - [`reconcile()`], [`Watch`]: a stream's prices against the chain's.
//!
//! JSON-RPC batches are left out on purpose: Elysium's public node counts every call in one against its
//! limit, so they save nothing there. [`Batch`] makes one `eth_call` for many reads instead.

mod asset;
mod batch;
mod cache;
mod cross;
mod feed;
mod reconcile;
mod retry;
mod source;
mod symbols;

pub use asset::{BadScale, Market, MarketId, PerpIndex, SpotIndex, USDC};
pub use batch::{
    Batch, Consistency, Guarantees, MarketError, NotStrict, NotUsable, Part, View, newest_source, read_batch,
};
pub use cache::Cache;
pub use cross::{Checks, CrossError, ImpliedBook, MAX_PLACES, Pair, ReferenceRate, ratio};
pub use feed::{Feed, FeedError, Quote, Value};
pub use reconcile::{Basis, Observation, Report, Sample, Stamp, Status, Watch, Why, bps, reconcile};
pub use retry::{Backoff, retrying};
pub use source::{Apart, Execution, Now, Origin, Policy, Provenance, Skew, Source, Spread, Unfit};
pub use symbols::{Namespace, NoSymbol, Symbols};
