//! HyperCore deposit wallets: a HyperEVM token linked to a HyperCore spot token through a wallet
//! that holds the HyperEVM side in escrow. One wallet per (underlying token, ticker index,
//! HyperCore deployer), made by `HyperCoreDepositFactory` on HyperEVM at a CREATE2 address
//! ([`salt`]).
//!
//! - Into HyperCore: approve the underlying to the wallet, then [`deposit`] or [`deposit_for`] on
//!   HyperEVM. HyperCore credits the recipient's spot balance in its next block.
//! - Out of HyperCore: a HyperCore `sendAsset` to the token's [`system_address`], signed on
//!   HyperCore (df-hyperliquid-core). HyperCore then has the wallet pay the signer on HyperEVM.
//!
//! Amounts on HyperEVM are the underlying's units. HyperCore counts in its own wei, `extra`
//! (`evmExtraWeiDecimals`) decimals fewer ([`core_wei`]); the wallet refuses an amount that is not
//! a whole number of HyperCore wei with `AmountNotCoreAligned(amount, unit)`.
//!
//! Linking a new token (buying a ticker, genesis, `requestEvmContract`, `finalizeEvmContract`) is a
//! series of HyperCore actions signed by the deployer; only [`create_wallet`] is on HyperEVM. HYPE
//! cannot be linked this way.

use df_hyperliquid_core::client::evm::abi::Token;

use crate::client::read::one;
use crate::client::{Arg, Call, Method, Network, Read};
use crate::utils::{Address, keccak256};
use crate::{B256, U256};

pub const CREATE_WALLET: Method = Method::new("createWallet(address,uint64,address)", "address wallet");
pub const WALLET_FOR: Method = Method::new("walletFor(address,uint64,address)", "address");
pub const PREDICT_WALLET: Method = Method::new("predictWallet(address,uint64,address)", "address");
pub const WALLET_BY_SALT: Method = Method::new("walletBySalt(bytes32)", "address");

pub const DEPOSIT: Method = Method::new("deposit(uint256,uint32)", "");
pub const DEPOSIT_FOR: Method = Method::new("depositFor(address,uint256,uint32)", "");
pub const UNDERLYING: Method = Method::new("underlying()", "address");
pub const TICKER_INDEX: Method = Method::new("tickerIndex()", "uint64");
pub const SYSTEM_ADDRESS: Method = Method::new("systemAddress()", "address");

/// The destination dex of a deposit to HyperCore's spot balances: `type(uint32).max`. The wallet
/// refuses any other with `UnsupportedDestinationDex(uint32)`.
pub const CORE_SPOT_DEX: u32 = u32::MAX;

/// The HyperCore system address of spot token `index`: `0x20`, then the index big-endian in the
/// other 19 bytes. Index 1332 is `0x2000000000000000000000000000000000000534`.
#[must_use]
pub fn system_address(index: u64) -> Address {
    let mut bytes = [0u8; 20];
    bytes[0] = 0x20;
    bytes[12..].copy_from_slice(&index.to_be_bytes());
    Address::from_bytes(bytes)
}

/// The CREATE2 salt of a wallet: `keccak256(abi.encode(underlying, tickerIndex, hyperCoreDeployer))`.
#[must_use]
pub fn salt(underlying: Address, ticker_index: u64, deployer: Address) -> B256 {
    let mut encoded = Vec::with_capacity(96);
    encoded.extend_from_slice(&B256::from_address(underlying).0);
    encoded.extend_from_slice(&U256::from_u64(ticker_index).to_be_bytes());
    encoded.extend_from_slice(&B256::from_address(deployer).0);
    B256(keccak256(&encoded))
}

fn wallet_args(underlying: Address, ticker_index: u64, deployer: Address) -> [Arg<'static>; 3] {
    [Arg::Address(underlying), Arg::u64(ticker_index), Arg::Address(deployer)]
}

fn factory(network: Network) -> Option<Address> {
    network.token_bridge().hyperevm_hypercore_deposit_factory
}

const ANSWERS_ADDRESS: Method = Method::new("a view that answers an address", "address");

fn address_read(at: Address, method: &Method, args: &[Arg<'_>]) -> Read<Address> {
    Read::new(at, method, args, |answer| one(&ANSWERS_ADDRESS, answer, Token::as_address))
}

/// Creates the wallet of (`underlying`, `ticker_index`, `deployer`) on HyperEVM, while the ticker
/// is not yet linked. Anyone may; it moves nothing and gives the caller no rights. `deployer` is
/// the key that must sign the link on HyperCore. `None` where the network has no factory.
#[must_use]
pub fn create_wallet(network: Network, underlying: Address, ticker_index: u64, deployer: Address) -> Option<Call> {
    Some(Call {
        to: Some(factory(network)?),
        value: U256::ZERO,
        data: CREATE_WALLET.calldata(&wallet_args(underlying, ticker_index, deployer)),
    })
}

/// The wallet of (`underlying`, `ticker_index`, `deployer`); zero if it has not been created. Read
/// on HyperEVM.
#[must_use]
pub fn wallet_for(
    network: Network,
    underlying: Address,
    ticker_index: u64,
    deployer: Address,
) -> Option<Read<Address>> {
    Some(address_read(factory(network)?, &WALLET_FOR, &wallet_args(underlying, ticker_index, deployer)))
}

/// Where that wallet is, or will be. Read on HyperEVM.
#[must_use]
pub fn predict_wallet(
    network: Network,
    underlying: Address,
    ticker_index: u64,
    deployer: Address,
) -> Option<Read<Address>> {
    Some(address_read(factory(network)?, &PREDICT_WALLET, &wallet_args(underlying, ticker_index, deployer)))
}

/// The wallet created with `salt` ([`salt`]); zero if none. Read on HyperEVM.
#[must_use]
pub fn wallet_by_salt(network: Network, salt: B256) -> Option<Read<Address>> {
    Some(address_read(factory(network)?, &WALLET_BY_SALT, &[Arg::Word(salt)]))
}

/// Deposits `amount` of the underlying (its own units) from the sender to the sender's spot balance
/// on HyperCore. Approve the underlying to `wallet` first. No value.
#[must_use]
pub fn deposit(wallet: Address, amount: U256) -> Call {
    Call {
        to: Some(wallet),
        value: U256::ZERO,
        data: DEPOSIT.calldata(&[Arg::Uint(amount), Arg::u64(u64::from(CORE_SPOT_DEX))]),
    }
}

/// Deposits `amount` of the underlying from the sender to `recipient`'s spot balance on HyperCore.
#[must_use]
pub fn deposit_for(wallet: Address, recipient: Address, amount: U256) -> Call {
    let args = [Arg::Address(recipient), Arg::Uint(amount), Arg::u64(u64::from(CORE_SPOT_DEX))];
    Call { to: Some(wallet), value: U256::ZERO, data: DEPOSIT_FOR.calldata(&args) }
}

/// The HyperEVM token a wallet holds.
#[must_use]
pub fn underlying(wallet: Address) -> Read<Address> {
    address_read(wallet, &UNDERLYING, &[])
}

/// The HyperCore spot token a wallet is for.
#[must_use]
pub fn ticker_index(wallet: Address) -> Read<u64> {
    Read::new(wallet, &TICKER_INDEX, &[], |answer| one(&TICKER_INDEX, answer, Token::as_u64))
}

/// The HyperCore system address a wallet answers to ([`system_address`] of its ticker).
#[must_use]
pub fn wallet_system_address(wallet: Address) -> Read<Address> {
    address_read(wallet, &SYSTEM_ADDRESS, &[])
}

/// An amount the wallet refuses: not a whole number of HyperCore wei, or past 256 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{amount} is not a whole number of HyperCore wei ({unit} units each)")]
pub struct NotAligned {
    pub amount: U256,
    pub unit: U256,
}

/// What HyperCore credits for `amount` of the underlying, with `extra` = `evmExtraWeiDecimals`
/// (from -2 to 18): `amount / 10^extra` when `extra >= 0`, `amount * 10^-extra` below.
pub fn core_wei(amount: U256, extra: i8) -> Result<U256, NotAligned> {
    let unit = U256::ten_to(u32::from(extra.unsigned_abs())).ok_or(NotAligned { amount, unit: U256::ZERO })?;
    if extra < 0 {
        return amount.checked_mul(unit).ok_or(NotAligned { amount, unit });
    }
    match amount.div_rem(unit) {
        Some((whole, rest)) if rest.is_zero() => Ok(whole),
        _ => Err(NotAligned { amount, unit }),
    }
}

/// What the wallet pays on HyperEVM, in the underlying's units, for `core_wei` sent out of
/// HyperCore. `None` past 256 bits, or when a negative `extra` leaves a fraction.
#[must_use]
pub fn evm_amount(core_wei: U256, extra: i8) -> Option<U256> {
    let unit = U256::ten_to(u32::from(extra.unsigned_abs()))?;
    if extra < 0 {
        return match core_wei.div_rem(unit)? {
            (whole, rest) if rest.is_zero() => Some(whole),
            _ => None,
        };
    }
    core_wei.checked_mul(unit)
}

#[cfg(test)]
#[path = "tests/hypercore.rs"]
mod tests;
