//! Waiting after a rate limit, a bounded number of times. For reads only: a transaction that got no
//! answer may have been sent.

use std::future::Future;

use crate::client::rpc::RpcError;
use crate::client::{ReadError, TransportError};

use super::batch::MarketError;

/// Conduit's code for too many requests, which Elysium's public node uses, with HTTP 200 or 429.
const TOO_MANY: i64 = -32_017;
/// The code other nodes use.
const LIMIT: i64 = -32_005;

/// How often to try again, and how long to wait: twice as long each time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    /// How many times to try again after the first.
    pub retries: u32,
    pub first_ms: u64,
    pub most_ms: u64,
}

impl Default for Backoff {
    /// Three more tries, after 500 ms, 1 s and 2 s.
    fn default() -> Backoff {
        Backoff { retries: 3, first_ms: 500, most_ms: 5_000 }
    }
}

impl Backoff {
    /// How long to wait before trying again after `tried` retries; `None` to give up, because of the
    /// error or the count. A node that says how long to wait is obeyed, unless that is longer than
    /// [`most_ms`](Backoff::most_ms): then it gives up.
    #[must_use]
    pub fn wait_ms(&self, tried: u32, error: &MarketError) -> Option<u64> {
        if tried >= self.retries {
            return None;
        }
        let asked = retry_after(error)?;
        let ours = self.first_ms.saturating_mul(1u64.checked_shl(tried).unwrap_or(u64::MAX)).min(self.most_ms);
        match asked {
            Some(asked) if asked > self.most_ms => None,
            asked => Some(ours.max(asked.unwrap_or(0))),
        }
    }
}

/// Whether the node refused for too many requests or could not be reached, so that the same read can
/// work later. `Some(Some(ms))` when it said when.
fn retry_after(error: &MarketError) -> Option<Option<u64>> {
    let MarketError::Read(ReadError::Rpc(error)) = error else { return None };
    match error {
        RpcError::Transport(TransportError::RateLimited { retry_after_ms }) => Some(*retry_after_ms),
        RpcError::Transport(TransportError::Unreachable(_)) => Some(None),
        RpcError::Transport(TransportError::Status { status, .. }) if (500..600).contains(status) => Some(None),
        RpcError::Node { error, .. } if error.code == TOO_MANY || error.code == LIMIT => Some(None),
        _ => None,
    }
}

/// Runs `read` until it works or `backoff` gives up. `sleep` waits that many milliseconds on whatever
/// runtime the program has.
pub async fn retrying<T, R, S>(
    backoff: Backoff,
    sleep: impl Fn(u64) -> S,
    read: impl Fn() -> R,
) -> Result<T, MarketError>
where
    R: Future<Output = Result<T, MarketError>>,
    S: Future,
{
    let mut tried = 0;
    loop {
        match read().await {
            Ok(value) => return Ok(value),
            Err(error) => match backoff.wait_ms(tried, &error) {
                Some(ms) => sleep(ms).await,
                None => return Err(error),
            },
        };
        tried += 1;
    }
}

#[cfg(test)]
#[path = "tests/retry.rs"]
mod tests;
