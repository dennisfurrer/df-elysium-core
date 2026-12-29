// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.24;

import {CorePrices} from "../src/CorePrices.sol";
import {CrossRate} from "../src/CrossRate.sol";
import {MarketReader} from "../src/MarketReader.sol";

interface Vm {
    function mockCall(address to, bytes calldata data, bytes calldata answer) external;
    function mockCallRevert(address to, bytes calldata data, bytes calldata answer) external;
    function expectRevert() external;
    function expectRevert(bytes4 selector) external;
    function expectRevert(bytes calldata data) external;
}

contract CorePricesTest {
    Vm constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    address constant CORE = address(0xE15);
    uint32 constant BTC = 3;
    uint32 constant HYPE = 135;

    function setUp() public {
        vm.mockCall(
            CORE, abi.encodeWithSignature("readCost(address,uint64,uint64)"), abi.encode(uint64(5000), uint64(0))
        );
        vm.mockCall(
            CORE, abi.encodeWithSignature("requireLive(uint64)"), abi.encode(uint64(832915296), uint64(1798551899454))
        );
        vm.mockCall(CORE, abi.encodeWithSignature("blockTimeMs()"), abi.encode(uint64(1798551899700)));
        vm.mockCall(address(0x64), abi.encodeWithSignature("arbBlockNumber()"), abi.encode(uint256(38942046)));
        info(BTC, "BTC", 5);
        info(HYPE, "HYPE", 2);
        price(0x807, BTC, 481_480);
        price(0x807, HYPE, 348_340);
        price(0x806, BTC, 481_480);
        price(0x806, HYPE, 348_340);
    }

    function info(uint32 perp, string memory coin, uint8 size) internal {
        CorePrices.PerpAssetInfo memory answer = CorePrices.PerpAssetInfo(coin, 1, size, 10, false);
        vm.mockCall(address(0x80A), abi.encode(perp), abi.encode(answer));
    }

    function price(uint160 at, uint32 perp, uint64 px) internal {
        vm.mockCall(address(at), abi.encode(perp), abi.encode(px));
    }

    function test_the_rate_is_the_one_the_rust_sdk_gives() public {
        CrossRate.Rate memory r = new CrossRate(BTC, HYPE, 2000).rate();
        require(r.low == 1382_212780616638916001, "48148 / 34.834");
        require(r.high == r.low + 1);
        require(r.source.coreHeight == 832915296 && r.source.blockNumber == 38942046);
        (uint256 low,) = new CrossRate(BTC, HYPE, 2000).inverse();
        require(low == 723477610700340, "0.00072347761070034");
    }

    function test_marks_have_18_decimals_and_one_source() public {
        uint32[] memory perps = new uint32[](2);
        (perps[0], perps[1]) = (BTC, HYPE);
        (uint256[] memory prices, CorePrices.Source memory source) = new MarketReader(perps, 2000).marks();
        require(prices[0] == 48148e18 && prices[1] == 34.834e18);
        require(source.coreTimeMs == 1798551899454 && source.blockTimeMs == 1798551899700);
    }

    function test_old_data_a_zero_and_a_refusal_revert() public {
        CrossRate pair = new CrossRate(BTC, HYPE, 2000);
        price(0x807, HYPE, 0);
        vm.expectRevert(abi.encodeWithSelector(CorePrices.ZeroPrice.selector, address(0x807), HYPE));
        pair.rate();
        vm.mockCallRevert(address(0x807), abi.encode(HYPE), "");
        vm.expectRevert(abi.encodeWithSelector(CorePrices.ReadFailed.selector, address(0x807), HYPE));
        pair.rate();
        bytes memory notLive = abi.encodeWithSignature("NotLive(uint8,uint64)", uint8(2), uint64(60000));
        vm.mockCallRevert(CORE, abi.encodeWithSignature("requireLive(uint64)"), notLive);
        vm.expectRevert(notLive);
        pair.rate();
    }

    function test_markets_that_do_not_compare_are_refused() public {
        vm.expectRevert(CrossRate.NotComparable.selector);
        new CrossRate(BTC, 10_001, 2000);
        vm.expectRevert(CrossRate.NotComparable.selector);
        new CrossRate(BTC, BTC, 2000);
    }

    function cross(uint64 a, uint8 da, uint64 b, uint8 db, bool up) external pure returns (uint256) {
        return CorePrices.crossWad(a, da, b, db, up);
    }

    /// low * b <= a <= high * b in whole numbers, and the two are one apart at most.
    function testFuzz_the_quotient_is_between_low_and_high(uint64 a, uint8 da, uint64 b, uint8 db) public view {
        (da, db) = (da % 19, db % 19);
        if (a == 0 || b == 0) return;
        uint256 above = uint256(a) * 10 ** (18 + uint256(db));
        uint256 below = uint256(b) * 10 ** uint256(da);
        uint256 high = this.cross(a, da, b, db, true);
        require(high * below >= above);
        if (above < below) return; // rounds down to zero, which reverts: the next test
        uint256 low = this.cross(a, da, b, db, false);
        require(low * below <= above && high - low <= 1);
    }

    function test_the_edges_revert() public {
        vm.expectRevert(CorePrices.RoundsToZero.selector);
        this.cross(1, 18, type(uint64).max, 0, false);
        vm.expectRevert(abi.encodeWithSelector(CorePrices.ZeroPrice.selector, address(0), 0));
        this.cross(1, 0, 0, 0, false);
        vm.expectRevert(abi.encodeWithSelector(CorePrices.BadDecimals.selector, 19));
        this.cross(1, 19, 1, 0, false);
        require(this.cross(type(uint64).max, 0, 1, 18, true) == uint256(type(uint64).max) * 1e36);
    }
}
