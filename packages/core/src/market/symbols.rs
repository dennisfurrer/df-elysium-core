//! Markets by name, read from the chain.
//!
//! An index is only good on the network it was read on: BTC is perp 3 on testnet and perp 0 on mainnet,
//! where testnet has SOL.

use std::collections::BTreeMap;

use df_hyperliquid_core::client::Http;

use crate::Network;
use crate::client::rpc::{BlockTag, RpcError};
use crate::client::{Client, Read, ReadError};
use crate::el1read::{gather, perp_asset_info, spot_info, token_info};
use crate::transfer::multicall::Outcome;

use super::asset::{Market, MarketId, PerpIndex, SpotIndex};
use super::batch::MarketError;

/// Which kind of market a name is looked up among. `HYPE` alone could be the perp or a spot pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Namespace {
    /// Perps: `BTC`, and `dex:COIN` on a HIP-3 dex.
    Perp,
    /// Spot pairs: `HYPE/USDC`.
    Spot,
}

/// The markets of one network by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbols {
    network: Network,
    markets: BTreeMap<MarketId, Market>,
    names: BTreeMap<(Namespace, String), Vec<MarketId>>,
}

impl Symbols {
    #[must_use]
    pub fn new(network: Network) -> Symbols {
        Symbols { network, markets: BTreeMap::new(), names: BTreeMap::new() }
    }

    #[must_use]
    pub const fn network(&self) -> Network {
        self.network
    }

    /// Adds a market, or replaces the one with its id.
    pub fn insert(&mut self, market: Market) {
        if let Some(old) = self.markets.remove(&market.id)
            && let Some(ids) = self.names.get_mut(&key(&old))
        {
            ids.retain(|id| *id != old.id);
        }
        self.names.entry(key(&market)).or_default().push(market.id);
        self.markets.insert(market.id, market);
    }

    #[must_use]
    pub fn get(&self, id: MarketId) -> Option<&Market> {
        self.markets.get(&id)
    }

    /// The market with exactly this name, capitals included. Spot tokens can share a name, so a pair's
    /// can be ambiguous: then use the index you mean.
    pub fn find(&self, namespace: Namespace, symbol: &str) -> Result<&Market, NoSymbol> {
        match self.names.get(&(namespace, symbol.to_owned())).map(Vec::as_slice) {
            None | Some([]) => Err(NoSymbol::Unknown(symbol.to_owned())),
            Some([id]) => self.markets.get(id).ok_or_else(|| NoSymbol::Unknown(symbol.to_owned())),
            Some(ids) => Err(NoSymbol::Ambiguous(symbol.to_owned(), ids.to_vec())),
        }
    }

    pub fn perp(&self, symbol: &str) -> Result<&Market, NoSymbol> {
        self.find(Namespace::Perp, symbol)
    }

    pub fn spot(&self, symbol: &str) -> Result<&Market, NoSymbol> {
        self.find(Namespace::Spot, symbol)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.markets.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.markets.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Market> {
        self.markets.values()
    }
}

fn key(market: &Market) -> (Namespace, String) {
    let namespace = match market.id {
        MarketId::Perp(_) => Namespace::Perp,
        MarketId::Spot(_) => Namespace::Spot,
    };
    (namespace, market.symbol.clone())
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NoSymbol {
    #[error("no market is named {0}")]
    Unknown(String),
    #[error("{0} is the name of several markets: {1:?}")]
    Ambiguous(String, Vec<MarketId>),
}

/// How many names are asked for at a time. An answer has about 300 bytes, and a request at most
/// [`MAX_GATHERED`](crate::el1read::MAX_GATHERED).
const NAMES: u32 = 64;

/// Whether the node refused a request for the size of its answer.
fn too_long(error: &ReadError) -> bool {
    matches!(error, ReadError::Rpc(RpcError::Node { error, .. }) if error.message.contains("max code size"))
}

/// The answers to `reads` in order, `None` for each the chain refused. A request whose answer is too
/// long, as for tokens with many pairs, is made again in halves.
async fn all<T, H: Http, S>(client: &Client<H, S>, reads: &[Read<T>]) -> Result<Vec<Option<T>>, MarketError> {
    let mut answers = Vec::with_capacity(reads.len());
    let mut waiting: Vec<&[Read<T>]> = reads.chunks(NAMES as usize).rev().collect();
    while let Some(some) = waiting.pop() {
        let gathered = gather(some.iter().map(|read| &read.call)).ok_or(MarketError::Short)?;
        let outcomes: Vec<Outcome> = match gathered.on(client.rpc(), BlockTag::Latest).await {
            Err(error) if too_long(&error) && some.len() > 1 => {
                let (first, second) = some.split_at(some.len() / 2);
                waiting.extend([second, first]);
                continue;
            }
            answered => answered?,
        };
        if outcomes.len() != some.len() {
            return Err(MarketError::Short);
        }
        for (read, outcome) in some.iter().zip(outcomes) {
            answers.push(match outcome.success {
                true => Some(read.decode(&outcome.data).map_err(ReadError::from)?),
                false => None,
            });
        }
    }
    Ok(answers)
}

impl<H: Http, S> Client<H, S> {
    /// Every perp of a dex, 0 being HyperCore's own, into `symbols`: 64 a request, until a request
    /// comes back with an index that has no perp. Gives how many it found. An index the node refused in
    /// the middle is an error, [`MarketError::Gap`], and `symbols` may then have a part of them.
    pub async fn load_perps(&self, symbols: &mut Symbols, dex: u32) -> Result<usize, MarketError> {
        let (mut found, mut index) = (0, 0u32);
        loop {
            let ids: Vec<PerpIndex> = (index..index + NAMES).filter_map(|index| PerpIndex::new(dex, index)).collect();
            let reads: Vec<_> = ids.iter().map(|id| perp_asset_info(id.id())).collect();
            let answers = all(self, &reads).await?;
            let whole = ids.len() == NAMES as usize && answers.iter().all(Option::is_some);
            if let Some(end) = answers.iter().position(Option::is_none)
                && answers[end..].iter().any(Option::is_some)
            {
                return Err(MarketError::Gap(index + u32::try_from(end).unwrap_or(0)));
            }
            for (id, info) in ids.into_iter().zip(answers) {
                let Some(info) = info else { continue };
                if let Some(market) = Market::perp(id, info.coin, info.sz_decimals) {
                    symbols.insert(market);
                    found += 1;
                }
            }
            if !whole {
                return Ok(found);
            }
            index += NAMES;
        }
    }

    /// These spot pairs, named by their tokens, into `symbols`. Gives how many it found.
    pub async fn load_spot(&self, symbols: &mut Symbols, pairs: &[SpotIndex]) -> Result<usize, MarketError> {
        let reads: Vec<_> = pairs.iter().map(|pair| spot_info(pair.id())).collect();
        let infos: Vec<_> =
            pairs.iter().zip(all(self, &reads).await?).filter_map(|(id, info)| Some((*id, info?))).collect();
        let mut tokens: Vec<u32> =
            infos.iter().flat_map(|(_, info)| info.tokens).filter_map(|token| u32::try_from(token).ok()).collect();
        tokens.sort_unstable();
        tokens.dedup();
        let reads: Vec<_> = tokens.iter().map(|token| token_info(*token)).collect();
        let known: BTreeMap<u32, _> =
            tokens.iter().zip(all(self, &reads).await?).filter_map(|(token, info)| Some((*token, info?))).collect();
        let mut found = 0;
        for (id, info) in infos {
            let [Ok(base), Ok(quote)] = info.tokens.map(u32::try_from) else { continue };
            let (Some(a), Some(b)) = (known.get(&base), known.get(&quote)) else { continue };
            if let Some(market) = Market::spot(id, format!("{}/{}", a.name, b.name), a.sz_decimals, quote) {
                symbols.insert(market);
                found += 1;
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
#[path = "tests/symbols.rs"]
mod tests;
