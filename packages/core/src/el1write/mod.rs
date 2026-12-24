//! EL1Write: orders and other actions on HyperCore, sent by a contract on Elysium. **Alpha, testnet
//! only**: on 2026-12-24 mainnet had no code at its addresses. Interfaces and fees can change.
//! Kinetiq's docs: <https://elysium.kinetiq.xyz/docs/el1write>.
//!
//! 1. **Link.** The account that calls the lane, the emitter, names the HyperCore account it trades
//!    for ([`set_link`]). That HyperCore account approves a trading key called the agent, which
//!    Kinetiq's signing service holds. The agent can place and cancel orders and cannot withdraw.
//!    [`agent`] works its address out.
//! 2. **Submit.** The emitter calls a [`Lane`] with an [`Action`]'s payload ([`emit_intent`]). The lane
//!    answers an intent id and logs an [`Intent`]. The call succeeding says nothing about HyperCore:
//!    the action is signed and sent afterwards.
//! 3. **Find out.** Read the order back with [`order_by_cloid`](crate::el1read::order_by_cloid), its
//!    client id from [`cloid_for`]; or ask for a callback ([`Options`]), which comes as an [`Answer`]
//!    and, for an order that rests, as [`FillReport`]s. Anyone can call a receiver, so it has to check
//!    who signed: [`Answer::signer`].
//!
//! No answer is not a refusal: an order can still arrive. Placing it again can trade twice.
//!
//! Two things here are observed on testnet and not in Kinetiq's docs, so they can change without
//! notice: how an agent's address is made ([`agent`]) and what an agent signs in a callback
//! ([`Answer`], [`BatchAnswer`]). Kinetiq's own code for both is in its private library, `elysium-lib`.
//! What a fill report is signed over is not known here: nothing in this crate can tell a real one from
//! a made up one.

mod action;
pub mod agent;
mod answer;
#[cfg(feature = "sign")]
mod derive;
mod errors;
mod fill;
mod intent;
mod lane;
mod options;
mod registry;
mod verdict;

pub use action::{Action, BadAction, MAX_BATCH, Modify, Order, action_id};
pub use answer::{Answer, BatchAnswer, Element, VERDICT_DISPATCHER, dispatched, dispatched_batches};
pub use df_hyperliquid_core::client::evm::corewriter::{Abstraction, BorrowLendOp, ORDER_DECIMALS, OutcomeOp, Tif};
pub use errors::{ERRORS, LaneError, lane_error};
pub use fill::{FillReport, REPORT_LENGTH};
pub use intent::{
    CALLBACK_ESCROW_FUNDED, CALLBACK_ESCROW_REFUNDED, CALLBACK_ESCROW_RESERVED, CALLBACK_ESCROW_WITHDRAWN,
    CALLBACK_REQUESTED, FILLS_ADDED, FILLS_REQUESTED, INTENT, Intent, SUBMITTER_DECLARED, batch_cloid, cloid_for,
    intent, intents,
};
pub use lane::{
    CALLBACK_BALANCE_OF, CALLBACK_REFUNDABLE_OF, DECLARE_SUBMITTER, EMIT_INTENT, EMIT_INTENT_WITH_CONFIRMATIONS,
    EMIT_INTENT_WITH_OPTIONS, FOLLOW_OPERATOR, FOLLOWS_OPERATOR, FUND_CALLBACKS, Lane, NEXT_INTENT_ID,
    SUBMITTER_IN_FORCE, SUBMITTER_OF, Submitters, WITHDRAW_CALLBACKS, callback_balance, callback_refundable,
    emit_intent, emit_intent_with_confirmations, emit_intent_with_options, follow_operator, follows_operator,
    fund_callbacks, next_intent_id, revoke_submitter, submitter_in_force, submitters, withdraw_callbacks,
};
pub use options::{MAX_CONFIRMATIONS, Options};
pub use registry::{
    ADVANCE_HIGHEST_R, CALLBACK_COLLECTOR, CALLBACK_COST_OF, FILL_CALLBACK_COST, HIGHEST_R_ADVANCED, IS_LANE, LANES,
    LINK_OF, LINK_SET, Link, MAX_CALLBACK_GAS, MIN_CALLBACK_GAS, MIN_CALLBACK_GAS_PRICE, REGISTRY, SET_LINK,
    advance_highest_r, callback_collector, callback_cost, fill_callback_cost, is_lane, lanes, link_of,
    max_callback_gas, min_callback_gas, min_callback_gas_price, set_link,
};
pub use verdict::{ElementStatus, ON_BATCH_VERDICT, ON_FILL_VERDICT, ON_VERDICT, Verdict};
