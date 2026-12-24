//! HyperCore reads at `0x800` to `0x814`, answered on Elysium testnet since 2026-12-24.
//!
//! Kinetiq has not published this interface. Addresses, arguments and answers are those of
//! HyperEVM's read precompiles (`L1Read.sol`), found by making the same calls on both chains: 20 of
//! the 21 gave the same answer. The other, [`borrow_lend_user_state`], refused every input tried,
//! on both chains.
//!
//! - **An answer does not say how old it is.** When HyperCore data stops arriving, the reads keep
//!   answering with the last data and no error. Read [`status`](super::status) too and check
//!   [`Status::is_fresh`](super::Status::is_fresh).
//! - **Read at the latest block.** For older blocks nodes answer `EL1ReadUnavailable(2)`
//!   ([`unavailable`](super::unavailable)), so an answer cannot be read again later.
//! - An input HyperCore refuses, such as an unknown asset, reverts with no data.
//!
//! Numbers are HyperCore's integers, unscaled: [`perp_price`] and [`spot_price`] scale prices, and
//! USDC amounts have 6 decimals.

use df_hyperliquid_core::client::evm::abi::AbiError;
use df_hyperliquid_core::client::evm::precompiles as hyperevm;

pub use df_hyperliquid_core::client::evm::precompiles::{
    AccountMarginSummary, BasisAndValue, Bbo, BorrowLendReserveState, BorrowLendUserState, Delegation,
    DelegatorSummary, OutcomeState, OutcomeStatus, PerpAssetInfo, Position, SpotBalance, SpotInfo, TokenInfo,
    TokenSupply, UserBalance, UserVaultEquity, perp_price, spot_price,
};

use crate::client::Read;
use crate::client::rpc::CallRequest;
use crate::utils::Address;

/// HyperEVM's read as a read on Elysium. How an answer decodes does not depend on the arguments, so
/// `decode` builds the same read with any arguments and decodes with that.
fn on_elysium<T>(read: &hyperevm::Read<T>, decode: fn(&[u8]) -> Result<T, AbiError>) -> Read<T> {
    Read::raw(CallRequest::to(read.at, read.data.clone()), decode)
}

const ANY: Address = Address::from_bytes([0; 20]);

/// `0x800`: a user's perp position. For a perp index above `u16::MAX`, [`position2`].
#[must_use]
pub fn position(user: Address, perp: u16) -> Read<Position> {
    on_elysium(&hyperevm::position(user, perp), |answer| hyperevm::position(ANY, 0).decode(answer))
}

/// `0x801`: a user's spot balance of a token, in the token's `weiDecimals`.
#[must_use]
pub fn spot_balance(user: Address, token: u64) -> Read<SpotBalance> {
    on_elysium(&hyperevm::spot_balance(user, token), |answer| hyperevm::spot_balance(ANY, 0).decode(answer))
}

/// `0x802`: a user's equity in a vault, and when it unlocks.
#[must_use]
pub fn user_vault_equity(user: Address, vault: Address) -> Read<UserVaultEquity> {
    on_elysium(&hyperevm::user_vault_equity(user, vault), |answer| hyperevm::user_vault_equity(ANY, ANY).decode(answer))
}

/// `0x803`: the USDC a user can withdraw, with 6 decimals.
#[must_use]
pub fn withdrawable(user: Address) -> Read<u64> {
    on_elysium(&hyperevm::withdrawable(user), |answer| hyperevm::withdrawable(ANY).decode(answer))
}

/// `0x804`: a user's HYPE delegations, with 8 decimals.
#[must_use]
pub fn delegations(user: Address) -> Read<Vec<Delegation>> {
    on_elysium(&hyperevm::delegations(user), |answer| hyperevm::delegations(ANY).decode(answer))
}

/// `0x805`: a user's HYPE staking totals, with 8 decimals.
#[must_use]
pub fn delegator_summary(user: Address) -> Read<DelegatorSummary> {
    on_elysium(&hyperevm::delegator_summary(user), |answer| hyperevm::delegator_summary(ANY).decode(answer))
}

/// `0x806`: a perp's mark price, scaled by [`perp_price`].
#[must_use]
pub fn mark_px(perp: u32) -> Read<u64> {
    on_elysium(&hyperevm::mark_px(perp), |answer| hyperevm::mark_px(0).decode(answer))
}

/// `0x807`: a perp's oracle price, scaled by [`perp_price`].
#[must_use]
pub fn oracle_px(perp: u32) -> Read<u64> {
    on_elysium(&hyperevm::oracle_px(perp), |answer| hyperevm::oracle_px(0).decode(answer))
}

/// `0x808`: a spot pair's price, scaled by [`spot_price`].
#[must_use]
pub fn spot_px(spot: u32) -> Read<u64> {
    on_elysium(&hyperevm::spot_px(spot), |answer| hyperevm::spot_px(0).decode(answer))
}

/// `0x80a`: a perp's name, size decimals and leverage limit.
#[must_use]
pub fn perp_asset_info(perp: u32) -> Read<PerpAssetInfo> {
    on_elysium(&hyperevm::perp_asset_info(perp), |answer| hyperevm::perp_asset_info(0).decode(answer))
}

/// `0x80b`: a spot pair's name and tokens.
#[must_use]
pub fn spot_info(spot: u32) -> Read<SpotInfo> {
    on_elysium(&hyperevm::spot_info(spot), |answer| hyperevm::spot_info(0).decode(answer))
}

/// `0x80c`: a token's name, decimals, spot pairs and linked contract.
#[must_use]
pub fn token_info(token: u32) -> Read<TokenInfo> {
    on_elysium(&hyperevm::token_info(token), |answer| hyperevm::token_info(0).decode(answer))
}

/// `0x80d`: a token's supply.
#[must_use]
pub fn token_supply(token: u32) -> Read<TokenSupply> {
    on_elysium(&hyperevm::token_supply(token), |answer| hyperevm::token_supply(0).decode(answer))
}

/// `0x80e`: the best bid and offer. `asset` is a perp's index, or 10,000 plus a spot pair's.
#[must_use]
pub fn bbo(asset: u32) -> Read<Bbo> {
    on_elysium(&hyperevm::bbo(asset), |answer| hyperevm::bbo(0).decode(answer))
}

/// `0x80f`: a user's account value and margin on a perp dex; `0` is HyperCore's own.
#[must_use]
pub fn account_margin_summary(perp_dex: u32, user: Address) -> Read<AccountMarginSummary> {
    on_elysium(&hyperevm::account_margin_summary(perp_dex, user), |answer| {
        hyperevm::account_margin_summary(0, ANY).decode(answer)
    })
}

/// `0x810`: whether an address has a HyperCore account.
#[must_use]
pub fn core_user_exists(user: Address) -> Read<bool> {
    on_elysium(&hyperevm::core_user_exists(user), |answer| hyperevm::core_user_exists(ANY).decode(answer))
}

/// `0x811`: a user's borrowing and lending of a token. No input tried on testnet was accepted, there
/// or on HyperEVM, so its answer has not been checked.
#[must_use]
pub fn borrow_lend_user_state(user: Address, token: u64) -> Read<BorrowLendUserState> {
    on_elysium(&hyperevm::borrow_lend_user_state(user, token), |answer| {
        hyperevm::borrow_lend_user_state(ANY, 0).decode(answer)
    })
}

/// `0x812`: a token's borrowing and lending totals and rates.
#[must_use]
pub fn borrow_lend_reserve_state(token: u64) -> Read<BorrowLendReserveState> {
    on_elysium(&hyperevm::borrow_lend_reserve_state(token), |answer| {
        hyperevm::borrow_lend_reserve_state(0).decode(answer)
    })
}

/// `0x813`: a user's perp position, for any perp index.
#[must_use]
pub fn position2(user: Address, perp: u32) -> Read<Position> {
    on_elysium(&hyperevm::position2(user, perp), |answer| hyperevm::position2(ANY, 0).decode(answer))
}

/// `0x814`: an outcome market's status and settled value.
#[must_use]
pub fn outcome_status(outcome: u32) -> Read<OutcomeStatus> {
    on_elysium(&hyperevm::outcome_status(outcome), |answer| hyperevm::outcome_status(0).decode(answer))
}

#[cfg(test)]
#[path = "tests/reads.rs"]
mod tests;
