//! One market priced in another, from two prices in the same token: BTC/HYPE from BTC/USDC and
//! HYPE/USDC.
//!
//! A [`ReferenceRate`] is arithmetic, not an offer: nobody has to trade at it. [`ImpliedBook`] is what
//! the best orders of the two books come to, for no more than their size, as two trades that can fill
//! apart, before fees.

use crate::U256;
use crate::utils::{Dec, Round};

use super::asset::Market;
use super::feed::{Feed, Quote, Value};
use super::source::{Apart, Now, Policy, Skew, Spread, Unfit};

/// The most decimals a rate has.
pub const MAX_PLACES: u32 = 18;

/// `base` priced in `quote`. Both are markets priced in the same token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    base: Market,
    quote: Market,
}

/// What each leg and the two together have to pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checks {
    pub base: Policy,
    pub quote: Policy,
    pub skew: Skew,
    pub now: Now,
}

impl Checks {
    /// The same policy for both legs.
    #[must_use]
    pub const fn new(policy: Policy, skew: Skew, now: Now) -> Checks {
        Checks { base: policy, quote: policy, skew, now }
    }
}

/// A rate worked out from two prices, with both of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReferenceRate {
    /// How much of the quote asset one unit of the base asset is worth.
    pub rate: Dec,
    pub base: Quote,
    pub quote: Quote,
    /// How far apart the two are, and whether that is certain.
    pub spread: Spread,
}

/// The best bid and ask the two books come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImpliedBook {
    /// What selling base and buying quote back gets: base bid over quote ask, rounded down.
    pub bid: Dec,
    /// What buying base with quote costs: base ask over quote bid, rounded up.
    pub ask: Dec,
    pub base: Quote,
    pub quote: Quote,
    pub spread: Spread,
}

impl Pair {
    /// Refused when the two are not priced in the same token, or one's is not known
    /// ([`Market::quoted_in`]).
    pub fn new(base: Market, quote: Market) -> Result<Pair, CrossError> {
        match (base.quote, quote.quote) {
            (Some(a), Some(b)) if a == b => Ok(Pair { base, quote }),
            (Some(a), Some(b)) => Err(CrossError::DifferentTokens(a, b)),
            _ => Err(CrossError::UnknownToken),
        }
    }

    /// `quote` priced in `base`. Its rates are divided afresh, not one over a rounded rate.
    #[must_use]
    pub fn inverse(self) -> Pair {
        Pair { base: self.quote, quote: self.base }
    }

    #[must_use]
    pub const fn base(&self) -> &Market {
        &self.base
    }

    #[must_use]
    pub const fn quote(&self) -> &Market {
        &self.quote
    }

    /// `BTC/HYPE`.
    #[must_use]
    pub fn symbol(&self) -> String {
        format!("{}/{}", self.base.symbol, self.quote.symbol)
    }

    /// The rate from two prices of the same kind, with `places` decimals, rounded as asked.
    pub fn rate(
        &self,
        base: &Quote,
        quote: &Quote,
        checks: &Checks,
        places: u32,
        round: Round,
    ) -> Result<ReferenceRate, CrossError> {
        let (Value::Price(a), Value::Price(b)) = (base.value, quote.value) else { return Err(CrossError::NotAPrice) };
        let spread = self.check(base, quote, checks)?;
        let rate = self.divide(a, b, places, round)?;
        Ok(ReferenceRate { rate, base: *base, quote: *quote, spread })
    }

    /// The bid and ask from the best of the two books.
    pub fn implied_book(
        &self,
        base: &Quote,
        quote: &Quote,
        checks: &Checks,
        places: u32,
    ) -> Result<ImpliedBook, CrossError> {
        let (Value::Book { .. }, Value::Book { .. }) = (base.value, quote.value) else {
            return Err(CrossError::NotABook);
        };
        let (Some((base_bid, base_ask)), Some((quote_bid, quote_ask))) = (base.value.book(), quote.value.book()) else {
            return Err(CrossError::EmptySide);
        };
        let spread = self.check(base, quote, checks)?;
        Ok(ImpliedBook {
            bid: self.divide(base_bid, quote_ask, places, Round::Down)?,
            ask: self.divide(base_ask, quote_bid, places, Round::Up)?,
            base: *base,
            quote: *quote,
            spread,
        })
    }

    fn check(&self, base: &Quote, quote: &Quote, checks: &Checks) -> Result<Spread, CrossError> {
        if base.feed.market() != self.base.id || quote.feed.market() != self.quote.id {
            return Err(CrossError::OtherMarket);
        }
        // A mark over an oracle price is neither. A spot price has no other kind to go with.
        if matches!((base.feed, quote.feed), (Feed::Mark(_), Feed::Oracle(_)) | (Feed::Oracle(_), Feed::Mark(_))) {
            return Err(CrossError::DifferentKinds);
        }
        checks.base.check(base.provenance.origin, checks.now).map_err(CrossError::Base)?;
        checks.quote.check(quote.provenance.origin, checks.now).map_err(CrossError::Quote)?;
        Ok(checks.skew.check([base.provenance.origin, quote.provenance.origin])?)
    }

    fn divide(&self, base: u64, quote: u64, places: u32, round: Round) -> Result<Dec, CrossError> {
        ratio((base, self.base.px_decimals()), (quote, self.quote.px_decimals()), places, round)
    }
}

/// `a / b`, each an integer and its decimals, to `places` decimals, rounded once at the end. All of it
/// in whole numbers.
pub fn ratio(a: (u64, u8), b: (u64, u8), places: u32, round: Round) -> Result<Dec, CrossError> {
    if places > MAX_PLACES {
        return Err(CrossError::TooManyPlaces(places));
    }
    if a.0 == 0 || b.0 == 0 {
        return Err(CrossError::Zero);
    }
    let ten = |power: u32| U256::ten_to(power).ok_or(CrossError::Overflow);
    let above = U256::from_u64(a.0).checked_mul(ten(places + u32::from(b.1))?).ok_or(CrossError::Overflow)?;
    let below = U256::from_u64(b.0).checked_mul(ten(u32::from(a.1))?).ok_or(CrossError::Overflow)?;
    let (whole, rest) = above.div_rem(below).ok_or(CrossError::Zero)?;
    let up = match round {
        Round::Down => false,
        Round::Up => !rest.is_zero(),
        // rest >= below - rest: at least half, without doubling.
        Round::Nearest => below.checked_sub(rest).is_some_and(|left| rest >= left),
    };
    let whole = if up { whole.checked_add(U256::ONE).ok_or(CrossError::Overflow)? } else { whole };
    if whole.is_zero() {
        return Err(CrossError::RoundsToZero);
    }
    let units = whole.to_u128().and_then(|units| i128::try_from(units).ok()).ok_or(CrossError::Overflow)?;
    Dec::new(units, places).ok_or(CrossError::Overflow)
}

/// Why there is no rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CrossError {
    #[error("the markets are priced in different tokens, {0} and {1}")]
    DifferentTokens(u32, u32),
    #[error("the token a market is priced in is not known")]
    UnknownToken,
    #[error("a price is not of the pair's market")]
    OtherMarket,
    #[error("one is a mark price and the other an oracle price")]
    DifferentKinds,
    #[error("a book has two prices, not one")]
    NotAPrice,
    #[error("a price is not a book")]
    NotABook,
    #[error("nobody quotes one side of a book")]
    EmptySide,
    #[error("a price is 0")]
    Zero,
    #[error("the rate is below the last decimal asked for")]
    RoundsToZero,
    #[error("the rate does not fit")]
    Overflow,
    #[error("{0} decimals; the most is {MAX_PLACES}")]
    TooManyPlaces(u32),
    #[error("the base price: {0}")]
    Base(Unfit),
    #[error("the quote price: {0}")]
    Quote(Unfit),
    #[error(transparent)]
    Apart(#[from] Apart),
}

#[cfg(test)]
#[path = "tests/cross.rs"]
mod tests;
