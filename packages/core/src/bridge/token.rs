//! ERC-20s between HyperEVM and Elysium, through the gateway router on each chain
//! ([`crate::bridge::TokenBridge`]). Every transfer names the token by its HyperEVM address: the
//! original for a HyperEVM token, the mirror for an Elysium token.
//!
//! | Direction | Call | Approve first | Arrives |
//! |---|---|---|---|
//! | HyperEVM token to Elysium | [`to_elysium`] on HyperEVM | the token to [`gateway`] on HyperEVM | about a minute, as a retryable |
//! | Its representation back | [`to_hyperevm`] on Elysium | nothing | after the challenge period, claimed ([`claim`](mod@crate::bridge::claim)) |
//! | Elysium token to HyperEVM (lock) | [`to_hyperevm`] with the mirror | the token to its wallet ([`crate::bridge::mirror::wallet_for`]) | after the challenge period, claimed |
//! | Mirror back to Elysium (release) | [`to_elysium`] with the mirror | nothing | about a minute, as a retryable |
//!
//! A transfer from HyperEVM pays a retryable on Elysium ([`crate::bridge::retryable`]) in HYPE:
//! `max_submission_cost + max_gas * gas_price_bid` ([`TokenFees`]). A transfer from Elysium
//! carries no value and no data: the Elysium gateways refuse data with `EXTRA_DATA_DISABLED`. The
//! challenge period is about 24 hours on mainnet and seconds on testnet. Fee-on-transfer and
//! rebasing tokens are not supported.

use df_hyperliquid_core::client::evm::abi::Token;

use crate::U256;
use crate::client::read::one;
use crate::client::{Arg, Call, Method, Network, Read};
use crate::utils::Address;

pub const OUTBOUND_TRANSFER: Method =
    Method::new("outboundTransfer(address,address,uint256,uint256,uint256,bytes)", "bytes");
pub const GET_GATEWAY: Method = Method::new("getGateway(address)", "address");
pub const CALCULATE_L2_TOKEN_ADDRESS: Method = Method::new("calculateL2TokenAddress(address)", "address");
pub const GET_OUTBOUND_CALLDATA: Method =
    Method::new("getOutboundCalldata(address,address,address,uint256,bytes)", "bytes");
/// On a representation on Elysium: the HyperEVM token it represents.
pub const L1_ADDRESS: Method = Method::new("l1Address()", "address");

/// The retryable's gas on Elysium for a transfer from HyperEVM, from Kinetiq's docs. A deposit of
/// USDC, whose representation exists, estimated at 96,493 on mainnet on 2026-12-10.
pub const MAX_GAS: u64 = 300_000;

/// The least gas price bid Kinetiq's docs give, 1 gwei.
pub const MIN_GAS_PRICE_BID: u64 = 1_000_000_000;

/// What a transfer from HyperEVM pays for its retryable on Elysium.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenFees {
    /// The retryable's gas on Elysium.
    pub max_gas: u64,
    /// The retryable's fee cap on Elysium, in wei per gas.
    pub gas_price_bid: U256,
    /// The most the submission may cost, in wei: at least
    /// [`submission_fee`](crate::bridge::retryable::submission_fee) of the gateway's calldata.
    pub max_submission_cost: U256,
}

impl TokenFees {
    /// Fees for a gateway call of `calldata_length` bytes ([`outbound_calldata`]):
    /// [`MAX_GAS`], a bid of twice `elysium_gas_price` and at least [`MIN_GAS_PRICE_BID`], and the
    /// submission cost at twice `hyperevm_base_fee`, so a rise before it lands is covered. What is
    /// not used is refunded on Elysium.
    #[must_use]
    pub fn quote(calldata_length: usize, hyperevm_base_fee: U256, elysium_gas_price: U256) -> TokenFees {
        let doubled = elysium_gas_price.saturating_mul(U256::from_u64(2));
        let floor = U256::from_u64(MIN_GAS_PRICE_BID);
        TokenFees {
            max_gas: MAX_GAS,
            gas_price_bid: if doubled > floor { doubled } else { floor },
            max_submission_cost: crate::bridge::retryable::submission_fee(
                calldata_length,
                hyperevm_base_fee.saturating_mul(U256::from_u64(2)),
            ),
        }
    }

    /// The HYPE the transfer carries: `max_submission_cost + max_gas * gas_price_bid`, in wei.
    /// `None` past 256 bits.
    #[must_use]
    pub fn value(&self) -> Option<U256> {
        U256::from_u64(self.max_gas).checked_mul(self.gas_price_bid)?.checked_add(self.max_submission_cost)
    }

    /// The router's `data` for a transfer from HyperEVM: `abi.encode(max_submission_cost, "")`.
    #[must_use]
    pub fn data(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(96);
        data.extend_from_slice(&self.max_submission_cost.to_be_bytes());
        data.extend_from_slice(&U256::from_u64(64).to_be_bytes());
        data.extend_from_slice(&[0; 32]);
        data
    }
}

/// Sends `amount` of `token` (its HyperEVM address) from HyperEVM to `to` on Elysium, through the
/// HyperEVM router, carrying [`TokenFees::value`]. For a HyperEVM token, approve the token to its
/// [`gateway`] on HyperEVM first; for a mirror, nothing. Send it with
/// [`Client::parent`](crate::Client::parent). `None` if the fees pass 256 bits.
#[must_use]
pub fn to_elysium(network: Network, token: Address, to: Address, amount: U256, fees: &TokenFees) -> Option<Call> {
    let data = fees.data();
    let args = [
        Arg::Address(token),
        Arg::Address(to),
        Arg::Uint(amount),
        Arg::u64(fees.max_gas),
        Arg::Uint(fees.gas_price_bid),
        Arg::Bytes(&data),
    ];
    Some(Call {
        to: Some(network.token_bridge().hyperevm_router),
        value: fees.value()?,
        data: OUTBOUND_TRANSFER.calldata(&args),
    })
}

/// Sends `amount` of `token` (its HyperEVM address) from Elysium to `to` on HyperEVM, through the
/// Elysium router, with no value and no data. For a representation it burns at once; for an
/// Elysium token, name its mirror, and approve the token to its wallet first. Once the challenge
/// period has passed, claim it on HyperEVM ([`claim`](mod@crate::bridge::claim)).
#[must_use]
pub fn to_hyperevm(network: Network, token: Address, to: Address, amount: U256) -> Call {
    let args = [Arg::Address(token), Arg::Address(to), Arg::Uint(amount), Arg::u64(0), Arg::u64(0), Arg::Bytes(&[])];
    Call { to: Some(network.token_bridge().elysium_router), value: U256::ZERO, data: OUTBOUND_TRANSFER.calldata(&args) }
}

/// The gateway the HyperEVM router sends `token` through: the spender to approve before
/// [`to_elysium`]. Read on HyperEVM.
#[must_use]
pub fn gateway(network: Network, token: Address) -> Read<Address> {
    Read::new(network.token_bridge().hyperevm_router, &GET_GATEWAY, &[Arg::Address(token)], |answer| {
        one(&GET_GATEWAY, answer, Token::as_address)
    })
}

/// The gateway the Elysium router sends `token` (its HyperEVM address) through. Read on Elysium.
#[must_use]
pub fn elysium_gateway(network: Network, token: Address) -> Read<Address> {
    Read::new(network.token_bridge().elysium_router, &GET_GATEWAY, &[Arg::Address(token)], |answer| {
        one(&GET_GATEWAY, answer, Token::as_address)
    })
}

/// Where a HyperEVM token's representation is on Elysium, the same before and after its first
/// deposit deploys it. Read on HyperEVM.
#[must_use]
pub fn elysium_token(network: Network, token: Address) -> Read<Address> {
    Read::new(network.token_bridge().hyperevm_router, &CALCULATE_L2_TOKEN_ADDRESS, &[Arg::Address(token)], |answer| {
        one(&CALCULATE_L2_TOKEN_ADDRESS, answer, Token::as_address)
    })
}

/// The HyperEVM token a representation on Elysium stands for. Read on Elysium; reverts for a token
/// that is not a representation.
#[must_use]
pub fn hyperevm_token(representation: Address) -> Read<Address> {
    Read::new(representation, &L1_ADDRESS, &[], |answer| one(&L1_ADDRESS, answer, Token::as_address))
}

/// The call `gateway` makes on Elysium for a transfer of `amount` of `token` from `from` to `to`:
/// its length prices the submission ([`TokenFees::quote`]). Read on HyperEVM.
#[must_use]
pub fn outbound_calldata(gateway: Address, token: Address, from: Address, to: Address, amount: U256) -> Read<Vec<u8>> {
    let args = [Arg::Address(token), Arg::Address(from), Arg::Address(to), Arg::Uint(amount), Arg::Bytes(&[])];
    Read::new(gateway, &GET_OUTBOUND_CALLDATA, &args, |answer| {
        one(&GET_OUTBOUND_CALLDATA, answer, |token| token.as_bytes().map(<[u8]>::to_vec))
    })
}

/// What `outboundTransfer` answers: on HyperEVM the inbox's message number, on Elysium the ArbSys
/// send's id, each `abi.encode`d as one word inside the returned `bytes`.
#[must_use]
pub fn transfer_id(answer: &[u8]) -> Option<U256> {
    let tokens = OUTBOUND_TRANSFER.answer(answer).ok()?;
    let bytes = tokens.first()?.as_bytes()?;
    U256::from_be_slice(bytes.get(..32)?)
}

#[cfg(test)]
#[path = "tests/token.rs"]
mod tests;
