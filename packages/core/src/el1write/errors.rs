//! Why a lane or the registry refused a call. A refusal by HyperCore comes later, as a
//! [`Verdict`](super::Verdict).

use df_hyperliquid_core::client::evm::abi::{self, Token};

use crate::client::ReadError;
use crate::client::rpc::RpcError;
use crate::utils::{hex, keccak256};

/// Every error Kinetiq's docs list, by its signature.
pub const ERRORS: [&str; 45] = [
    "AddFillsElements(uint256)",
    "AddFillsNeedCallback(uint8)",
    "AddFillsNeedModify(uint24)",
    "BatchCount(uint256,uint64)",
    "BatchLengthMismatch(uint256,uint256)",
    "CallbackCollectorUnset()",
    "CallbackDestinationRequired(uint64)",
    "CallbackEscrowInsufficient(uint256,uint256)",
    "CallbackEscrowOverflow(address,uint256,uint256)",
    "CallbackFeeNotRequested(uint256)",
    "CallbackFeeRequired(address)",
    "CallbackGasPriceBelowFloor(uint64,uint256)",
    "CallbackGasPriceNotRequested(uint64)",
    "CallbackGasRequired(address)",
    "CallbackGasTooHigh(uint64,uint64)",
    "CallbackGasTooLow(uint64,uint64)",
    "CallbackNotToCaller(address,address)",
    "CallbackOverheadOverflow(uint256)",
    "CallbackPriceOverflow(uint256)",
    "CallbackPriorityFeeAboveGasPrice(uint64,uint64)",
    "ConfirmationsTooDeep(uint8,uint8)",
    "EmitInContractTx()",
    "FillFeeNotRequested(uint256)",
    "FillFeeRequired(uint8,uint8)",
    "FillFeeTooLow(uint256,uint256)",
    "FillGasNotRequested(uint64)",
    "FillGasRequired(uint8,uint8)",
    "FillGasTooHigh(uint64,uint64)",
    "FillGasTooLow(uint64,uint64)",
    "FillNotionalNeedsFills(uint64)",
    "FillsBelowElements(uint8,uint256)",
    "FillsNeedCallback(uint8)",
    "FillsNeedOrder(uint24)",
    "IndexNotMonotonic(uint32,uint32)",
    "InstanceNotAdmitted(bytes32)",
    "LinkCoreAccountZero(uint256)",
    "LinkEpochOutOfRange(uint256)",
    "LinkNotSet(address)",
    "MalformedAction(string)",
    "NotBeforeNotInFuture(uint64,uint64)",
    "RetryableTooOld(bytes32,uint64,uint64)",
    "SlotOriginZero(uint64)",
    "SubmitterNotSet(address)",
    "VerdictFeeTooLow(uint256,uint256)",
    "ZeroRecipient()",
];

/// A refusal, with what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LaneError {
    /// One of [`ERRORS`].
    pub signature: &'static str,
    pub args: Vec<Token>,
}

impl LaneError {
    /// The error in a revert's data, if it is one of [`ERRORS`].
    #[must_use]
    pub fn decode(data: &[u8]) -> Option<LaneError> {
        let (selector, args) = data.split_first_chunk::<4>()?;
        let signature = ERRORS.into_iter().find(|error| keccak256(error.as_bytes()).starts_with(selector))?;
        let (_, types) = signature.strip_suffix(')')?.split_once('(')?;
        let args = abi::decode(&abi::params(types).ok()?, args).ok()?;
        Some(LaneError { signature, args })
    }

    /// The name, before its types.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.signature.split_once('(').map_or(self.signature, |(name, _)| name)
    }
}

/// Why a call to a lane or the registry failed, simulated with `eth_call`, if one of them said so.
#[must_use]
pub fn lane_error(error: &ReadError) -> Option<LaneError> {
    let ReadError::Rpc(RpcError::Node { error, .. }) = error else { return None };
    LaneError::decode(&hex::decode(error.data.as_deref()?).ok()?)
}

#[cfg(test)]
#[path = "tests/errors.rs"]
mod tests;
