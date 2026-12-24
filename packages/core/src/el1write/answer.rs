//! A callback's answer and who signed it: [`Answer`] for one action, [`BatchAnswer`] for a batch.
//!
//! **Observed, not published.** Kinetiq's docs say the agent signs an answer over the chain, the
//! receiver and the kind of message, and leave the check to `VerdictLib` in their private library. The
//! two digests here were read from the code of receivers on Elysium testnet on 2026-12-24.
//!
//! - [`Answer`]: checked on five real answers. Each recovers to the agent HyperCore lists for the
//!   account.
//! - [`BatchAnswer`]: **not checked against a real batch answer yet.** Do not rely on it alone.
//! - Fill reports are signed over a third layout, which this crate does not know. A
//!   [`FillReport`](super::FillReport) here says what it claims, not that it is true.
//!
//! An answer is only worth its signer. Compare [`Answer::signer`] with the agent saved when the intent
//! was sent, and refuse an intent that was not yours.

use df_hyperliquid_core::client::evm::abi::{self, AbiError, Token};

#[cfg(feature = "sign")]
use crate::account::{SignError, Signature, recover};
use crate::client::Method;
use crate::client::read::Fields;
#[cfg(feature = "sign")]
use crate::utils::hex;
use crate::utils::{Address, keccak256};
use crate::{B256, U256};

use super::verdict::{ElementStatus, ON_BATCH_VERDICT, ON_VERDICT, Verdict};

/// Delivers callbacks on testnet: the `to` of their transactions.
pub const VERDICT_DISPATCHER: Address = Address::from_bytes([
    0xbe, 0x24, 0xc1, 0x7b, 0xd7, 0x73, 0x71, 0x29, 0x60, 0x24, 0x84, 0xd0, 0x28, 0x33, 0x8d, 0x8c, 0xa3, 0xd6, 0xdc,
    0x64,
]);

/// What the hash of an action's answer starts with.
const ANSWER_TAG: [u8; 32] = [
    0x2a, 0x13, 0x68, 0x86, 0x2e, 0x61, 0x7d, 0x38, 0x23, 0x22, 0xc7, 0x9e, 0x0f, 0x7c, 0x94, 0x96, 0x81, 0x64, 0xf3,
    0x5d, 0x2d, 0xe3, 0x32, 0x08, 0xa3, 0x5c, 0xc4, 0x48, 0x0a, 0xa1, 0x7a, 0x4e,
];
/// The same for a batch's.
const BATCH_TAG: [u8; 32] = [
    0xb6, 0xe8, 0x39, 0x95, 0x1d, 0x9f, 0x7b, 0x4a, 0x46, 0xe2, 0x63, 0x8e, 0x1a, 0x79, 0x36, 0x90, 0x0d, 0x64, 0x93,
    0xa3, 0x16, 0x8e, 0xfd, 0x32, 0x8b, 0x7c, 0x81, 0xd0, 0x4f, 0x23, 0x74, 0x5f,
];

/// What `onVerdict` tells a receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    /// The contract it is for: the emitter.
    pub receiver: Address,
    pub intent: B256,
    pub status: Verdict,
    /// `0` unless HyperCore took or refused the action. Not the exact block of a trade.
    pub core_height: u64,
    /// What traded at once, times 1e8.
    pub filled_sz: u128,
    /// `r`, `s` and `v`.
    pub signature: [u8; 65],
}

impl Answer {
    /// From the calldata of a call to `receiver`'s `onVerdict`.
    pub fn decode(receiver: Address, calldata: &[u8]) -> Result<Answer, AbiError> {
        let tokens = arguments(&ON_VERDICT, calldata)?;
        let mut fields = Fields::of("onVerdict", &tokens);
        Ok(Answer {
            receiver,
            intent: fields.word()?,
            status: Verdict::from_code(fields.u8()?),
            core_height: fields.u64()?,
            filled_sz: fields.u128()?,
            signature: signature(&fields.bytes()?)?,
        })
    }

    /// What the agent signed, on the Elysium chain numbered `chain`.
    #[must_use]
    pub fn digest(&self, chain: u64) -> [u8; 32] {
        let mut input = head(&ANSWER_TAG, chain, self.receiver, self.intent, self.status, self.core_height);
        input.extend_from_slice(&self.filled_sz.to_be_bytes());
        keccak256(&input)
    }

    /// Who signed it: the emitter's agent, if the answer is real.
    ///
    /// An account that has not approved its agent is answered too, with [`Verdict::NotSubmitted`]. So
    /// this is the way to learn any emitter's agent: ask for a verdict on an intent and read who signed
    /// it.
    #[cfg(feature = "sign")]
    pub fn signer(&self, chain: u64) -> Result<Address, SignError> {
        signer(&self.digest(chain), &self.signature)
    }
}

/// One element of a batch's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Element {
    pub status: ElementStatus,
    /// The order's client id, or for a cancel the client id or order id it named.
    pub key: u128,
    pub oid: u64,
    /// What traded at once, times 1e8.
    pub filled_sz: u128,
}

/// What `onBatchVerdict` tells a receiver. Its digest has **not been checked against a real one**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchAnswer {
    pub receiver: Address,
    pub intent: B256,
    pub status: Verdict,
    pub core_height: u64,
    /// In the order the batch had them.
    pub elements: Vec<Element>,
    pub signature: [u8; 65],
}

impl BatchAnswer {
    /// From the calldata of a call to `receiver`'s `onBatchVerdict`.
    pub fn decode(receiver: Address, calldata: &[u8]) -> Result<BatchAnswer, AbiError> {
        let tokens = arguments(&ON_BATCH_VERDICT, calldata)?;
        let mut fields = Fields::of("onBatchVerdict", &tokens);
        let (intent, status) = (fields.word()?, Verdict::from_code(fields.u8()?));
        let core_height = fields.u64()?;
        let (statuses, keys) = (fields.items()?, fields.items()?);
        let (oids, filled) = (fields.items()?, fields.items()?);
        let count = statuses.len();
        if [keys, oids, filled].iter().any(|list| list.len() != count) || count > usize::from(u8::MAX) {
            return Err(AbiError::Type("onBatchVerdict: lists of different lengths".to_owned()));
        }
        let element = |index: usize| {
            Some(Element {
                status: ElementStatus::from_code(statuses.get(index).and_then(Token::as_u8)?),
                key: keys.get(index).and_then(Token::as_u128)?,
                oid: oids.get(index).and_then(Token::as_u64)?,
                filled_sz: filled.get(index).and_then(Token::as_u128)?,
            })
        };
        let elements = (0..count).map(element).collect::<Option<_>>();
        let elements = elements.ok_or_else(|| AbiError::Type("onBatchVerdict: an element".to_owned()))?;
        let signature = signature(&fields.bytes()?)?;
        Ok(BatchAnswer { receiver, intent, status, core_height, elements, signature })
    }

    /// What the agent signs, as receivers' code has it. `None` for more than 255 elements, which no
    /// batch has.
    #[must_use]
    pub fn digest(&self, chain: u64) -> Option<[u8; 32]> {
        let mut packed = Vec::with_capacity(self.elements.len() * 41);
        for element in &self.elements {
            packed.push(element.status.code());
            packed.extend_from_slice(&element.key.to_be_bytes());
            packed.extend_from_slice(&element.oid.to_be_bytes());
            packed.extend_from_slice(&element.filled_sz.to_be_bytes());
        }
        let mut input = head(&BATCH_TAG, chain, self.receiver, self.intent, self.status, self.core_height);
        input.push(u8::try_from(self.elements.len()).ok()?);
        input.extend_from_slice(&keccak256(&packed));
        Some(keccak256(&input))
    }

    /// Who signed it, if the digest is what it was read to be.
    #[cfg(feature = "sign")]
    pub fn signer(&self, chain: u64) -> Result<Address, SignError> {
        signer(&self.digest(chain).ok_or(SignError::Unrecoverable)?, &self.signature)
    }
}

/// `dispatch(bytes)`, the call that delivers callbacks.
const DISPATCH: Method = Method::new("dispatch(bytes)", "");
/// The first byte of an item that carries an action's answer.
const SINGLE: u8 = 2;

/// The answers a transaction to [`VERDICT_DISPATCHER`] delivered, from its input. One transaction can
/// carry several. It stops at the first item that is not an action's answer, since how long a batch's
/// or a fill's is packed is not known: a batch's receiver has to read its own calldata.
#[must_use]
pub fn dispatched(input: &[u8]) -> Vec<Answer> {
    let Ok(tokens) = arguments(&DISPATCH, input) else { return Vec::new() };
    let [Token::Bytes(items)] = tokens.as_slice() else { return Vec::new() };
    let mut items = items.as_slice();
    let mut answers = Vec::new();
    while let Some((answer, rest)) = item(items) {
        answers.push(answer);
        items = rest;
    }
    answers
}

/// One packed answer: its kind, the receiver, the gas for it in four bytes, then what `onVerdict` takes.
fn item(items: &[u8]) -> Option<(Answer, &[u8])> {
    let (&kind, rest) = items.split_first()?;
    if kind != SINGLE {
        return None;
    }
    let (receiver, rest) = rest.split_first_chunk::<20>()?;
    let (_gas, rest) = rest.split_first_chunk::<4>()?;
    let (intent, rest) = rest.split_first_chunk::<32>()?;
    let (status, rest) = rest.split_first()?;
    let (core_height, rest) = rest.split_first_chunk::<8>()?;
    let (filled_sz, rest) = rest.split_first_chunk::<16>()?;
    let (signature, rest) = rest.split_first_chunk::<65>()?;
    let answer = Answer {
        receiver: Address::from_bytes(*receiver),
        intent: B256(*intent),
        status: Verdict::from_code(*status),
        core_height: u64::from_be_bytes(*core_height),
        filled_sz: u128::from_be_bytes(*filled_sz),
        signature: *signature,
    };
    Some((answer, rest))
}

/// What both digests start with, packed.
fn head(tag: &[u8; 32], chain: u64, receiver: Address, intent: B256, status: Verdict, core_height: u64) -> Vec<u8> {
    let mut input = Vec::with_capacity(160);
    input.extend_from_slice(tag);
    input.extend_from_slice(&U256::from_u64(chain).to_be_bytes());
    input.extend_from_slice(receiver.bytes());
    input.extend_from_slice(&intent.0);
    input.push(status.code());
    input.extend_from_slice(&core_height.to_be_bytes());
    input
}

/// The arguments in a call's data, read against the method's own signature.
fn arguments(method: &Method, calldata: &[u8]) -> Result<Vec<Token>, AbiError> {
    let selector = method.selector();
    let Some((_, args)) = calldata.split_first_chunk::<4>().filter(|(found, _)| **found == selector) else {
        return Err(AbiError::Type(format!("not a call to {}", method.signature)));
    };
    let types = method.signature.split_once('(').and_then(|(_, types)| types.strip_suffix(')')).unwrap_or_default();
    abi::decode(&abi::params(types)?, args)
}

fn signature(bytes: &[u8]) -> Result<[u8; 65], AbiError> {
    bytes.try_into().map_err(|_| AbiError::Type(format!("a signature of {} bytes, not 65", bytes.len())))
}

#[cfg(feature = "sign")]
fn signer(digest: &[u8; 32], signature: &[u8; 65]) -> Result<Address, SignError> {
    recover(digest, &Signature::from_hex(&hex::encode_prefixed(signature))?)
}

#[cfg(test)]
#[path = "tests/answer.rs"]
mod tests;
