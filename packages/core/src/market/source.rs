//! Where a price came from, and whether that is good enough: [`Provenance`], [`Policy`] and [`Skew`].

/// A HyperCore block: the authoritative source of a price.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Source {
    pub height: u64,
    /// The block's own time, unix milliseconds.
    pub time_ms: u64,
    /// Which run of heights it belongs to; heights of two epochs do not compare. `None` when the
    /// answer did not say.
    pub epoch: Option<u64>,
}

/// The Elysium block a call ran in. It says nothing about how old the HyperCore data is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Execution {
    pub block: u64,
    /// Elysium's block time, unix milliseconds.
    pub time_ms: u64,
}

/// What is known of a value's HyperCore block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The value was read at this block, so it is that block's.
    Pinned(Source),
    /// The same call reported this block, but a live read does not say which one it used. On testnet
    /// the value was sometimes a few blocks newer.
    Reported(Source),
    /// Nothing is known.
    Missing,
}

impl Origin {
    /// The block, pinned or reported.
    #[must_use]
    pub const fn source(self) -> Option<Source> {
        match self {
            Origin::Pinned(source) | Origin::Reported(source) => Some(source),
            Origin::Missing => None,
        }
    }

    /// The block, only if the value is known to be from it.
    #[must_use]
    pub const fn pinned(self) -> Option<Source> {
        match self {
            Origin::Pinned(source) => Some(source),
            Origin::Reported(_) | Origin::Missing => None,
        }
    }
}

/// A value's three times, kept apart: when HyperCore made it, when Elysium ran the call, and when this
/// program got the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Provenance {
    pub origin: Origin,
    pub execution: Option<Execution>,
    /// When the program got the answer by its own clock, unix milliseconds. No check here uses it.
    pub observed_ms: Option<u64>,
}

/// What a check compares a source with. The time has to be a clock that keeps going while HyperCore
/// data stops: this program's, or the Elysium block's ([`Execution::time_ms`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Now {
    pub time_ms: u64,
    /// The newest HyperCore block known, for [`Policy::max_blocks`].
    pub newest: Option<Source>,
}

impl Now {
    #[must_use]
    pub const fn at(time_ms: u64) -> Now {
        Now { time_ms, newest: None }
    }

    #[must_use]
    pub const fn with_newest(self, newest: Source) -> Now {
        Now { newest: Some(newest), ..self }
    }
}

/// How fresh a value has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Policy {
    /// The most time between the source block and now, in milliseconds.
    pub max_age_ms: u64,
    /// The most HyperCore blocks between the source and the newest one known. `None` does not check.
    pub max_blocks: Option<u64>,
    /// How far the source may be ahead of now, for clocks that differ.
    pub max_ahead_ms: u64,
    /// Whether only a value read at a known block will do ([`Origin::Pinned`]).
    pub pinned: bool,
    /// Whether a value with no source passes. Its age stays unknown.
    pub allow_missing: bool,
}

impl Policy {
    /// At most `max_age_ms` old, with a source, and no more than a second ahead of now.
    #[must_use]
    pub const fn new(max_age_ms: u64) -> Policy {
        Policy { max_age_ms, max_blocks: None, max_ahead_ms: 1_000, pinned: false, allow_missing: false }
    }

    #[must_use]
    pub const fn max_blocks(self, blocks: u64) -> Policy {
        Policy { max_blocks: Some(blocks), ..self }
    }

    #[must_use]
    pub const fn max_ahead_ms(self, ms: u64) -> Policy {
        Policy { max_ahead_ms: ms, ..self }
    }

    #[must_use]
    pub const fn pinned(self) -> Policy {
        Policy { pinned: true, ..self }
    }

    #[must_use]
    pub const fn allow_missing(self) -> Policy {
        Policy { allow_missing: true, ..self }
    }

    /// Whether a value from `origin` passes at `now`.
    pub fn check(&self, origin: Origin, now: Now) -> Result<(), Unfit> {
        let Some(source) = origin.source() else {
            return if self.allow_missing { Ok(()) } else { Err(Unfit::Missing) };
        };
        if self.pinned && origin.pinned().is_none() {
            return Err(Unfit::NotPinned);
        }
        if source.height == 0 || source.time_ms == 0 {
            return Err(Unfit::Invalid);
        }
        let ahead_ms = source.time_ms.saturating_sub(now.time_ms);
        if ahead_ms > self.max_ahead_ms {
            return Err(Unfit::Ahead { ahead_ms, max_ms: self.max_ahead_ms });
        }
        let age_ms = now.time_ms.saturating_sub(source.time_ms);
        if age_ms > self.max_age_ms {
            return Err(Unfit::Old { age_ms, max_ms: self.max_age_ms });
        }
        if let Some(max) = self.max_blocks {
            let newest = now.newest.ok_or(Unfit::NewestUnknown)?;
            if epochs_differ(source, newest) {
                return Err(Unfit::OtherEpoch);
            }
            let blocks = newest.height.saturating_sub(source.height);
            if blocks > max {
                return Err(Unfit::Behind { blocks, max });
            }
        }
        Ok(())
    }
}

/// Why a value's source does not pass a [`Policy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Unfit {
    #[error("the value has no HyperCore block")]
    Missing,
    #[error("the value was read live, so its HyperCore block is not certain")]
    NotPinned,
    #[error("the source has height or time 0")]
    Invalid,
    #[error("the source is {age_ms} ms old; the most is {max_ms}")]
    Old { age_ms: u64, max_ms: u64 },
    #[error("the source is {ahead_ms} ms ahead of the clock; the most is {max_ms}")]
    Ahead { ahead_ms: u64, max_ms: u64 },
    #[error("the source is {blocks} HyperCore blocks behind; the most is {max}")]
    Behind { blocks: u64, max: u64 },
    #[error("a block limit was asked for, but the newest HyperCore block is not known")]
    NewestUnknown,
    #[error("the source is from another epoch, so heights do not compare")]
    OtherEpoch,
}

fn epochs_differ(a: Source, b: Source) -> bool {
    matches!((a.epoch, b.epoch), (Some(a), Some(b)) if a != b)
}

/// How far apart the sources of several values are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Spread {
    pub blocks: u64,
    pub ms: u64,
    /// Whether every value was read at its block. If not, the distances are between the blocks the
    /// calls reported, and the values can be further apart.
    pub proven: bool,
}

impl Spread {
    /// The spread of `origins`. An empty list has none.
    pub fn of(origins: impl IntoIterator<Item = Origin>) -> Result<Spread, Apart> {
        let mut proven = true;
        let mut sources = Vec::new();
        for origin in origins {
            proven &= origin.pinned().is_some();
            sources.push(origin.source().ok_or(Apart::Unknown)?);
        }
        let Some(first) = sources.first().copied() else { return Ok(Spread { blocks: 0, ms: 0, proven: true }) };
        // An unknown epoch does not differ from any, so every pair counts, not only pairs with the first.
        let epochs: Vec<u64> = sources.iter().filter_map(|source| source.epoch).collect();
        if epochs.windows(2).any(|pair| pair[0] != pair[1]) {
            return Err(Apart::OtherEpoch);
        }
        let (mut low, mut high) = (first, first);
        for source in sources {
            low.height = low.height.min(source.height);
            high.height = high.height.max(source.height);
            low.time_ms = low.time_ms.min(source.time_ms);
            high.time_ms = high.time_ms.max(source.time_ms);
        }
        Ok(Spread { blocks: high.height - low.height, ms: high.time_ms - low.time_ms, proven })
    }

    /// Whether every value is known to be from one and the same HyperCore block.
    #[must_use]
    pub const fn same_source(&self) -> bool {
        self.proven && self.blocks == 0 && self.ms == 0
    }
}

/// How far apart the sources of values used together may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Skew {
    pub max_blocks: u64,
    pub max_ms: u64,
    /// Whether every value must have been read at a known block.
    pub proven: bool,
}

impl Skew {
    /// One HyperCore block, proven.
    pub const SAME_SOURCE: Skew = Skew { max_blocks: 0, max_ms: 0, proven: true };

    /// Blocks at most this far apart, and live values allowed: then the limit holds for the blocks the
    /// calls reported, not for the values.
    #[must_use]
    pub const fn within(max_blocks: u64, max_ms: u64) -> Skew {
        Skew { max_blocks, max_ms, proven: false }
    }

    /// The same limit, for values read at a known block only.
    #[must_use]
    pub const fn proven(self) -> Skew {
        Skew { proven: true, ..self }
    }

    /// The spread of `origins`, if it is within the limit.
    pub fn check(&self, origins: impl IntoIterator<Item = Origin>) -> Result<Spread, Apart> {
        let spread = Spread::of(origins)?;
        if self.proven && !spread.proven {
            return Err(Apart::NotProven);
        }
        if spread.blocks > self.max_blocks || spread.ms > self.max_ms {
            return Err(Apart::TooFar { blocks: spread.blocks, ms: spread.ms });
        }
        Ok(spread)
    }
}

/// Why values do not belong together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Apart {
    #[error("a value has no HyperCore block")]
    Unknown,
    #[error("a value was read live, so its HyperCore block is not certain")]
    NotProven,
    #[error("the values are from different epochs")]
    OtherEpoch,
    #[error("the values are {blocks} HyperCore blocks and {ms} ms apart")]
    TooFar { blocks: u64, ms: u64 },
}

#[cfg(test)]
#[path = "tests/source.rs"]
mod tests;
