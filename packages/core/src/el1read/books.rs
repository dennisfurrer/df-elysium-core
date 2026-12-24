//! Order books: `0x8f0` and `0x8f1`.

use crate::client::Read;
use crate::client::read::Fields;
use crate::utils::{Address, Dec};

use super::at;
use super::words::{bare, tokens, uint};

/// `0x8f0`: a page of one side of a book ([`l2_book`]).
pub const L2_BOOK: Address = at(0x08, 0xf0);
/// `0x8f1`: a book's decimals and size ([`l2_book_info`]).
pub const L2_BOOK_INFO: Address = at(0x08, 0xf1);

/// How many levels a page of [`l2_book`] holds.
pub const LEVELS_PER_PAGE: u64 = 20;

/// A side of a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// `0`: bids, from the highest down.
    Bids,
    /// `1`: asks, from the lowest up.
    Asks,
}

impl Side {
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Side::Bids => 0,
            Side::Asks => 1,
        }
    }
}

/// One price level, in the market's decimals ([`BookInfo::price`], [`BookInfo::size`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Level {
    pub px: u64,
    /// The size resting at this price.
    pub sz: u64,
    /// `n`: how many orders rest there.
    pub orders: u64,
}

/// `0x8f0`: levels `page * 20` to `page * 20 + 19` of one side of `asset`'s book, best first. A page
/// past the last level is empty. `asset` is a unified asset id ([`perp_asset`](super::perp_asset)).
/// A market without a book answers `EL1ReadUnavailable`.
#[must_use]
pub fn l2_book(asset: u32, side: Side, page: u64) -> Read<Vec<Level>> {
    bare(L2_BOOK, &[uint(asset), uint(side.code()), uint(page)], |answer| {
        let tokens = tokens("(uint64 px, uint64 sz, uint64 n)[] levels", answer)?;
        Fields::of("l2Book", &tokens)
            .structs(|level| Ok(Level { px: level.u64()?, sz: level.u64()?, orders: level.u64()? }))
    })
}

/// A book's decimals, and how many levels each side has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct BookInfo {
    pub px_decimals: u8,
    pub sz_decimals: u8,
    pub bid_levels: u64,
    pub ask_levels: u64,
}

impl BookInfo {
    /// A price from this market's book, orders or fills.
    #[must_use]
    pub fn price(&self, raw: u64) -> Option<Dec> {
        Dec::new(i128::from(raw), u32::from(self.px_decimals))
    }

    /// A size from this market's book, orders or fills.
    #[must_use]
    pub fn size(&self, raw: u64) -> Option<Dec> {
        Dec::new(i128::from(raw), u32::from(self.sz_decimals))
    }
}

/// `0x8f1`: a market's decimals and its book's level counts, for `asset`, a unified asset id.
#[must_use]
pub fn l2_book_info(asset: u32) -> Read<BookInfo> {
    bare(L2_BOOK_INFO, &[uint(asset)], |answer| {
        let tokens = tokens("uint8 pxDecimals, uint8 szDecimals, uint64 bidLevels, uint64 askLevels", answer)?;
        let mut fields = Fields::of("l2BookInfo", &tokens);
        Ok(BookInfo {
            px_decimals: fields.u8()?,
            sz_decimals: fields.u8()?,
            bid_levels: fields.u64()?,
            ask_levels: fields.u64()?,
        })
    })
}

#[cfg(test)]
#[path = "tests/books.rs"]
mod tests;
