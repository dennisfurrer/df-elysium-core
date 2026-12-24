//! The error table of Kinetiq's docs, and a refusal of the lane's own, Elysium testnet, 2026-12-24.

use crate::test_support::{address, bytes, el1};

use super::*;

/// Selector and signature, as published.
const PUBLISHED: [(&str, &str); 45] = [
    ("20039bda", "AddFillsElements(uint256)"),
    ("2c2cb6aa", "AddFillsNeedCallback(uint8)"),
    ("db11c9cb", "AddFillsNeedModify(uint24)"),
    ("f15c17d8", "BatchCount(uint256,uint64)"),
    ("81b5b207", "BatchLengthMismatch(uint256,uint256)"),
    ("75da6a45", "CallbackCollectorUnset()"),
    ("1d3fc35d", "CallbackDestinationRequired(uint64)"),
    ("88f0e7fd", "CallbackEscrowInsufficient(uint256,uint256)"),
    ("256c6c3a", "CallbackEscrowOverflow(address,uint256,uint256)"),
    ("79741e94", "CallbackFeeNotRequested(uint256)"),
    ("b14793bc", "CallbackFeeRequired(address)"),
    ("ffbe37ba", "CallbackGasPriceBelowFloor(uint64,uint256)"),
    ("8a70b3a2", "CallbackGasPriceNotRequested(uint64)"),
    ("0062de54", "CallbackGasRequired(address)"),
    ("8473e5b3", "CallbackGasTooHigh(uint64,uint64)"),
    ("69509d33", "CallbackGasTooLow(uint64,uint64)"),
    ("1cf8bced", "CallbackNotToCaller(address,address)"),
    ("4c46865f", "CallbackOverheadOverflow(uint256)"),
    ("e25e6362", "CallbackPriceOverflow(uint256)"),
    ("cbe97bcb", "CallbackPriorityFeeAboveGasPrice(uint64,uint64)"),
    ("78499821", "ConfirmationsTooDeep(uint8,uint8)"),
    ("4b012075", "EmitInContractTx()"),
    ("7930670a", "FillFeeNotRequested(uint256)"),
    ("d01ec3ef", "FillFeeRequired(uint8,uint8)"),
    ("0a1acc7d", "FillFeeTooLow(uint256,uint256)"),
    ("ea543511", "FillGasNotRequested(uint64)"),
    ("0da00a11", "FillGasRequired(uint8,uint8)"),
    ("0e3fc30b", "FillGasTooHigh(uint64,uint64)"),
    ("6562d669", "FillGasTooLow(uint64,uint64)"),
    ("3aad3b74", "FillNotionalNeedsFills(uint64)"),
    ("4f17c12e", "FillsBelowElements(uint8,uint256)"),
    ("7ab66af5", "FillsNeedCallback(uint8)"),
    ("15ae17f9", "FillsNeedOrder(uint24)"),
    ("0c6ed7b3", "IndexNotMonotonic(uint32,uint32)"),
    ("fb426399", "InstanceNotAdmitted(bytes32)"),
    ("122f57b8", "LinkCoreAccountZero(uint256)"),
    ("48069aff", "LinkEpochOutOfRange(uint256)"),
    ("c734e9d8", "LinkNotSet(address)"),
    ("b6c7fb6b", "MalformedAction(string)"),
    ("22aa15a8", "NotBeforeNotInFuture(uint64,uint64)"),
    ("a667ac02", "RetryableTooOld(bytes32,uint64,uint64)"),
    ("526e86ec", "SlotOriginZero(uint64)"),
    ("bf19df0d", "SubmitterNotSet(address)"),
    ("1c0d8038", "VerdictFeeTooLow(uint256,uint256)"),
    ("d27b4443", "ZeroRecipient()"),
];

#[test]
fn selectors_are_the_published_ones() {
    assert_eq!(PUBLISHED.map(|(_, signature)| signature), ERRORS);
    for (selector, signature) in PUBLISHED {
        assert_eq!(hex::encode(&keccak256(signature.as_bytes())[..4]), selector, "{signature}");
    }
}

#[test]
fn an_unlinked_account_is_refused_by_name() {
    let refused = el1("writes", "lane emitIntent unlinked");
    let error = LaneError::decode(&bytes(&refused["answer"])).unwrap();
    assert_eq!((error.name(), error.signature), ("LinkNotSet", "LinkNotSet(address)"));
    assert_eq!(error.args[0].as_address(), Some(address("0x582528641b1eb420c57a335a747b374cd36d885d")));
}

#[test]
fn a_malformed_action_says_what_is_wrong() {
    let reason = b"unknown action id: 2";
    let mut data = hex::decode("0xb6c7fb6b").unwrap();
    data.extend_from_slice(&crate::U256::from(32u64).to_be_bytes());
    data.extend_from_slice(&crate::U256::from(reason.len() as u64).to_be_bytes());
    data.extend_from_slice(reason);
    data.resize(4 + 3 * 32, 0);
    let error = LaneError::decode(&data).unwrap();
    assert_eq!(error.args[0].as_str(), Some("unknown action id: 2"));
    assert_eq!(LaneError::decode(&data[..40]), None, "cut short");
    assert_eq!(LaneError::decode(&[1, 2, 3, 4]), None);
}
