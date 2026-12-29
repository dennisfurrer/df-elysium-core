//! Values kept between requests, given out only while they pass the caller's [`Policy`].

use std::collections::BTreeMap;

use super::batch::{Batch, View};
use super::feed::{Feed, Quote};
use super::source::{Now, Policy};

/// The newest value of each feed. There is no lifetime to set: whether a value will do is decided at
/// each use, by the age of its HyperCore block, not by when it was fetched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cache {
    quotes: BTreeMap<Feed, Quote>,
}

impl Cache {
    #[must_use]
    pub fn new() -> Cache {
        Cache::default()
    }

    /// Keeps the view's values, but for those older than what it has. A value without a source is not
    /// kept: nothing could say later how old it is.
    pub fn keep(&mut self, view: &View) {
        for quote in view.quotes() {
            let Some(source) = quote.provenance.origin.source() else { continue };
            let older = self.quotes.get(&quote.feed).and_then(|held| held.provenance.origin.source()).is_some_and(
                // After a reset of the epoch, heights start over.
                |held| held.epoch == source.epoch && held.height > source.height,
            );
            if !older {
                self.quotes.insert(quote.feed, *quote);
            }
        }
    }

    /// The value of `feed`, if it passes `policy` at `now`.
    #[must_use]
    pub fn get(&self, feed: Feed, policy: &Policy, now: Now) -> Option<&Quote> {
        self.quotes.get(&feed).filter(|quote| policy.check(quote.provenance.origin, now).is_ok())
    }

    /// `batch` without the feeds that [`get`](Cache::get) answers. The values it leaves out are from
    /// other HyperCore blocks than the ones it will read: [`Skew`](super::Skew) checks a mix.
    #[must_use]
    pub fn missing(&self, batch: &Batch, policy: &Policy, now: Now) -> Batch {
        let need = batch.asked().iter().copied().filter(|feed| self.get(*feed, policy, now).is_none());
        Batch::new(batch.consistency()).feeds(need)
    }

    pub fn clear(&mut self) {
        self.quotes.clear();
    }
}

#[cfg(test)]
#[path = "tests/cache.rs"]
mod tests;
