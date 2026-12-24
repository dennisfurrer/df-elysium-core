//! EL1Read, Elysium's HyperCore read precompile, as installed on Elysium testnet. Kinetiq has not
//! published its interface yet; everything here was read from the chain.
//!
//! - A fork at testnet block [`TESTNET_FIRST_BLOCK`] (2026-12-17 16:00:00 UTC) put precompile code
//!   at `0x...0800` to `0x...08ff` ([`FIRST`] to [`LAST`]) and at `0x...0e15` ([`STATUS`]). ArbOS
//!   stayed at version 61.
//! - `0x809` ([`HEIGHT`]) answers with the HyperCore block height, whatever the calldata
//!   ([`height`]).
//! - `0x800` to `0x814` answer HyperCore reads, with HyperEVM's addresses, arguments and answers:
//!   positions, balances, margin, prices, best bid and offer ([`mark_px`], [`position`] and the
//!   others in this module). First seen answering on 2026-12-24; until then they reverted with
//!   `EL1ReadUnavailable(uint8)` ([`unavailable`]), as they still do for a block that is not
//!   recent. [`scan`] calls all 256 addresses in one `eth_call` and tells which ones answer.
//! - A transaction must declare the reads it makes in its access list ([`access_list`]); an
//!   `eth_call` need not.
//! - Each sequenced block records the HyperCore block it is pinned to: ArbOS's `startBlock`
//!   transaction carries a short [`Header`] after its arguments, usually a [`Stamp`] with the
//!   HyperCore height and time ([`header`]).
//! - `status()` at `0xe15` reports how fresh that HyperCore data is ([`status`]).
//!
//! The names of the status fields and states describe what they were seen to do on testnet; they
//! may change when Kinetiq publishes the interface.

mod access;
mod reads;

pub use access::{ACCESS, access_list};
pub use reads::*;

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::U256;
use crate::client::read::Fields;
use crate::client::records::{Block, BlockTransactions, TxKind};
use crate::client::rpc::{CallRequest, RpcError};
use crate::client::{Method, Read, ReadError};
use crate::nitro::ARBOS;
use crate::utils::Address;

/// `0x` and eighteen zero bytes, then `high` and `low`.
const fn at(high: u8, low: u8) -> Address {
    let mut bytes = [0u8; 20];
    bytes[18] = high;
    bytes[19] = low;
    Address::from_bytes(bytes)
}

/// The first address that answers HyperCore reads.
pub const FIRST: Address = at(0x08, 0x00);
/// The last of them: 256 addresses in all.
pub const LAST: Address = at(0x08, 0xff);
/// The read address that answers with the HyperCore block height.
pub const HEIGHT: Address = at(0x08, 0x09);
/// The precompile whose `status()` reports how fresh the HyperCore data is.
pub const STATUS: Address = at(0x0e, 0x15);

/// The first Elysium testnet block with EL1Read's precompiles.
pub const TESTNET_FIRST_BLOCK: u64 = 36_723_025;
/// That block's time, unix seconds: 2026-12-17 16:00:00 UTC.
pub const TESTNET_FIRST_TIME: u64 = 1_797_523_200;

/// Whether `address` is one of the 256 read addresses.
#[must_use]
pub fn is_read_address(address: Address) -> bool {
    let bytes = address.bytes();
    bytes[..18].iter().all(|byte| *byte == 0) && bytes[18] == 0x08
}

/// The revert of a read while reads are unavailable: `EL1ReadUnavailable(uint8 reason)`. The name
/// is the node's own: it decodes the revert in its error message.
pub const UNAVAILABLE: [u8; 4] = [0xf8, 0x79, 0xcf, 0x5f];

/// The reason in an `EL1ReadUnavailable` revert's data, if `data` is one. Seen on testnet: `1` in
/// the fork's first block, before any HyperCore data had arrived; `2` while the reads were off, and
/// since then for a block that is not recent.
#[must_use]
pub fn unavailable_reason(data: &[u8]) -> Option<u8> {
    match data {
        [a, b, c, d, word @ ..] if [*a, *b, *c, *d] == UNAVAILABLE && word.len() == 32 => {
            let (high, low) = word.split_at(31);
            high.iter().all(|byte| *byte == 0).then_some(low[0])
        }
        _ => None,
    }
}

/// The reason, if a read failed with `EL1ReadUnavailable`.
#[must_use]
pub fn unavailable(error: &ReadError) -> Option<u8> {
    let ReadError::Rpc(RpcError::Node { error, .. }) = error else { return None };
    let data = crate::utils::hex::decode(error.data.as_deref()?).ok()?;
    unavailable_reason(&data)
}

/// An empty call to [`FIRST`], answered as raw bytes. While reads are off it fails with
/// `EL1ReadUnavailable` ([`unavailable`]). While they are on it fails too, with no data, since
/// `0x800` needs arguments: then [`unavailable`] gives `None`. It says nothing about the other
/// addresses: [`scan`] calls them all.
#[must_use]
pub fn probe() -> Read<Vec<u8>> {
    Read::raw(CallRequest::to(FIRST, Vec::new()), |answer| Ok(answer.to_vec()))
}

/// The HyperCore block height at [`HEIGHT`], the same as [`Status::height`] in the same block.
#[must_use]
pub fn height() -> Read<u64> {
    Read::raw(CallRequest::to(HEIGHT, Vec::new()), |answer| {
        let word: &[u8; 32] =
            answer.try_into().map_err(|_| AbiError::Type(format!("height: {} bytes, not one word", answer.len())))?;
        if word[..24].iter().any(|byte| *byte != 0) {
            return Err(AbiError::Type("height: more than 64 bits".to_owned()));
        }
        word64(word, 24).ok_or_else(|| AbiError::Type("height: not one word".to_owned()))
    })
}

/// What one read address answered in a [`scan`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scanned {
    pub address: Address,
    /// Whether the call succeeded.
    pub success: bool,
    /// How many bytes it returned or reverted with.
    pub size: u64,
    /// The first of those bytes, 64 at most.
    pub data: Vec<u8>,
}

impl Scanned {
    /// The reason, if the address reverted with `EL1ReadUnavailable`.
    #[must_use]
    pub fn unavailable(&self) -> Option<u8> {
        if self.success { None } else { unavailable_reason(&self.data) }
    }
}

/// The read addresses, [`FIRST`] to [`LAST`].
const ADDRESSES: usize = 256;
/// What the scan returns for each: a word with the success flag above the size, then 64 bytes.
const RECORD: usize = 96;
/// The gas a scan's `eth_call` asks for: 100,000 for each address, and the scan's own.
const SCAN_GAS: u64 = 45_000_000;

/// Calls all 256 read addresses with the same `calldata`, in one `eth_call`, and gives their
/// answers in order. The call runs as init code that is never deployed, so nothing is sent. Each
/// address gets 100,000 gas: one that needs more shows as failed. An address may also fail because
/// `calldata` is not what it expects; [`Scanned::unavailable`] tells the ones that are off.
///
/// Before the fork, and on mainnet, the addresses have no code: every call succeeds with 0 bytes.
#[must_use]
pub fn scan(calldata: &[u8]) -> Read<Vec<Scanned>> {
    let call = CallRequest { gas: Some(SCAN_GAS), data: scan_code(calldata), ..CallRequest::default() };
    Read::raw(call, |answer| {
        if answer.len() != ADDRESSES * RECORD {
            return Err(AbiError::Type(format!("scan: {} bytes, not {}", answer.len(), ADDRESSES * RECORD)));
        }
        (0u8..=255).zip(answer.chunks_exact(RECORD)).map(|(low, record)| scanned(at(0x08, low), record)).collect()
    })
}

fn scanned(address: Address, record: &[u8]) -> Result<Scanned, AbiError> {
    let short = || AbiError::Type("scan: a record cut short".to_owned());
    let success = record.get(15).ok_or_else(short)? == &1;
    let size = word64(record, 24).ok_or_else(short)?;
    let kept = usize::try_from(size).unwrap_or(usize::MAX).min(64);
    let data = record.get(32..32 + kept).ok_or_else(short)?.to_vec();
    Ok(Scanned { address, success, size, data })
}

/// The scan's init code: copies the calldata after it to memory at `0x6000`, calls each address,
/// writes its record at `96 * index` and returns the records.
fn scan_code(calldata: &[u8]) -> Vec<u8> {
    const LENGTH: u8 = 65;
    const LOOP: u8 = 12;
    let [.., a, b, c] = calldata.len().to_be_bytes();
    #[rustfmt::skip]
    let mut code = vec![
        0x62, a, b, c,          // PUSH3 calldata length
        0x60, LENGTH,           // PUSH1 where the calldata starts in the code
        0x61, 0x60, 0x00,       // PUSH2 0x6000
        0x39,                   // CODECOPY
        0x60, 0x00,             // PUSH1 0: the index
        0x5b,                   // JUMPDEST: LOOP
        0x80, 0x60, 0x60, 0x02, // the record's offset, index * 96
        0x60, 0x40,             // PUSH1 64: bytes kept of the answer
        0x81, 0x60, 0x20, 0x01, // where they go: the offset + 32
        0x62, a, b, c,          // PUSH3 calldata length
        0x61, 0x60, 0x00,       // PUSH2 0x6000
        0x85, 0x61, 0x08, 0x00, 0x01, // the address: 0x800 + index
        0x62, 0x01, 0x86, 0xa0, // PUSH3 100,000 gas
        0xfa,                   // STATICCALL
        0x60, 0x80, 0x1b,       // the success flag, shifted left by 128 bits
        0x3d, 0x17,             // OR RETURNDATASIZE
        0x81, 0x52,             // MSTORE at the record's offset
        0x50,                   // POP the offset
        0x60, 0x01, 0x01,       // index + 1
        0x80, 0x61, 0x01, 0x00, 0x11, // 256 > index
        0x60, LOOP, 0x57,       // JUMPI
        0x61, 0x60, 0x00,       // PUSH2 0x6000: 256 records of 96 bytes
        0x60, 0x00,             // PUSH1 0
        0xf3,                   // RETURN
    ];
    code.extend_from_slice(calldata);
    code
}

pub const STATUS_METHOD: Method = Method::new(
    "status()",
    "uint256 state, uint256 halted, uint256 changedAt, uint256 height, uint256 timeMs, uint256 blocksSinceUpdate, uint256 ageMs, uint256 last",
);

/// How fresh the HyperCore data is, as `status()` reported it at a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Status {
    pub state: State,
    /// Whether the second word is not zero: the data had stopped arriving. On testnet it was `1` in
    /// state 3, and `2` and `3` in state 2. [`status_words`] gives the number.
    pub halted: bool,
    /// Unix seconds: when the state last went to 2 or 3, moved between them, or came back.
    pub changed_at: u64,
    /// The HyperCore block of the newest stamp.
    pub height: u64,
    /// That HyperCore block's time, unix milliseconds.
    pub time_ms: u64,
    /// Blocks since the HyperCore height last moved on; `0` while it moves every block.
    pub blocks_since_update: u64,
    /// This block's time minus the HyperCore block's time, in milliseconds: about 200 to 400
    /// while the data flows.
    pub age_ms: u64,
    /// The last word, `0` at every block read so far.
    pub last: U256,
}

impl Status {
    /// Whether the data is current: state [`State::Fresh`], not halted, and at most `max_age_ms`
    /// old. The reads answer with the last data they had even when it is old, so check this first.
    #[must_use]
    pub fn is_fresh(&self, max_age_ms: u64) -> bool {
        self.state == State::Fresh && !self.halted && self.age_ms <= max_age_ms
    }
}

/// The state `status()` reports. Thresholds as seen on testnet on 2026-12-18. State 2 was seen
/// during the stall of 2026-12-24, with data from about 90 s to an hour old; it reads as
/// `Other(2)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    /// 0: the data is current.
    Fresh,
    /// 1: the data is more than about 2 s old, or no stamp has arrived yet.
    Lagging,
    /// 3: the data is more than about 40 s old and the sequencer has stopped stamping blocks.
    Stale,
    /// Any other value, such as 2.
    Other(u64),
}

impl State {
    #[must_use]
    pub const fn from_code(code: u64) -> State {
        match code {
            0 => State::Fresh,
            1 => State::Lagging,
            3 => State::Stale,
            other => State::Other(other),
        }
    }

    #[must_use]
    pub const fn code(self) -> u64 {
        match self {
            State::Fresh => 0,
            State::Lagging => 1,
            State::Stale => 3,
            State::Other(other) => other,
        }
    }
}

/// `status()` at [`STATUS`].
#[must_use]
pub fn status() -> Read<Status> {
    Read::new(STATUS, &STATUS_METHOD, &[], |answer| {
        let tokens = STATUS_METHOD.answer(answer)?;
        let mut fields = Fields::of("status", &tokens);
        let state = State::from_code(fields.u64()?);
        let halted = fields.u64()? != 0;
        Ok(Status {
            state,
            halted,
            changed_at: fields.u64()?,
            height: fields.u64()?,
            time_ms: fields.u64()?,
            blocks_since_update: fields.u64()?,
            age_ms: fields.u64()?,
            last: fields.uint()?,
        })
    })
}

/// `status()`'s eight words as numbers, in the order of [`Status`]'s fields.
#[must_use]
pub fn status_words() -> Read<[U256; 8]> {
    Read::new(STATUS, &STATUS_METHOD, &[], |answer| {
        let tokens = STATUS_METHOD.answer(answer)?;
        let mut fields = Fields::of("status", &tokens);
        let mut words = [U256::ZERO; 8];
        for word in &mut words {
            *word = fields.uint()?;
        }
        Ok(words)
    })
}

/// ArbOS's `startBlock(uint256,uint64,uint64,uint64)`, the internal transaction that opens every
/// block.
pub const START_BLOCK: [u8; 4] = [0x6b, 0xf6, 0xa4, 0x2d];

/// What a sequenced block carries after `startBlock`'s four arguments: a version byte, the
/// milliseconds of the block's time, and one record. Blocks from the delayed inbox (deposits,
/// retryables) carry none.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Header {
    /// `2` on testnet.
    pub version: u8,
    /// The milliseconds of the block's time, which the block's `timestamp` rounds down to seconds.
    pub millis: u16,
    pub record: Record,
}

impl Header {
    /// The block's time in unix milliseconds, given its `timestamp` in seconds.
    #[must_use]
    pub fn time_ms(&self, timestamp: u64) -> Option<u64> {
        timestamp.checked_mul(1000)?.checked_add(u64::from(self.millis))
    }

    /// The stamp, if the record is one.
    #[must_use]
    pub fn stamp(&self) -> Option<&Stamp> {
        match &self.record {
            Record::Stamp(stamp) => Some(stamp),
            _ => None,
        }
    }
}

/// The record a block's [`Header`] carries, by its four-byte tag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Record {
    /// No record: the sequencer had no fresh HyperCore data for this block.
    Empty,
    /// `EL1R`: the HyperCore block this one is pinned to.
    Stamp(Stamp),
    /// `EL1S`: seen once on testnet, with code 1, in the block where `status()` first reported
    /// [`State::Stale`].
    StateChange { block: u64, code: u8 },
    /// A tag not seen yet, and the bytes after it.
    Other { tag: [u8; 4], body: Vec<u8> },
}

/// The HyperCore block an Elysium block is pinned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Stamp {
    /// The Elysium block it was written in.
    pub block: u64,
    /// The HyperCore block.
    pub height: u64,
    /// The HyperCore block's time, unix milliseconds.
    pub time_ms: u64,
}

impl Stamp {
    /// How old the HyperCore data was when the block was made, in milliseconds, given the block's
    /// time in milliseconds ([`Header::time_ms`]). `0` if the HyperCore block is the later one.
    #[must_use]
    pub const fn age_ms(&self, block_time_ms: u64) -> u64 {
        block_time_ms.saturating_sub(self.time_ms)
    }
}

const ARGS: usize = 4 + 4 * 32;

/// The [`Header`] in a `startBlock` transaction's input, if it carries one.
#[must_use]
pub fn parse(input: &[u8]) -> Option<Header> {
    if input.get(..4)? != START_BLOCK {
        return None;
    }
    let rest = input.get(ARGS..)?;
    let (&version, rest) = rest.split_first()?;
    let millis = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]);
    let (&length, rest) = rest.get(2..)?.split_first()?;
    let body = rest.get(..usize::from(length))?;
    let record = match body {
        [] => Record::Empty,
        [b'E', b'L', b'1', b'R', rest @ ..] if rest.len() == 24 => {
            Record::Stamp(Stamp { block: word64(rest, 0)?, height: word64(rest, 8)?, time_ms: word64(rest, 16)? })
        }
        [b'E', b'L', b'1', b'S', rest @ ..] if rest.len() == 9 => {
            Record::StateChange { block: word64(rest, 0)?, code: rest[8] }
        }
        [a, b, c, d, rest @ ..] => Record::Other { tag: [*a, *b, *c, *d], body: rest.to_vec() },
        _ => return None,
    };
    Some(Header { version, millis, record })
}

/// The [`Header`] of a block read with its transactions in full, if it carries one.
#[must_use]
pub fn header(block: &Block) -> Option<Header> {
    let BlockTransactions::Full(transactions) = &block.transactions else { return None };
    let first = transactions.first()?;
    if first.tx_kind() != TxKind::Internal || first.from != ARBOS {
        return None;
    }
    parse(&first.input)
}

fn word64(bytes: &[u8], at: usize) -> Option<u64> {
    let eight: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
    Some(u64::from_be_bytes(eight))
}

#[cfg(test)]
#[path = "tests/el1read.rs"]
mod tests;
