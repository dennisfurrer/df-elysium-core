// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.24;

import {HedgeVault} from "../src/HedgeVault.sol";

interface Vm {
    function mockCall(address to, bytes calldata data, bytes calldata answer) external;
    function mockCallRevert(address to, bytes calldata data, bytes calldata answer) external;
    function expectCall(address to, uint256 value, bytes calldata data) external;
    function expectRevert(bytes4 selector) external;
    function expectRevert() external;
    function prank(address from) external;
}

contract HedgeVaultTest {
    Vm constant vm = Vm(address(uint160(uint256(keccak256("hevm cheat code")))));
    address constant LANE = address(0x3333);
    address constant REGISTRY = address(0x3335);
    address constant FRESHNESS = address(0xE15);
    HedgeVault vault;
    bytes4 emitSelector = bytes4(
        keccak256(
            "emitIntentWithOptions(bytes,(uint8,address,uint64,uint64,uint64,uint256,uint256,bool,uint8,uint64,uint64,uint8))"
        )
    );

    function setUp() public {
        vm.mockCall(REGISTRY, abi.encodeWithSignature("setLink(uint256)", uint256(0xc0)), "");
        vm.expectCall(REGISTRY, 0, abi.encodeWithSignature("setLink(uint256)", uint256(0xc0)));
        vault = new HedgeVault(address(this), address(0xc0), 135, 1e8);
        vm.mockCall(LANE, abi.encodeWithSelector(emitSelector), abi.encode(bytes32(uint256(7))));
        vm.mockCall(FRESHNESS, abi.encodeWithSignature("requireLive(uint64)"), abi.encode(uint64(1), uint64(1)));
    }

    function order(uint32 asset, uint64 size) internal pure returns (bytes memory) {
        return
            abi.encodePacked(
                bytes4(0x01000001), abi.encode(asset, false, uint64(68e8), size, false, uint8(3), uint128(0))
            );
    }

    function test_an_order_within_the_limits_goes_to_the_lane() public {
        vm.expectCall(LANE, 5, abi.encodeWithSelector(emitSelector));
        require(vault.hedge{value: 5}(order(135, 1e8), 1) == bytes32(uint256(7)));
        vm.expectCall(LANE, 5, abi.encodeWithSelector(emitSelector));
        vault.ask{value: 5}(1);
    }

    function test_anything_else_is_refused() public {
        bytes[5] memory refused = [
            order(3, 1e8),
            order(135, 1e8 + 1),
            abi.encodePacked(order(135, 1e8), uint256(0)),
            abi.encodePacked(bytes4(0x01000007), abi.encode(uint64(1), true, 0, 0, 0, 0, 0)),
            bytes("")
        ];
        for (uint256 i; i < refused.length; i++) {
            vm.expectRevert(HedgeVault.NotAllowed.selector);
            vault.hedge(refused[i], 1);
        }
    }

    function test_only_the_keeper() public {
        vm.prank(address(0xbad));
        vm.expectRevert(HedgeVault.NotKeeper.selector);
        vault.hedge(order(135, 1), 1);
        vm.prank(address(0xbad));
        vm.expectRevert(HedgeVault.NotKeeper.selector);
        vault.ask(1);
    }

    function test_old_data_stops_it() public {
        vm.mockCallRevert(FRESHNESS, abi.encodeWithSignature("requireLive(uint64)"), "old");
        vm.expectRevert();
        vault.hedge(order(135, 1), 1);
    }
}
