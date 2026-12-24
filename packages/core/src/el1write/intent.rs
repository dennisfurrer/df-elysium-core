//! What a lane logs, and the client ids it gives orders.

use crate::B256;
use crate::client::read::Fields;
use crate::client::{BadLog, Event, Log};
use crate::utils::{Address, keccak256};

use super::lane::Lane;
use super::registry::Link;

/// An intent was taken.
pub const INTENT: Event = Event::new(
    "Intent(address,bytes32,uint256,uint256,bytes32,bytes32,address,uint64,bytes)",
    "address indexed account, bytes32 indexed intentId, uint256 link, uint256 flags, bytes32 submitter, \
     bytes32 txHash, address origin, uint64 nonce, bytes payload",
);
/// A verdict was asked for on the intent logged before it.
pub const CALLBACK_REQUESTED: Event = Event::new(
    "CallbackRequested(bytes32,address,uint64,uint128,uint128,uint256,uint64,uint64)",
    "bytes32 indexed intentId, address to, uint64 gas, uint128 pricePerGas, uint128 priorityFeePerGas, \
     uint256 maxVerdictFee, uint64 verdictOverheadGas, uint64 fillOverheadGas",
);
/// Fill reports were asked for on a new order.
pub const FILLS_REQUESTED: Event = Event::new(
    "FillsRequested(bytes32,uint8,uint64,uint64,uint256)",
    "bytes32 indexed intentId, uint8 maxFills, uint64 fillGas, uint64 minFillNotional, uint256 maxFillFee",
);
/// More fill reports were asked for with a modification.
pub const FILLS_ADDED: Event = Event::new(
    "FillsAdded(bytes32,uint8,uint8,uint64,uint256)",
    "bytes32 indexed intentId, uint8 addFills, uint8 elements, uint64 fillGas, uint256 maxFillFee",
);
pub const CALLBACK_ESCROW_FUNDED: Event = Event::new(
    "CallbackEscrowFunded(address,address,uint256,uint256)",
    "address indexed account, address indexed funder, uint256 amount, uint256 balance",
);
/// Wei set aside for an intent's callbacks. It names no intent: it is the one logged next.
pub const CALLBACK_ESCROW_RESERVED: Event = Event::new(
    "CallbackEscrowReserved(address,uint256,uint256)",
    "address indexed account, uint256 amount, uint256 balance",
);
/// Callbacks were settled: what came back to the balance, and what they cost.
pub const CALLBACK_ESCROW_REFUNDED: Event = Event::new(
    "CallbackEscrowRefunded(address,uint256,uint256,uint256,uint256)",
    "address indexed account, uint256 refunded, uint256 retired, uint256 balance, uint256 refundable",
);
pub const CALLBACK_ESCROW_WITHDRAWN: Event = Event::new(
    "CallbackEscrowWithdrawn(address,address,uint256,uint256)",
    "address indexed account, address indexed to, uint256 amount, uint256 balance",
);
pub const SUBMITTER_DECLARED: Event = Event::new(
    "SubmitterDeclared(address,bytes32,uint64)",
    "address indexed account, bytes32 instance, uint64 notBeforeParent",
);

/// An intent as its lane logged it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Intent {
    /// The lane, when the log came from one of the two.
    pub lane: Option<Lane>,
    /// The emitter: the account that called the lane.
    pub account: Address,
    pub id: B256,
    /// The link at that moment, which later changes do not touch.
    pub link: Option<Link>,
    /// How many more blocks to wait for before signing.
    pub confirmations: u8,
    /// Whether the agent's later actions wait for this one.
    pub blocking: bool,
    /// The service instance that was to submit it.
    pub submitter: B256,
    /// The transaction; for a retryable's redeem a key made from its ticket.
    pub tx_hash: B256,
    pub origin: Address,
    pub nonce: u64,
    /// The action: [`Action::payload`](super::Action::payload), its id with
    /// [`action_id`](super::action_id). A single order placed without a client id has the one it was
    /// given here; in a batch it still has 0.
    pub payload: Vec<u8>,
}

impl Intent {
    /// The client id of the order it places, when it places one without its own.
    #[must_use]
    pub fn cloid(&self) -> u128 {
        cloid_for(self.id)
    }
}

/// Reads an [`Intent`] from a log. Match [`Intent::lane`] too: any contract can log the same event.
pub fn intent(log: &Log) -> Result<Intent, BadLog> {
    let tokens = INTENT.decode(log)?;
    let abi = |error| BadLog::Abi { event: INTENT.name(), error };
    let mut fields = Fields::of("Intent", &tokens);
    let (account, id) = (fields.address().map_err(abi)?, fields.word().map_err(abi)?);
    let (link, flags) = (fields.uint().map_err(abi)?, fields.uint().map_err(abi)?);
    let low = flags.to_be_bytes()[31];
    Ok(Intent {
        lane: Lane::at(log.address),
        account,
        id,
        link: Link::from_word(link),
        confirmations: low & 0x7f,
        blocking: low & 0x80 != 0,
        submitter: fields.word().map_err(abi)?,
        tx_hash: fields.word().map_err(abi)?,
        origin: fields.address().map_err(abi)?,
        nonce: fields.u64().map_err(abi)?,
        payload: fields.bytes().map_err(abi)?,
    })
}

/// The intents a transaction made, from its receipt's logs, in order. Logs of the same event from
/// other contracts are left out.
#[must_use]
pub fn intents(logs: &[Log]) -> Vec<Intent> {
    logs.iter().filter(|log| Lane::at(log.address).is_some()).filter_map(|log| intent(log).ok()).collect()
}

/// The client id a lane gives a single order placed without one: the upper half of its intent id, or 1
/// if that is zero.
#[must_use]
pub fn cloid_for(intent: B256) -> u128 {
    upper_half(intent.0)
}

/// The client id of a batch's order `index`, counted from 0, placed without one. The lane's log keeps
/// 0 for it.
#[must_use]
pub fn batch_cloid(intent: B256, index: u32) -> u128 {
    let mut input = [0u8; 36];
    input[..32].copy_from_slice(&intent.0);
    input[32..].copy_from_slice(&index.to_be_bytes());
    upper_half(keccak256(&input))
}

fn upper_half(word: [u8; 32]) -> u128 {
    let mut half = [0u8; 16];
    half.copy_from_slice(&word[..16]);
    u128::from_be_bytes(half).max(1)
}

#[cfg(test)]
#[path = "tests/intent.rs"]
mod tests;
