// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// `status()` of EL1Read's status precompile at 0x...0e15 on Elysium testnet. Kinetiq has not
/// published this interface: it was read from the chain, and the names describe what each word was
/// seen to do. `state` is 0 while the HyperCore data is current, 1 above about 2 s old and 3 above
/// about 40 s old; `ageMs` is the block's time minus the HyperCore block's time.
interface IEL1Status {
    function status()
        external
        view
        returns (
            uint256 state,
            uint256 halted,
            uint256 changedAt,
            uint256 height,
            uint256 timeMs,
            uint256 blocksSinceUpdate,
            uint256 ageMs,
            uint256 last
        );
}

/// On Nitro, `block.number` is the parent chain's block; ArbSys answers Elysium's own.
interface IArbSys {
    function arbBlockNumber() external view returns (uint256);
}

/// Records a result computed off-chain (a hedge check, a quote) with the HyperCore block Elysium
/// was pinned to when it was recorded, and refuses it when the HyperCore data is not fresh.
contract El1Freshness {
    IEL1Status public constant STATUS = IEL1Status(address(0xe15));
    IArbSys public constant ARB_SYS = IArbSys(address(0x64));

    struct Record {
        bytes32 result;
        uint64 elysiumBlock;
        uint64 hyperCoreHeight;
        uint64 hyperCoreTimeMs;
        uint32 ageMs;
    }

    /// The last result each account recorded.
    mapping(address => Record) public latest;

    error NotFresh(uint256 state, uint256 halted, uint256 ageMs);

    event Recorded(
        address indexed by, bytes32 result, uint256 elysiumBlock, uint256 hyperCoreHeight, uint256 hyperCoreTimeMs, uint256 ageMs
    );

    /// Whether the HyperCore data is current (state 0, not halted) and at most `maxAgeMs` old, and
    /// the HyperCore block it comes from.
    function freshness(uint256 maxAgeMs)
        public
        view
        returns (bool fresh, uint256 height, uint256 timeMs, uint256 ageMs)
    {
        (uint256 state, uint256 halted,, uint256 h, uint256 t,, uint256 age,) = STATUS.status();
        return (state == 0 && halted == 0 && age <= maxAgeMs, h, t, age);
    }

    /// Records `result` with the HyperCore block of this block. Reverts with `NotFresh` when the
    /// data is not current or older than `maxAgeMs`.
    function record(bytes32 result, uint256 maxAgeMs) external {
        (uint256 state, uint256 halted,, uint256 h, uint256 t,, uint256 age,) = STATUS.status();
        if (state != 0 || halted != 0 || age > maxAgeMs) revert NotFresh(state, halted, age);
        uint256 here = ARB_SYS.arbBlockNumber();
        latest[msg.sender] = Record(result, uint64(here), uint64(h), uint64(t), uint32(age));
        emit Recorded(msg.sender, result, here, h, t, age);
    }
}
