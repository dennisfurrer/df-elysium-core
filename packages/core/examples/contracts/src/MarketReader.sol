// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.24;

import {CorePrices} from "./CorePrices.sol";

/// Mark prices of several perps, all from one HyperCore block when a transaction reads them. An example:
/// not audited, testnet only.
///
/// The decimals are read when it is deployed, so nobody can enter wrong ones. The deployment is a
/// transaction with reads too: its access list has `perpAssetInfo` (0x80a) of each perp.
contract MarketReader {
    uint64 public immutable maxAgeMs;
    uint32[] public perps;
    mapping(uint32 perp => uint8) public pxDecimals;

    constructor(uint32[] memory perps_, uint64 maxAgeMs_) {
        maxAgeMs = maxAgeMs_;
        for (uint256 i; i < perps_.length; i++) {
            perps.push(perps_[i]);
            pxDecimals[perps_[i]] = CorePrices.perpPxDecimals(perps_[i]);
        }
    }

    /// Every mark price with 18 decimals, in the order of `perps`, and where they are from. One that
    /// cannot be read fails them all.
    function marks() external view returns (uint256[] memory prices, CorePrices.Source memory source) {
        source = CorePrices.source(maxAgeMs);
        prices = new uint256[](perps.length);
        for (uint256 i; i < prices.length; i++) {
            uint32 perp = perps[i];
            prices[i] = CorePrices.toWad(CorePrices.markPx(perp), pxDecimals[perp]);
        }
    }
}
