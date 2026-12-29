// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.24;

interface ICore {
    function requireLive(uint64 maxAgeMs) external view returns (uint64 height, uint64 timeMs);
    function readCost(address read, uint64 input, uint64 output) external view returns (uint64 gas_, uint64 calldataGas);
    function blockTimeMs() external view returns (uint64);
}

interface IArbSys {
    function arbBlockNumber() external view returns (uint256);
}

/// HyperCore prices on Elysium, with their source. An example: not audited, testnet only.
///
/// In a transaction every read describes the block's pin, so prices read in one transaction are from one
/// HyperCore block, the one `requireLive` returns. An `eth_call` of the same code has no such guarantee:
/// near the head the node answers with live data, which can move between two reads. Do not sign or
/// settle on what a view function answered off-chain.
///
/// A transaction has to declare every read in its access list, with its arguments: 32 at most.
/// `requireLive`, `readCost` and `blockTimeMs` need no declaration.
library CorePrices {
    ICore internal constant CORE = ICore(address(0xE15));
    IArbSys internal constant ARB_SYS = IArbSys(address(0x64));
    address internal constant MARK_PX = address(0x806);
    address internal constant ORACLE_PX = address(0x807);
    address internal constant SPOT_PX = address(0x808);
    address internal constant PERP_ASSET_INFO = address(0x80A);

    /// Where the prices of this transaction are from, and where they were used.
    struct Source {
        uint64 coreHeight;
        uint64 coreTimeMs;
        uint64 blockNumber;
        uint64 blockTimeMs;
    }

    struct PerpAssetInfo {
        string coin;
        uint32 marginTableId;
        uint8 szDecimals;
        uint8 maxLeverage;
        bool onlyIsolated;
    }

    error ReadFailed(address read, uint32 index);
    error ZeroPrice(address read, uint32 index);
    error BadDecimals(uint256 decimals);
    error RoundsToZero();

    /// Reverts unless the HyperCore data is live and at most `maxAgeMs` old. Call it before any price:
    /// the reads themselves keep answering with old data when HyperCore stops.
    function source(uint64 maxAgeMs) internal view returns (Source memory s) {
        (s.coreHeight, s.coreTimeMs) = CORE.requireLive(maxAgeMs);
        s.blockNumber = uint64(ARB_SYS.arbBlockNumber());
        s.blockTimeMs = CORE.blockTimeMs();
    }

    function markPx(uint32 perp) internal view returns (uint64) {
        return _price(MARK_PX, perp);
    }

    function oraclePx(uint32 perp) internal view returns (uint64) {
        return _price(ORACLE_PX, perp);
    }

    /// `spot` is the pair's index, without the 10,000 its asset id has more.
    function spotPx(uint32 spot) internal view returns (uint64) {
        return _price(SPOT_PX, spot);
    }

    /// How many decimals a perp's prices have: 6 less its size's.
    function perpPxDecimals(uint32 perp) internal view returns (uint8) {
        uint8 size = abi.decode(_read(PERP_ASSET_INFO, perp, 1024), (PerpAssetInfo)).szDecimals;
        if (size > 6) revert BadDecimals(size);
        return 6 - size;
    }

    /// `price` with 18 decimals, exactly.
    function toWad(uint64 price, uint8 decimals) internal pure returns (uint256) {
        if (decimals > 18) revert BadDecimals(decimals);
        return uint256(price) * 10 ** (18 - decimals);
    }

    /// `base` priced in `quote`, with 18 decimals, rounded down, or up if `up`. Both prices have to be in
    /// the same token. A reference, not a price anybody has to trade at.
    ///
    /// Round against the user: down for what they get, up for what they owe. For the inverse, swap the
    /// arguments; do not divide one by a rounded rate.
    function crossWad(uint64 base, uint8 baseDecimals, uint64 quote, uint8 quoteDecimals, bool up)
        internal
        pure
        returns (uint256 rate)
    {
        if (base == 0 || quote == 0) revert ZeroPrice(address(0), 0);
        if (baseDecimals > 18) revert BadDecimals(baseDecimals);
        if (quoteDecimals > 18) revert BadDecimals(quoteDecimals);
        // Below 2^64 * 10^36, so neither product can overflow.
        uint256 above = uint256(base) * 10 ** (18 + uint256(quoteDecimals));
        uint256 below = uint256(quote) * 10 ** uint256(baseDecimals);
        rate = above / below;
        if (up && above % below != 0) rate += 1;
        if (rate == 0) revert RoundsToZero();
    }

    function _price(address at, uint32 index) private view returns (uint64 price) {
        price = abi.decode(_read(at, index, 32), (uint64));
        if (price == 0) revert ZeroPrice(at, index);
    }

    /// A read HyperCore refuses uses all the gas it is given, so it is given what the read costs.
    function _read(address at, uint32 index, uint64 output) private view returns (bytes memory answer) {
        (uint64 cost,) = CORE.readCost(at, 32, output);
        // The EVM passes on 63/64 of what is left at most. Less than the cost would look like a refusal.
        if (gasleft() * 63 / 64 < cost) revert ReadFailed(at, index);
        bool ok;
        (ok, answer) = at.staticcall{gas: cost}(abi.encode(index));
        if (!ok || answer.length < 32) revert ReadFailed(at, index);
    }
}
