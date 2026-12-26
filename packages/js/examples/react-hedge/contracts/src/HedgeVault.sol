// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.24;

/// Elysium's write lane, at 0x3333.
interface ILane {
    struct Options {
        uint8 confirmations;
        address callbackTo;
        uint64 callbackGasLimit;
        uint64 callbackGasPrice;
        uint64 callbackPriorityFee;
        uint256 maxVerdictFee;
        uint256 maxFillFee;
        bool blocking;
        uint8 maxFills;
        uint64 fillGasLimit;
        uint64 minFillNotional;
        uint8 addFills;
    }

    function emitIntentWithOptions(bytes calldata payload, Options calldata options)
        external
        payable
        returns (bytes32 intent);
}

interface IRegistry {
    function setLink(uint256 link) external;
}

interface IFreshness {
    function requireLive(uint64 maxAgeMs) external view returns (uint64 height, uint64 timeMs);
}

/// The part of a vault that hedges on HyperCore: its keeper sends it an order's payload, made with
/// df-elysium-core, and it passes the order on as its own. **An example, not audited, for testnet.**
///
/// The keeper is not trusted with more than the hedge: only orders, only on one asset, only up to a size,
/// and only while the HyperCore data is fresh.
contract HedgeVault {
    ILane constant LANE = ILane(0x0000000000000000000000000000000000003333);
    IRegistry constant REGISTRY = IRegistry(0x0000000000000000000000000000000000003335);
    IFreshness constant FRESHNESS = IFreshness(0x0000000000000000000000000000000000000E15);

    /// Version 1 and action 1: place an order. Its seven words follow.
    bytes4 constant PLACE = 0x01000001;
    /// Version 1 and action 11: cancel by client id.
    bytes4 constant CANCEL = 0x0100000b;
    uint64 constant MAX_AGE_MS = 5_000;
    uint64 public constant CALLBACK_GAS = 100_000;

    address public immutable keeper;
    /// The HyperCore account that trades. It approves the agent that signs for this contract.
    address public immutable coreAccount;
    uint32 public immutable asset;
    /// The largest order, times 1e8.
    uint64 public immutable maxSize;

    /// An answer arrived. Anyone can deliver one, so check who signed it before believing it.
    event Answered(bytes32 indexed intent, uint8 status);

    error NotKeeper();
    error NotAllowed();

    modifier onlyKeeper() {
        if (msg.sender != keeper) revert NotKeeper();
        _;
    }

    constructor(address keeper_, address coreAccount_, uint32 asset_, uint64 maxSize_) {
        (keeper, coreAccount, asset, maxSize) = (keeper_, coreAccount_, asset_, maxSize_);
        // Epoch 0 and agent number 0: the account alone.
        REGISTRY.setLink(uint160(coreAccount_));
    }

    /// Sends an order. The value pays for the answer; the lane keeps what is left as this contract's.
    function hedge(bytes calldata payload, uint64 gasPrice) external payable onlyKeeper returns (bytes32) {
        if (payload.length != 4 + 7 * 32 || bytes4(payload) != PLACE) revert NotAllowed();
        (uint32 asset_,,, uint64 size,,,) =
            abi.decode(payload[4:], (uint32, bool, uint64, uint64, bool, uint8, uint128));
        if (asset_ != asset || size > maxSize) revert NotAllowed();
        FRESHNESS.requireLive(MAX_AGE_MS);
        return _emit(payload, gasPrice);
    }

    /// Cancels an order that does not exist. The answer is signed by this contract's agent, which is how
    /// to learn the address the HyperCore account has to approve.
    function ask(uint64 gasPrice) external payable onlyKeeper returns (bytes32) {
        return _emit(abi.encodePacked(CANCEL, abi.encode(asset, uint128(1))), gasPrice);
    }

    function onVerdict(bytes32 intent, uint8 status, uint64, uint128, bytes calldata) external {
        emit Answered(intent, status);
    }

    function _emit(bytes memory payload, uint64 gasPrice) private returns (bytes32) {
        ILane.Options memory options;
        options.callbackTo = address(this);
        options.callbackGasLimit = CALLBACK_GAS;
        options.callbackGasPrice = gasPrice;
        options.maxVerdictFee = msg.value;
        return LANE.emitIntentWithOptions{value: msg.value}(payload, options);
    }
}
