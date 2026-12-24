//! `status()` at `0xe15` with the names Kinetiq publishes. [`status`](super::status()) gives the same
//! eight numbers under the names this crate gave them before they were published.

use crate::client::Read;
use crate::client::read::Fields;

use super::{STATUS, STATUS_METHOD};

/// Whether the HyperCore data can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Condition {
    /// 0: no outage reported, and the data is younger than the chain's lag limit.
    Live,
    /// 1: older than the lag limit, 2,000 ms by default.
    Lagging,
    /// 2: an outage was reported: [`Reason::Stale`] or [`Reason::Unavailable`].
    Down,
    /// 3: HyperCore is halted for an upgrade.
    Halted,
    /// Any other value. Treat it as unusable.
    Other(u8),
}

impl Condition {
    #[must_use]
    pub const fn from_code(code: u8) -> Condition {
        match code {
            0 => Condition::Live,
            1 => Condition::Lagging,
            2 => Condition::Down,
            3 => Condition::Halted,
            other => Condition::Other(other),
        }
    }

    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Condition::Live => 0,
            Condition::Lagging => 1,
            Condition::Down => 2,
            Condition::Halted => 3,
            Condition::Other(other) => other,
        }
    }
}

/// The outage that was reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Reason {
    /// 0
    None,
    /// 1: HyperCore halted for an upgrade.
    Upgrade,
    /// 2: the data stopped moving.
    Stale,
    /// 3: the reads are unavailable.
    Unavailable,
    /// Any other value.
    Other(u8),
}

impl Reason {
    #[must_use]
    pub const fn from_code(code: u8) -> Reason {
        match code {
            0 => Reason::None,
            1 => Reason::Upgrade,
            2 => Reason::Stale,
            3 => Reason::Unavailable,
            other => Reason::Other(other),
        }
    }

    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Reason::None => 0,
            Reason::Upgrade => 1,
            Reason::Stale => 2,
            Reason::Unavailable => 3,
            Reason::Other(other) => other,
        }
    }
}

/// The state of the HyperCore data at a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Health {
    pub status: Condition,
    pub reason: Reason,
    /// Elysium time in unix seconds: when `reason` last changed, back to none included. Going from
    /// lagging to live does not change it.
    pub since: u64,
    /// The HyperCore block of the latest pin; `0` when there is none.
    pub core_height: u64,
    /// Its time, unix milliseconds.
    pub core_time_ms: u64,
    /// Elysium blocks since that pin.
    pub blocks_since_pin: u64,
    /// The data's age in milliseconds.
    pub core_age_ms: u64,
    /// Which run of heights it belongs to ([`Snapshot::epoch`](super::Snapshot)).
    pub epoch: u64,
}

impl Health {
    /// Whether to act on the data: live, with a pin, and at most `max_age_ms` old.
    #[must_use]
    pub fn is_live(&self, max_age_ms: u64) -> bool {
        self.status == Condition::Live && self.core_height > 0 && self.core_age_ms <= max_age_ms
    }
}

/// `status()` at [`STATUS`]. It never reverts.
#[must_use]
pub fn health() -> Read<Health> {
    Read::new(STATUS, &STATUS_METHOD, &[], |answer| {
        let tokens = STATUS_METHOD.answer(answer)?;
        let mut words = Fields::of("status", &tokens);
        // The method is declared with whole words, so a code past `u8` is kept as the highest.
        let mut code = || words.u64().map(|code| u8::try_from(code).unwrap_or(u8::MAX));
        let (status, reason) = (Condition::from_code(code()?), Reason::from_code(code()?));
        Ok(Health {
            status,
            reason,
            since: words.u64()?,
            core_height: words.u64()?,
            core_time_ms: words.u64()?,
            blocks_since_pin: words.u64()?,
            core_age_ms: words.u64()?,
            epoch: words.u64()?,
        })
    })
}

#[cfg(test)]
#[path = "tests/health.rs"]
mod tests;
