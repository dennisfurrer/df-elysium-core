// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.24;

import {CorePrices} from "./CorePrices.sol";

/// One perp priced in another, such as BTC/HYPE, from two oracle prices of one HyperCore block. An
/// example: not audited, testnet only.
///
/// Both perps have to be HyperCore's own (index below 10,000): those are priced in the same token. A
/// HIP-3 dex can have another collateral.
contract CrossRate {
    uint32 public immutable base;
    uint32 public immutable quote;
    uint8 public immutable baseDecimals;
    uint8 public immutable quoteDecimals;
    uint64 public immutable maxAgeMs;

    struct Rate {
        /// Quote per base with 18 decimals, rounded down and up.
        uint256 low;
        uint256 high;
        /// The two prices as HyperCore has them.
        uint64 basePx;
        uint64 quotePx;
        CorePrices.Source source;
    }

    error NotComparable();

    constructor(uint32 base_, uint32 quote_, uint64 maxAgeMs_) {
        if (base_ == quote_ || base_ >= 10_000 || quote_ >= 10_000) revert NotComparable();
        (base, quote, maxAgeMs) = (base_, quote_, maxAgeMs_);
        baseDecimals = CorePrices.perpPxDecimals(base_);
        quoteDecimals = CorePrices.perpPxDecimals(quote_);
    }

    function rate() public view returns (Rate memory r) {
        r.source = CorePrices.source(maxAgeMs);
        r.basePx = CorePrices.oraclePx(base);
        r.quotePx = CorePrices.oraclePx(quote);
        r.low = CorePrices.crossWad(r.basePx, baseDecimals, r.quotePx, quoteDecimals, false);
        r.high = CorePrices.crossWad(r.basePx, baseDecimals, r.quotePx, quoteDecimals, true);
    }

    /// Base per quote with 18 decimals, rounded down and up, divided afresh.
    function inverse() external view returns (uint256 low, uint256 high) {
        CorePrices.source(maxAgeMs);
        (uint64 b, uint64 q) = (CorePrices.oraclePx(base), CorePrices.oraclePx(quote));
        low = CorePrices.crossWad(q, quoteDecimals, b, baseDecimals, false);
        high = CorePrices.crossWad(q, quoteDecimals, b, baseDecimals, true);
    }
}
