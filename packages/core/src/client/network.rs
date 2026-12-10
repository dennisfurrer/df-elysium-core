//! Elysium's networks, mainnet and testnet, as Kinetiq's docs publish them and as each chain
//! answers. Everything that differs between networks is a method on [`Network`].

use std::{fmt, str::FromStr};

use crate::B256;
use crate::bridge::contracts::{Contracts, TokenBridge, Tokens};
use crate::utils::Address;

/// Elysium mainnet's chain id.
pub const MAINNET_CHAIN_ID: u64 = 99_901;

/// Elysium testnet's chain id.
pub const TESTNET_CHAIN_ID: u64 = 99_801;

/// Testnet is the default, so a program that names no network does not spend real HYPE.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Network {
    /// Settles to HyperEVM (999). Withdrawals wait about 24 hours for their assertion.
    Mainnet,
    /// Settles to HyperEVM testnet (998). Withdrawals wait seconds.
    #[default]
    Testnet,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not an Elysium network; expected mainnet or testnet")]
pub struct UnknownNetwork(pub String);

impl Network {
    pub const ALL: [Network; 2] = [Network::Mainnet, Network::Testnet];

    /// The chain every transaction is signed under.
    #[must_use]
    pub const fn chain_id(self) -> u64 {
        match self {
            Network::Mainnet => MAINNET_CHAIN_ID,
            Network::Testnet => TESTNET_CHAIN_ID,
        }
    }

    /// Kinetiq's public JSON-RPC: HTTPS only, no websocket, no mempool, and `eth_getLogs` over at
    /// most [`Network::log_span`] blocks unless the filter names an address or a topic. Now and then
    /// a backend behind it lags a block and refuses a read ([`crate::client::rpc::lagging`]).
    /// Kinetiq's docs say it is shared and not for production: use [`Network::alchemy_rpc_url`]
    /// with [`Client::at`](crate::Client::at) there.
    #[must_use]
    pub const fn rpc_url(self) -> &'static str {
        match self {
            Network::Mainnet => "https://rpc.elysium.kinetiq.xyz",
            Network::Testnet => "https://testnet-rpc.elysium.kinetiq.xyz",
        }
    }

    /// Alchemy's JSON-RPC for the chain, the provider Kinetiq's docs recommend, with `api_key` in
    /// the path.
    #[must_use]
    pub fn alchemy_rpc_url(self, api_key: &str) -> String {
        format!("https://{}/v2/{api_key}", self.alchemy_host())
    }

    /// Alchemy's websocket for the chain, with `api_key` in the path. This crate polls over HTTPS
    /// ([`crate::live`]); the URL is for a websocket client of your own.
    #[must_use]
    pub fn alchemy_ws_url(self, api_key: &str) -> String {
        format!("wss://{}/v2/{api_key}", self.alchemy_host())
    }

    const fn alchemy_host(self) -> &'static str {
        match self {
            Network::Mainnet => "elysium-mainnet.g.alchemy.com",
            Network::Testnet => "elysium-testnet.g.alchemy.com",
        }
    }

    /// Conduit's RPC for the same chain.
    #[must_use]
    pub const fn conduit_rpc_url(self) -> &'static str {
        match self {
            Network::Mainnet => "https://rpc-elysium-mainnet.t.conduit.xyz",
            Network::Testnet => "https://rpc-elysium-testnet.t.conduit.xyz",
        }
    }

    /// The most blocks one unfiltered `eth_getLogs` may span on [`Network::rpc_url`]:
    /// `toBlock - fromBlock`, refused past it with `-32602` and HTTP 400. Mainnet also refuses an
    /// answer of more than 10,000 logs, with `-32005`.
    #[must_use]
    pub const fn log_span(self) -> u64 {
        match self {
            Network::Mainnet | Network::Testnet => 2_000,
        }
    }

    /// The block explorer: Kinetiq's on mainnet, Conduit's on testnet.
    #[must_use]
    pub const fn explorer_url(self) -> &'static str {
        match self {
            Network::Mainnet => "https://elysium.kinetiq.xyz",
            Network::Testnet => "https://test-explorer.elysium.kinetiq.xyz",
        }
    }

    /// A transaction on the explorer, for a link a person follows.
    #[must_use]
    pub fn tx_url(self, hash: B256) -> String {
        format!("{}/tx/{hash}", self.explorer_url())
    }

    /// An account or a contract on the explorer.
    #[must_use]
    pub fn address_url(self, address: Address) -> String {
        format!("{}/address/{address}", self.explorer_url())
    }

    /// A block on the explorer.
    #[must_use]
    pub fn block_url(self, number: u64) -> String {
        format!("{}/block/{number}", self.explorer_url())
    }

    /// Conduit's Sourcify, where Elysium's contracts are verified ([`crate::deploy::verify`]).
    #[must_use]
    pub const fn verifier_url(self) -> &'static str {
        match self {
            Network::Mainnet | Network::Testnet => "https://contracts.conduit.xyz",
        }
    }

    /// Where to get HYPE for gas: Kinetiq's faucet page on testnet. Mainnet has no faucet, so
    /// there it is [`Network::bridge_url`], since mainnet HYPE is bridged in from HyperEVM. Use
    /// [`Network::faucet`] to tell the two apart.
    #[must_use]
    pub const fn faucet_url(self) -> &'static str {
        match self.faucet() {
            Some(url) => url,
            None => self.bridge_url(),
        }
    }

    /// Kinetiq's faucet page, for testnet HYPE; `None` on mainnet, which has no faucet.
    #[must_use]
    pub const fn faucet(self) -> Option<&'static str> {
        match self {
            Network::Mainnet => None,
            Network::Testnet => Some("https://elysium.kinetiq.xyz/testnet-faucet"),
        }
    }

    /// Kinetiq's bridge page, between HyperEVM and Elysium.
    #[must_use]
    pub const fn bridge_url(self) -> &'static str {
        match self {
            Network::Mainnet => "https://elysium.kinetiq.xyz/bridge",
            Network::Testnet => "https://testnet.elysium.kinetiq.xyz/bridge",
        }
    }

    /// The least base fee the chain charges, in wei: 0.5 gwei on mainnet, 0.1 gwei on testnet
    /// (ArbGasInfo's `getMinimumGasPrice`, [`crate::nitro::gas_info::minimum_gas_price`]).
    #[must_use]
    pub const fn min_base_fee(self) -> u64 {
        match self {
            Network::Mainnet => 500_000_000,
            Network::Testnet => 100_000_000,
        }
    }

    /// The Hyperliquid network whose HyperEVM Elysium settles to: its batches, assertions and
    /// bridge live there ([`df_hyperliquid_core::Network::evm_rpc_url`]).
    #[must_use]
    pub const fn hyperliquid(self) -> df_hyperliquid_core::Network {
        match self {
            Network::Mainnet => df_hyperliquid_core::Network::Mainnet,
            Network::Testnet => df_hyperliquid_core::Network::Testnet,
        }
    }

    /// The parent chain's id: HyperEVM's.
    #[must_use]
    pub const fn parent_chain_id(self) -> u64 {
        self.hyperliquid().evm_chain_id()
    }

    /// The rollup's contracts on the parent chain.
    #[must_use]
    pub const fn contracts(self) -> Contracts {
        match self {
            Network::Mainnet => crate::bridge::contracts::MAINNET,
            Network::Testnet => crate::bridge::contracts::TESTNET,
        }
    }

    /// The token bridge's routers, gateways and factories, on both chains.
    #[must_use]
    pub const fn token_bridge(self) -> TokenBridge {
        match self {
            Network::Mainnet => crate::bridge::contracts::MAINNET_TOKEN_BRIDGE,
            Network::Testnet => crate::bridge::contracts::TESTNET_TOKEN_BRIDGE,
        }
    }

    /// The canonical WHYPE and USDC on Elysium. Look-alike tokens exist, so integrate these
    /// addresses only. `None` on testnet: Kinetiq's docs publish mainnet's only.
    #[must_use]
    pub const fn tokens(self) -> Option<Tokens> {
        match self {
            Network::Mainnet => Some(crate::bridge::contracts::MAINNET_TOKENS),
            Network::Testnet => None,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Network::Mainnet => "mainnet",
            Network::Testnet => "testnet",
        }
    }

    #[must_use]
    pub const fn is_mainnet(self) -> bool {
        match self {
            Network::Mainnet => true,
            Network::Testnet => false,
        }
    }

    /// The network whose chain id this is.
    #[must_use]
    pub const fn of_chain(chain_id: u64) -> Option<Network> {
        match chain_id {
            MAINNET_CHAIN_ID => Some(Network::Mainnet),
            TESTNET_CHAIN_ID => Some(Network::Testnet),
            _ => None,
        }
    }
}

impl fmt::Display for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Network {
    type Err = UnknownNetwork;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim().to_ascii_lowercase().as_str() {
            "mainnet" | "main" => Ok(Network::Mainnet),
            "testnet" | "test" => Ok(Network::Testnet),
            _ => Err(UnknownNetwork(text.trim().to_owned())),
        }
    }
}

#[cfg(test)]
#[path = "tests/network.rs"]
mod tests;
