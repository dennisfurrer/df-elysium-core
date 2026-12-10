//! HYPE, ERC-20s and messages between HyperEVM and Elysium, both ways: HYPE and messages through
//! the rollup's own contracts on the parent chain ([`Contracts`]), ERC-20s through the token
//! bridge's routers ([`TokenBridge`]), and HyperEVM tokens on to HyperCore through deposit
//! wallets.
//!
//! - [`mod@deposit`]: HYPE in, through the inbox, and the deposit's hash on Elysium before it lands.
//! - [`retryable`]: a call on Elysium paid for on HyperEVM, and its ticket id.
//! - [`mod@withdraw`]: HYPE or a call out, through ArbSys, and the sends a receipt logged.
//! - [`mod@claim`]: a withdrawal executed on the parent chain once an assertion past it is confirmed.
//! - [`message`]: what the parent chain logged for each message in.
//! - [`alias`]: how a parent-chain sender is named on Elysium.
//! - [`token`]: ERC-20s both ways through the gateway routers: HyperEVM tokens to Elysium, and
//!   Elysium tokens to HyperEVM as mirrors.
//! - [`mirror`]: an Elysium token's wallet and mirror, and setting the pair up.
//! - [`hypercore`]: HyperCore deposit wallets, between a HyperEVM token and its HyperCore spot
//!   token.
//! - [`contracts`]: the rollup's contracts, the token bridge's routers, gateways and factories, and
//!   the canonical WHYPE and USDC.
//!
//! Parent-chain reads go through df-hyperliquid-core's [`Rpc`](crate::client::Rpc) to HyperEVM
//! ([`Network::hyperliquid`](crate::client::Network::hyperliquid)), and calls there are sent on
//! [`Network::parent_chain_id`](crate::client::Network::parent_chain_id). HyperEVM answers
//! `eth_getLogs` over at most 50 blocks.

pub mod alias;
pub mod claim;
pub mod contracts;
pub mod deposit;
pub mod hypercore;
pub mod message;
pub mod mirror;
pub mod retryable;
pub mod token;
pub mod withdraw;

pub use alias::{ALIAS_OFFSET, apply_alias, undo_alias};
pub use claim::{Claim, ClaimError, Confirmed, claim};
pub use contracts::{Contracts, TokenBridge, Tokens};
pub use deposit::{Deposit, deposit, deposit_wei};
pub use message::{Message, MessageKind};
pub use retryable::{Retryable, Ticket, submission_fee};
pub use token::TokenFees;
pub use withdraw::{Withdrawal, withdraw};
