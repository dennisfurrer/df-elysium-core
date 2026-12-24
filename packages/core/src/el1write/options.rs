//! What an emitter asks of an intent beside the action: how long to wait before signing, and whether
//! to be called back.

use crate::client::Arg;
use crate::utils::Address;
use crate::{B256, U256};

/// The most blocks an intent can wait for.
pub const MAX_CONFIRMATIONS: u8 = 64;

/// `IntentOptions`. The default asks for nothing: sign at once, no callback.
///
/// A callback is paid for ahead, from the emitter's balance on the lane
/// ([`callback_balance`](super::callback_balance)) or the value sent along: [`Options::reserve`]. What
/// it does not use comes back to that balance later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    /// How many more blocks of the lane to wait for before signing, [`MAX_CONFIRMATIONS`] at most.
    pub confirmations: u8,
    /// The emitter itself, to be called back. `None` for no callback.
    pub callback_to: Option<Address>,
    /// The gas of the verdict's call.
    pub callback_gas_limit: u64,
    /// Wei per gas, the priority fee included, at least
    /// [`min_callback_gas_price`](super::min_callback_gas_price).
    pub callback_gas_price: u64,
    pub callback_priority_fee: u64,
    /// The most the verdict may cost, in wei: at least [`callback_cost`](super::callback_cost) at the
    /// lowest gas price.
    pub max_verdict_fee: U256,
    /// The most one fill report may cost, in wei: at least
    /// [`fill_callback_cost`](super::fill_callback_cost) at the lowest gas price.
    pub max_fill_fee: U256,
    /// Whether the agent's later actions wait for this one to be sent. That includes cancels.
    pub blocking: bool,
    /// How many fill reports to pay for on a new order, at least one for each order of a batch.
    pub max_fills: u8,
    /// The gas of each fill report's call.
    pub fill_gas_limit: u64,
    /// Fills below this much quote currency, times 1e8, are grouped into one report.
    pub min_fill_notional: u64,
    /// How many reports to add for each order a modification replaces.
    pub add_fills: u8,
}

impl Options {
    /// The wei set aside: the verdict's cap, and the fill cap for every report paid for. `modified` is
    /// how many orders the action replaces, 0 for anything but a modification. `None` when it does not
    /// fit.
    #[must_use]
    pub fn reserve(&self, modified: u8) -> Option<U256> {
        let reports = u64::from(self.max_fills) + u64::from(self.add_fills) * u64::from(modified);
        self.max_verdict_fee.checked_add(self.max_fill_fee.checked_mul(U256::from(reports))?)
    }

    /// Its twelve words, in the order the selector has them.
    pub(super) fn args(&self) -> [Arg<'static>; 12] {
        let to = self.callback_to.map(B256::from_address).unwrap_or_default();
        [
            Arg::u64(u64::from(self.confirmations)),
            Arg::Word(to),
            Arg::u64(self.callback_gas_limit),
            Arg::u64(self.callback_gas_price),
            Arg::u64(self.callback_priority_fee),
            Arg::Uint(self.max_verdict_fee),
            Arg::Uint(self.max_fill_fee),
            Arg::Bool(self.blocking),
            Arg::u64(u64::from(self.max_fills)),
            Arg::u64(self.fill_gas_limit),
            Arg::u64(self.min_fill_notional),
            Arg::u64(u64::from(self.add_fills)),
        ]
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
