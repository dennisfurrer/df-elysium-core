//! Elysium SDK for Rust, on df-hyperliquid-core.
//!
//! - [`client`]: the [`Client`], the network, the JSON-RPC Nitro adds, typed contract calls and
//!   reads.
//! - [`nitro`]: ArbOS's precompiles and the NodeInterface.
//! - [`el1read`]: Elysium's HyperCore read precompile on testnet: positions, balances, margin and
//!   prices, how fresh they are, and the access list a transaction needs to read them.
//! - [`gas`]: what a transaction costs, Elysium's gas and HyperEVM's data split.
//! - [`account`]: signers, balances and nonces.
//! - [`transfer`]: HYPE, ERC-20s and Multicall3.
//! - [`bridge`]: HYPE, ERC-20s and messages between HyperEVM and Elysium, both ways, and HyperCore
//!   deposit wallets.
//! - [`deploy`]: contracts, CREATE2, Stylus and source verification.
//! - [`live`]: new blocks and logs, polled.
//! - [`utils`]: addresses, exact decimals, hex and HYPE's units.
//!
//! Mainnet and testnet ([`Network`]); testnet is the default. Money is exact integers and
//! decimals, never floats. Features: `sign` and `native` (default), `web`, `offline`.

pub mod account;
pub mod bridge;
pub mod client;
pub mod deploy;
pub mod el1read;
pub mod gas;
pub mod live;
pub mod nitro;
pub mod transfer;
pub mod utils;

#[cfg(test)]
pub(crate) mod test_support;

pub use client::{Client, Network};
pub use df_hyperliquid_core::client::evm::{B256, U256};
pub use utils::{Address, Dec};
