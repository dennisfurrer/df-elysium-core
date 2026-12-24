//! What the reads without a selector share: bare arguments in, and the answer against what the read
//! declares.

use df_hyperliquid_core::client::evm::abi::{self, AbiError, Token};

use crate::client::Read;
use crate::client::rpc::CallRequest;
use crate::utils::Address;
use crate::{B256, U256};

/// A `uint` argument.
pub(super) fn uint(value: impl Into<U256>) -> B256 {
    B256(value.into().to_be_bytes())
}

/// A read of `at` with `args`, encoded one word each and no selector before them.
pub(super) fn bare<T>(at: Address, args: &[B256], decode: fn(&[u8]) -> Result<T, AbiError>) -> Read<T> {
    Read::raw(CallRequest::to(at, args.iter().flat_map(|word| word.0).collect()), decode)
}

/// The answer's values, read against `returns`.
pub(super) fn tokens(returns: &str, answer: &[u8]) -> Result<Vec<Token>, AbiError> {
    abi::decode(&abi::params(returns)?, answer)
}
