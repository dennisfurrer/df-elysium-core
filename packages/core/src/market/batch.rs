//! Many feeds in few requests, with what can be said of their consistency.

use std::collections::BTreeSet;

use df_hyperliquid_core::client::Http;

use crate::client::rpc::{BlockTag, Rpc};
use crate::client::{Client, Read, ReadError};
use crate::el1read::{
    AccessPlan, Condition, Health, MAX_HEAVY_READS_PER_CALL, MAX_LIVE_READS_PER_CALL, block_time_ms, gather, health,
};
use crate::nitro::sys::arb_block_number;
use crate::transfer::multicall::Outcome;

use super::asset::{MarketId, PerpIndex, SpotIndex};
use super::feed::{Feed, FeedError, Quote};
use super::source::{Apart, Execution, Now, Origin, Policy, Provenance, Skew, Source, Spread, Unfit};

/// Which HyperCore block a batch reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Consistency {
    /// Every value from the newest block, which is asked for first: one more request.
    SameSource,
    /// Every value from this block, one of the latest 100. The [`View::newest`] of the last answer
    /// saves [`SameSource`](Consistency::SameSource)'s extra request.
    At(Source),
    /// Whatever the node has when each read runs, in the fewest requests. The values can be from
    /// different blocks, even within one request.
    Live,
}

/// Feeds to read together. A feed asked for twice is read once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    feeds: Vec<Feed>,
    consistency: Consistency,
}

impl Batch {
    #[must_use]
    pub fn new(consistency: Consistency) -> Batch {
        Batch { feeds: Vec::new(), consistency }
    }

    #[must_use]
    pub fn feed(mut self, feed: Feed) -> Batch {
        if !self.feeds.contains(&feed) {
            self.feeds.push(feed);
        }
        self
    }

    #[must_use]
    pub fn feeds(self, feeds: impl IntoIterator<Item = Feed>) -> Batch {
        let mut seen: BTreeSet<Feed> = self.feeds.iter().copied().collect();
        let mut batch = self;
        batch.feeds.extend(feeds.into_iter().filter(|feed| seen.insert(*feed)));
        batch
    }

    #[must_use]
    pub fn mark(self, perp: PerpIndex) -> Batch {
        self.feed(Feed::Mark(perp))
    }

    #[must_use]
    pub fn oracle(self, perp: PerpIndex) -> Batch {
        self.feed(Feed::Oracle(perp))
    }

    #[must_use]
    pub fn spot(self, spot: SpotIndex) -> Batch {
        self.feed(Feed::Spot(spot))
    }

    #[must_use]
    pub fn bbo(self, market: MarketId) -> Batch {
        self.feed(Feed::Bbo(market))
    }

    #[must_use]
    pub fn asked(&self) -> &[Feed] {
        &self.feeds
    }

    #[must_use]
    pub const fn consistency(&self) -> Consistency {
        self.consistency
    }

    /// What a transaction declares when its contract makes these reads live, as contracts do. A read
    /// at a height cannot be declared ahead for the block's own pin, which is not known before.
    #[must_use]
    pub fn access_plan(&self) -> AccessPlan {
        self.feeds.iter().fold(AccessPlan::new(), |plan, feed| plan.call(&feed.live()))
    }

    /// The requests that read the feeds, at `source` or live, for a program that sends them its own
    /// way. They do not depend on each other, so they can go out at the same time.
    #[must_use]
    pub fn parts(&self, source: Option<Source>) -> Vec<Part> {
        let most = if source.is_some() { MAX_HEAVY_READS_PER_CALL } else { MAX_LIVE_READS_PER_CALL };
        self.feeds.chunks(most).filter_map(|feeds| Part::new(feeds.to_vec(), source)).collect()
    }
}

/// One request of a [`Batch`]: the state of the data and the Elysium block, then the feeds.
#[derive(Debug, Clone)]
pub struct Part {
    pub read: Read<Vec<Outcome>>,
    feeds: Vec<Feed>,
    source: Option<Source>,
}

impl Part {
    /// `None` cannot happen: a part of at most 128 feeds always fits.
    fn new(feeds: Vec<Feed>, source: Option<Source>) -> Option<Part> {
        let mut calls = vec![health().call, arb_block_number().call, block_time_ms().call];
        calls.extend(feeds.iter().map(|feed| match source {
            Some(source) => feed.at(source.height),
            None => feed.live(),
        }));
        Some(Part { read: gather(&calls)?, feeds, source })
    }

    /// What the request answered, as a view of its own feeds. [`View::join`] puts parts together.
    pub fn view(&self, outcomes: &[Outcome]) -> Result<View, MarketError> {
        let [state, block, time, values @ ..] = outcomes else { return Err(MarketError::Short) };
        if values.len() != self.feeds.len() {
            return Err(MarketError::Short);
        }
        let unreadable = |error: df_hyperliquid_core::client::evm::abi::AbiError| MarketError::Read(error.into());
        let health = health().decode(&state.data).map_err(unreadable)?;
        let block = arb_block_number().decode(&block.data).map_err(unreadable)?;
        let time_ms = block_time_ms().decode(&time.data).map_err(unreadable)?;
        let execution = Execution { block, time_ms };
        let newest = newest(&health);
        let origin = match (self.source, newest) {
            (Some(source), _) => Origin::Pinned(source),
            (None, Some(source)) => Origin::Reported(source),
            (None, None) => Origin::Missing,
        };
        let provenance = Provenance { origin, execution: Some(execution), observed_ms: None };
        let answers = self
            .feeds
            .iter()
            .zip(values)
            .map(|(feed, outcome)| {
                let value = feed.decode(outcome, self.source.is_some());
                (*feed, value.map(|value| Quote { feed: *feed, value, provenance }))
            })
            .collect();
        Ok(View { answers, health, newest, executions: vec![execution], requests: 1 })
    }
}

fn newest(health: &Health) -> Option<Source> {
    let known = health.core_height > 0 && health.core_time_ms > 0;
    known.then_some(Source { height: health.core_height, time_ms: health.core_time_ms, epoch: Some(health.epoch) })
}

/// What a [`Batch`] answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    answers: Vec<(Feed, Result<Quote, FeedError>)>,
    /// The state of the HyperCore data, from the last request.
    pub health: Health,
    /// The newest HyperCore block, from the last request. `None` when nothing is pinned.
    pub newest: Option<Source>,
    executions: Vec<Execution>,
    requests: usize,
}

/// Which guarantees the values of a [`View`] have. They are separate: none follows from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Guarantees {
    /// One `eth_call` read them all. It does not mean one HyperCore block.
    pub same_call: bool,
    /// The calls ran in one Elysium block. Nor does this.
    pub same_elysium_block: bool,
    /// Every value was read at one and the same HyperCore block.
    pub same_source: bool,
}

#[cfg(test)]
impl View {
    /// A view of these values, for other modules' tests.
    pub(super) fn of(quotes: Vec<Quote>) -> View {
        let answer = [0u8; 256];
        let health = health().decode(&answer).unwrap();
        let answers = quotes.into_iter().map(|quote| (quote.feed, Ok(quote))).collect();
        View { answers, health, newest: None, executions: Vec::new(), requests: 0 }
    }
}

impl View {
    /// Every feed asked for and its answer, in order.
    pub fn answers(&self) -> &[(Feed, Result<Quote, FeedError>)] {
        &self.answers
    }

    /// The value of `feed`; `None` when it failed or was not asked for.
    #[must_use]
    pub fn get(&self, feed: Feed) -> Option<&Quote> {
        self.answers.iter().find(|(one, _)| *one == feed).and_then(|(_, answer)| answer.as_ref().ok())
    }

    pub fn quotes(&self) -> impl Iterator<Item = &Quote> {
        self.answers.iter().filter_map(|(_, answer)| answer.as_ref().ok())
    }

    pub fn failures(&self) -> impl Iterator<Item = (Feed, &FeedError)> {
        self.answers.iter().filter_map(|(feed, answer)| answer.as_ref().err().map(|error| (*feed, error)))
    }

    /// How many requests it took.
    #[must_use]
    pub const fn requests(&self) -> usize {
        self.requests
    }

    /// The Elysium block's time and the newest HyperCore block, to check freshness without a clock of
    /// your own. It says how fresh the data was when the call ran, not how old the answer is by now.
    #[must_use]
    pub fn now(&self) -> Now {
        let time_ms = self.executions.iter().map(|one| one.time_ms).max().unwrap_or_default();
        Now { time_ms, newest: self.newest }
    }

    /// The same view with the program's time of receipt on every value.
    #[must_use]
    pub fn observed_at(mut self, ms: u64) -> View {
        for (_, answer) in &mut self.answers {
            if let Ok(quote) = answer {
                quote.provenance.observed_ms = Some(ms);
            }
        }
        self
    }

    #[must_use]
    pub fn guarantees(&self) -> Guarantees {
        let same_block = self.executions.windows(2).all(|pair| pair[0].block == pair[1].block);
        Guarantees {
            same_call: self.executions.len() == 1,
            same_elysium_block: same_block,
            same_source: self.spread().is_ok_and(|spread| spread.same_source()),
        }
    }

    /// How far apart the sources of its values are.
    pub fn spread(&self) -> Result<Spread, Apart> {
        Spread::of(self.quotes().map(|quote| quote.provenance.origin))
    }

    /// Strict: every feed has a value, the data is live, every value passes `policy` at `now`, and all
    /// are within `skew` of each other.
    pub fn strict(&self, policy: &Policy, skew: &Skew, now: Now) -> Result<Vec<&Quote>, NotStrict> {
        if self.health.status != Condition::Live {
            return Err(NotStrict::NotLive(self.health.status));
        }
        if let Some((feed, error)) = self.failures().next() {
            return Err(NotStrict::Failed(feed, error.clone()));
        }
        let quotes: Vec<&Quote> = self.quotes().collect();
        for quote in &quotes {
            policy.check(quote.provenance.origin, now).map_err(|unfit| NotStrict::Unfit(quote.feed, unfit))?;
        }
        skew.check(quotes.iter().map(|quote| quote.provenance.origin))?;
        Ok(quotes)
    }

    /// Best effort: the values that pass `policy` at `now`, and why each other feed did not. It does
    /// not look at [`View::health`], nor at how far apart the values are.
    #[must_use]
    pub fn best_effort(&self, policy: &Policy, now: Now) -> (Vec<&Quote>, Vec<(Feed, NotUsable)>) {
        let (mut usable, mut rest) = (Vec::new(), Vec::new());
        for (feed, answer) in &self.answers {
            match answer {
                Err(error) => rest.push((*feed, NotUsable::Failed(error.clone()))),
                Ok(quote) => match policy.check(quote.provenance.origin, now) {
                    Ok(()) => usable.push(quote),
                    Err(unfit) => rest.push((*feed, NotUsable::Unfit(unfit))),
                },
            }
        }
        (usable, rest)
    }

    /// The two views as one: `other`'s feeds after this one's, and `other`'s state of the data.
    #[must_use]
    pub fn join(mut self, other: View) -> View {
        self.answers.extend(other.answers);
        self.executions.extend(other.executions);
        View { health: other.health, newest: other.newest, requests: self.requests + other.requests, ..self }
    }
}

/// Why a view does not pass [`View::strict`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NotStrict {
    #[error("the HyperCore data is {0:?}")]
    NotLive(Condition),
    #[error("{0:?}: {1}")]
    Failed(Feed, FeedError),
    #[error("{0:?}: {1}")]
    Unfit(Feed, Unfit),
    #[error(transparent)]
    Apart(#[from] Apart),
}

/// Why [`View::best_effort`] left a feed out.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NotUsable {
    #[error(transparent)]
    Failed(FeedError),
    #[error(transparent)]
    Unfit(Unfit),
}

/// Why a batch has no view at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MarketError {
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error("no HyperCore block is pinned")]
    NoSource,
    /// The node did not answer for this perp index, but did for later ones. Try again.
    #[error("the node answered nothing for perp {0} of the dex, but did for later ones")]
    Gap(u32),
    #[error("the batch has no feeds")]
    Empty,
    #[error("the node answered fewer calls than it was asked")]
    Short,
}

/// The newest HyperCore block, in one request.
pub async fn newest_source<H: Http>(rpc: &Rpc<H>) -> Result<Source, MarketError> {
    let health = health().on(rpc, BlockTag::Latest).await?;
    newest(&health).ok_or(MarketError::NoSource)
}

/// Reads `batch`, one request after the other. Nothing is retried ([`super::retrying`] does that) and
/// a failed request fails the batch.
pub async fn read_batch<H: Http>(rpc: &Rpc<H>, batch: &Batch) -> Result<View, MarketError> {
    let mut asked = 0;
    let source = match batch.consistency {
        _ if batch.feeds.is_empty() => return Err(MarketError::Empty),
        Consistency::Live => None,
        Consistency::At(source) => Some(source),
        Consistency::SameSource => {
            asked = 1;
            Some(newest_source(rpc).await?)
        }
    };
    let mut whole: Option<View> = None;
    for part in batch.parts(source) {
        let view = part.view(&part.read.on(rpc, BlockTag::Latest).await?)?;
        whole = Some(match whole {
            Some(before) => before.join(view),
            None => view,
        });
    }
    let mut view = whole.ok_or(MarketError::Empty)?;
    view.requests += asked;
    Ok(view)
}

impl<H: Http, S> Client<H, S> {
    /// Reads a [`Batch`] of HyperCore prices.
    pub async fn market(&self, batch: &Batch) -> Result<View, MarketError> {
        read_batch(self.rpc(), batch).await
    }
}

#[cfg(test)]
#[path = "tests/batch.rs"]
mod tests;
