//! The two lanes: submitting, what an intent's id will be, who submits for an account, and the balance
//! that pays for callbacks. Each lane has its own submitter and balance.

use df_hyperliquid_core::client::evm::abi::Token;

use crate::client::read::{Fields, one, one_word};
use crate::client::{Arg, Call, Method, Read};
use crate::utils::Address;
use crate::{B256, U256};

use super::options::Options;

pub const EMIT_INTENT: Method = Method::new("emitIntent(bytes)", "bytes32 intentId");
pub const EMIT_INTENT_WITH_CONFIRMATIONS: Method =
    Method::new("emitIntentWithConfirmations(bytes,uint8)", "bytes32 intentId");
pub const EMIT_INTENT_WITH_OPTIONS: Method = Method::new(
    "emitIntentWithOptions(bytes,(uint8,address,uint64,uint64,uint64,uint256,uint256,bool,uint8,uint64,uint64,uint8))",
    "bytes32 intentId",
);
pub const NEXT_INTENT_ID: Method = Method::new("nextIntentId(address,bytes)", "bytes32 intentId");
pub const SUBMITTER_IN_FORCE: Method = Method::new("submitterInForce(address)", "bytes32 instance");
pub const SUBMITTER_OF: Method =
    Method::new("submitterOf(address)", "bytes32 inForce, bytes32 pending, uint64 notBeforeParent");
pub const FOLLOWS_OPERATOR: Method = Method::new("followsOperator(address)", "bool");
pub const FOLLOW_OPERATOR: Method = Method::new("followOperator(uint64)", "");
pub const DECLARE_SUBMITTER: Method = Method::new("declareSubmitter(bytes32,uint64)", "");
pub const CALLBACK_BALANCE_OF: Method = Method::new("callbackBalanceOf(address)", "uint256 balance");
pub const CALLBACK_REFUNDABLE_OF: Method = Method::new("callbackRefundableOf(address)", "uint256 refundable");
pub const FUND_CALLBACKS: Method = Method::new("fundCallbacks(address)", "");
pub const WITHDRAW_CALLBACKS: Method = Method::new("withdrawCallbacks(uint256)", "");

/// A precompile that takes intents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lane {
    /// `0x3333`: signed on the sequencer's word that the block is on Elysium.
    Canonical,
    /// `0x3334`: signed once a second network has attested to the block too, which takes longer.
    Attested,
}

impl Lane {
    pub const ALL: [Lane; 2] = [Lane::Canonical, Lane::Attested];

    #[must_use]
    pub const fn address(self) -> Address {
        let mut bytes = [0u8; 20];
        bytes[18] = 0x33;
        bytes[19] = match self {
            Lane::Canonical => 0x33,
            Lane::Attested => 0x34,
        };
        Address::from_bytes(bytes)
    }

    /// The lane at an address, such as a log's.
    #[must_use]
    pub fn at(address: Address) -> Option<Lane> {
        Lane::ALL.into_iter().find(|lane| lane.address() == address)
    }

    fn call(self, method: &Method, args: &[Arg<'_>], value: U256) -> Call {
        Call { to: Some(self.address()), value, data: method.calldata(args) }
    }
}

/// Submits `payload` ([`Action::payload`](super::Action::payload)) for the caller, without a callback.
/// The caller needs a [`Link`](super::Link). It answers the intent's id; the id to follow is the one in
/// the mined transaction's [`Intent`](super::Intent).
#[must_use]
pub fn emit_intent(lane: Lane, payload: &[u8]) -> Call {
    lane.call(&EMIT_INTENT, &[Arg::Bytes(payload)], U256::ZERO)
}

/// The same, signed only after `confirmations` more blocks.
#[must_use]
pub fn emit_intent_with_confirmations(lane: Lane, payload: &[u8], confirmations: u8) -> Call {
    let args = [Arg::Bytes(payload), Arg::u64(u64::from(confirmations))];
    lane.call(&EMIT_INTENT_WITH_CONFIRMATIONS, &args, U256::ZERO)
}

/// The same with `options`, and `value` wei added to the caller's callback balance first.
#[must_use]
pub fn emit_intent_with_options(lane: Lane, payload: &[u8], options: &Options, value: U256) -> Call {
    let mut args = vec![Arg::Bytes(payload)];
    args.extend(options.args());
    lane.call(&EMIT_INTENT_WITH_OPTIONS, &args, value)
}

/// The id `account`'s next intent with `payload` would have in the transaction asking. An `eth_call`
/// is not the transaction that will be sent, so this is not an order's id ahead of time.
#[must_use]
pub fn next_intent_id(lane: Lane, account: Address, payload: &[u8]) -> Read<B256> {
    Read::new(lane.address(), &NEXT_INTENT_ID, &[Arg::Address(account), Arg::Bytes(payload)], |answer| {
        one_word(&NEXT_INTENT_ID, answer)
    })
}

/// The service instance that submits `account`'s intents now. Zero when there is none, and then the
/// lane refuses them.
#[must_use]
pub fn submitter_in_force(lane: Lane, account: Address) -> Read<B256> {
    Read::new(lane.address(), &SUBMITTER_IN_FORCE, &[Arg::Address(account)], |answer| {
        one_word(&SUBMITTER_IN_FORCE, answer)
    })
}

/// What an account declared of its submitter. All zero while it follows the operator, although one is
/// in force: [`submitter_in_force`] names that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Submitters {
    pub in_force: B256,
    pub pending: B256,
    /// The parent chain's block the pending one starts at.
    pub not_before_parent: u64,
}

#[must_use]
pub fn submitters(lane: Lane, account: Address) -> Read<Submitters> {
    Read::new(lane.address(), &SUBMITTER_OF, &[Arg::Address(account)], |answer| {
        let tokens = SUBMITTER_OF.answer(answer)?;
        let mut fields = Fields::of("submitterOf", &tokens);
        Ok(Submitters { in_force: fields.word()?, pending: fields.word()?, not_before_parent: fields.u64()? })
    })
}

/// Whether `account` leaves the choice of submitter to the operator, as every account does at first.
#[must_use]
pub fn follows_operator(lane: Lane, account: Address) -> Read<bool> {
    Read::new(lane.address(), &FOLLOWS_OPERATOR, &[Arg::Address(account)], |answer| {
        one(&FOLLOWS_OPERATOR, answer, Token::as_bool)
    })
}

/// Lets nobody submit for the caller from a later block of the parent chain on.
#[must_use]
pub fn revoke_submitter(lane: Lane, not_before_parent: u64) -> Call {
    lane.call(&DECLARE_SUBMITTER, &[Arg::Word(B256::default()), Arg::u64(not_before_parent)], U256::ZERO)
}

/// Follows the operator's choice again from a later block of the parent chain on.
#[must_use]
pub fn follow_operator(lane: Lane, not_before_parent: u64) -> Call {
    lane.call(&FOLLOW_OPERATOR, &[Arg::u64(not_before_parent)], U256::ZERO)
}

/// The wei `account` can still spend on callbacks on this lane.
#[must_use]
pub fn callback_balance(lane: Lane, account: Address) -> Read<U256> {
    Read::new(lane.address(), &CALLBACK_BALANCE_OF, &[Arg::Address(account)], |answer| {
        one(&CALLBACK_BALANCE_OF, answer, Token::as_u256)
    })
}

/// The wei set aside for callbacks that are not settled yet. Part of it will be spent.
#[must_use]
pub fn callback_refundable(lane: Lane, account: Address) -> Read<U256> {
    Read::new(lane.address(), &CALLBACK_REFUNDABLE_OF, &[Arg::Address(account)], |answer| {
        one(&CALLBACK_REFUNDABLE_OF, answer, Token::as_u256)
    })
}

/// Adds `value` wei to `account`'s callback balance. Anyone may pay.
#[must_use]
pub fn fund_callbacks(lane: Lane, account: Address, value: U256) -> Call {
    lane.call(&FUND_CALLBACKS, &[Arg::Address(account)], value)
}

/// Takes `amount` wei of the caller's callback balance back.
#[must_use]
pub fn withdraw_callbacks(lane: Lane, amount: U256) -> Call {
    lane.call(&WITHDRAW_CALLBACKS, &[Arg::Uint(amount)], U256::ZERO)
}

#[cfg(test)]
#[path = "tests/lane.rs"]
mod tests;
