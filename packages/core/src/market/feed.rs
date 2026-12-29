//! What can be read for a market, and the value that comes back with its source.

use crate::client::Read;
use crate::client::rpc::CallRequest;
use crate::el1read::{self, Refusal};
use crate::transfer::multicall::Outcome;

use super::asset::{Market, MarketId, PerpIndex, SpotIndex};
use super::source::Provenance;

/// One price of one market.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Feed {
    /// A perp's mark price: what HyperCore values positions and liquidates with.
    Mark(PerpIndex),
    /// A perp's oracle price: what funding is worked out from.
    Oracle(PerpIndex),
    /// A spot pair's price.
    Spot(SpotIndex),
    /// The best bid and ask.
    Bbo(MarketId),
}

impl Feed {
    /// `market`'s mark price; `None` for a spot pair.
    #[must_use]
    pub const fn mark(market: &Market) -> Option<Feed> {
        match market.id {
            MarketId::Perp(perp) => Some(Feed::Mark(perp)),
            MarketId::Spot(_) => None,
        }
    }

    /// `market`'s oracle price; `None` for a spot pair.
    #[must_use]
    pub const fn oracle(market: &Market) -> Option<Feed> {
        match market.id {
            MarketId::Perp(perp) => Some(Feed::Oracle(perp)),
            MarketId::Spot(_) => None,
        }
    }

    #[must_use]
    pub const fn market(self) -> MarketId {
        match self {
            Feed::Mark(perp) | Feed::Oracle(perp) => MarketId::Perp(perp),
            Feed::Spot(spot) => MarketId::Spot(spot),
            Feed::Bbo(market) => market,
        }
    }

    /// The live read, as a contract makes it. In a transaction it describes the block's pin; an
    /// `eth_call` does not say which HyperCore block it used.
    #[must_use]
    pub fn live(self) -> CallRequest {
        match self {
            Feed::Mark(perp) => el1read::mark_px(perp.id()).call,
            Feed::Oracle(perp) => el1read::oracle_px(perp.id()).call,
            Feed::Spot(spot) => el1read::spot_px(spot.id()).call,
            Feed::Bbo(market) => el1read::bbo(asset(market)).call,
        }
    }

    /// The read at HyperCore block `height`, one of the latest [`HEIGHTS`](el1read::HEIGHTS).
    #[must_use]
    pub fn at(self, height: u64) -> CallRequest {
        match self {
            Feed::Mark(perp) => el1read::mark_px_at(perp.id(), height).call,
            Feed::Oracle(perp) => el1read::oracle_px_at(perp.id(), height).call,
            Feed::Spot(spot) => el1read::spot_px_at(spot.id(), height).call,
            Feed::Bbo(market) => el1read::bbo_at(asset(market), height).call,
        }
    }

    /// What the read answered. `pinned` says whether it was [`at`](Feed::at) a height.
    pub(super) fn decode(self, outcome: &Outcome, pinned: bool) -> Result<Value, FeedError> {
        if !outcome.success {
            return Err(match Refusal::decode(&outcome.data) {
                Some(refusal) => FeedError::Refused(refusal),
                None => FeedError::Rejected,
            });
        }
        let price = |live: Read<u64>, at: Read<u64>| if pinned { at } else { live }.decode(&outcome.data);
        let value = match self {
            Feed::Mark(_) => price(el1read::mark_px(0), el1read::mark_px_at(0, 0)).map(Value::Price),
            Feed::Oracle(_) => price(el1read::oracle_px(0), el1read::oracle_px_at(0, 0)).map(Value::Price),
            Feed::Spot(_) => price(el1read::spot_px(0), el1read::spot_px_at(0, 0)).map(Value::Price),
            Feed::Bbo(_) => if pinned { el1read::bbo_at(0, 0) } else { el1read::bbo(0) }
                .decode(&outcome.data)
                .map(|book| Value::Book { bid: book.bid, ask: book.ask }),
        };
        match value.map_err(|error| FeedError::Unreadable(error.to_string()))? {
            Value::Price(0) => Err(FeedError::Zero),
            value => Ok(value),
        }
    }
}

/// Every id a [`MarketId`] can hold has an asset id; the fallback is one no market has.
fn asset(market: MarketId) -> u32 {
    market.asset().map_or(u32::MAX, |asset| asset.id())
}

/// What a feed answered, as the market's integers ([`Market::price`](super::Market::price)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Value {
    Price(u64),
    /// A side is 0 when nobody quotes it.
    Book {
        bid: u64,
        ask: u64,
    },
}

impl Value {
    /// The price of a feed that has one.
    #[must_use]
    pub const fn price(self) -> Option<u64> {
        match self {
            Value::Price(price) => Some(price),
            Value::Book { .. } => None,
        }
    }

    /// The bid and ask of a book with both sides.
    #[must_use]
    pub const fn book(self) -> Option<(u64, u64)> {
        match self {
            Value::Book { bid, ask } if bid > 0 && ask > 0 => Some((bid, ask)),
            _ => None,
        }
    }
}

/// A value and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Quote {
    pub feed: Feed,
    pub value: Value,
    pub provenance: Provenance,
}

/// Why one feed of a batch has no value. The others are not affected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FeedError {
    /// EL1Read said why. [`Refusal::Unavailable`] with reason 2 for a read at a height means that the
    /// height is too old, or not there yet.
    #[error("EL1Read refused it: {0:?}")]
    Refused(Refusal),
    /// It reverted without a reason, as a read of a market that does not exist does.
    #[error("the read reverted without a reason, as for a market that does not exist")]
    Rejected,
    /// A price of 0 is no price.
    #[error("the price is 0")]
    Zero,
    #[error("the answer could not be read: {0}")]
    Unreadable(String),
}
