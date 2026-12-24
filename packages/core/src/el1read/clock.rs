//! The HyperCore block each Elysium block is pinned to, Elysium's own time in milliseconds, and what
//! a read costs: the views at `0xe15` beside [`health`](super::health()). None of them needs an access
//! list, and unlike the reads they answer for older Elysium blocks too.

use df_hyperliquid_core::client::evm::abi::{AbiError, Token};

use crate::client::read::{Fields, one};
use crate::client::{Arg, Event, Method, Read};
use crate::utils::Address;

use super::STATUS;

const SNAPSHOT: &str = "uint64 height, uint64 timestampMs, uint64 pinnedAt, uint64 pinnedBlock, uint64 epoch";

pub const CORE_BLOCK: Method = Method::new("coreBlock(uint64)", SNAPSHOT);
pub const CORE_BLOCK_AT: Method = Method::new("coreBlockAt(uint64)", SNAPSHOT);
pub const REQUIRE_LIVE: Method = Method::new("requireLive(uint64)", "uint64 coreHeight, uint64 coreTimeMs");
pub const BLOCK_TIME_MS: Method = Method::new("blockTimeMs()", "uint64 timeMs");
pub const READ_COST: Method = Method::new("readCost(address,uint64,uint64)", "uint64 gas, uint64 calldataGas");

/// The chain's owner started a new epoch: heights saved before it no longer compare.
pub const RESET: Event = Event::new("Reset(uint64,uint64)", "uint64 lastHeight, uint64 floor");
/// The chain's owner changed the limits a pin is held to; 0 is the default.
pub const PIN_LIMITS_SET: Event = Event::new(
    "PinLimitsSet(uint64,uint64,uint64,uint64)",
    "uint64 maxCoreRate, uint64 reachSlack, uint64 maxPinAgeMs, uint64 maxClockSkewMs",
);
/// The chain's owner changed what reads cost; 0 is the default.
pub const READ_GAS_SET: Event = Event::new("ReadGasSet(uint64,uint64)", "uint64 baseGas, uint64 byteGas");
/// The chain's owner changed the age past which the data is lagging; 0 is the default, 2,000 ms.
pub const STATUS_LAG_SET: Event = Event::new("StatusLagSet(uint64)", "uint64 lagMs");

/// How many pins [`core_block`] and [`core_block_at`] go back.
pub const PINS: u64 = 36_000;

/// A pin: the HyperCore block an Elysium block took its data from. Several Elysium blocks can share
/// one, and a pin can skip HyperCore heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Snapshot {
    /// The HyperCore block.
    pub height: u64,
    /// Its time, unix milliseconds.
    pub time_ms: u64,
    /// The Elysium time of the pin, unix seconds.
    pub pinned_at: u64,
    /// The Elysium block that made it.
    pub pinned_block: u64,
    /// Which run of heights it belongs to. Heights of two epochs do not compare.
    pub epoch: u64,
}

fn snapshot(answer: &[u8]) -> Result<Snapshot, AbiError> {
    let tokens = CORE_BLOCK.answer(answer)?;
    let mut fields = Fields::of("coreBlock", &tokens);
    Ok(Snapshot {
        height: fields.u64()?,
        time_ms: fields.u64()?,
        pinned_at: fields.u64()?,
        pinned_block: fields.u64()?,
        epoch: fields.u64()?,
    })
}

/// The pin `pins_ago` before the latest, which is 0. Past [`PINS`] it is refused with
/// [`Refusal::NotAvailable`](super::Refusal).
#[must_use]
pub fn core_block(pins_ago: u64) -> Read<Snapshot> {
    Read::new(STATUS, &CORE_BLOCK, &[Arg::u64(pins_ago)], snapshot)
}

/// The newest pin at or below HyperCore height `at`.
#[must_use]
pub fn core_block_at(at: u64) -> Read<Snapshot> {
    Read::new(STATUS, &CORE_BLOCK_AT, &[Arg::u64(at)], snapshot)
}

/// The HyperCore block [`require_live`] let through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Live {
    pub height: u64,
    /// Its time, unix milliseconds.
    pub time_ms: u64,
}

/// The latest pin, or a revert with [`Refusal::NotLive`](super::Refusal) when there is none, an outage
/// is reported or it is older than `max_age_ms`. What a contract calls before it uses a price.
#[must_use]
pub fn require_live(max_age_ms: u64) -> Read<Live> {
    Read::new(STATUS, &REQUIRE_LIVE, &[Arg::u64(max_age_ms)], |answer| {
        let tokens = REQUIRE_LIVE.answer(answer)?;
        let mut fields = Fields::of("requireLive", &tokens);
        Ok(Live { height: fields.u64()?, time_ms: fields.u64()? })
    })
}

/// The Elysium block's time in unix milliseconds. Blocks next to each other can share one.
#[must_use]
pub fn block_time_ms() -> Read<u64> {
    Read::new(STATUS, &BLOCK_TIME_MS, &[], |answer| one(&BLOCK_TIME_MS, answer, Token::as_u64))
}

/// What a read costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ReadCost {
    /// The gas to give it. With less it fails; what it does not use comes back.
    pub gas: u64,
    /// The part of it that grows with the calldata and the answer.
    pub calldata_gas: u64,
}

/// What a call to `read` costs with `input` bytes of calldata and an answer of up to `output` bytes.
/// The chain's owner can change the price, so a contract asks instead of keeping a number.
#[must_use]
pub fn read_cost(read: Address, input: u64, output: u64) -> Read<ReadCost> {
    Read::new(STATUS, &READ_COST, &[Arg::Address(read), Arg::u64(input), Arg::u64(output)], |answer| {
        let tokens = READ_COST.answer(answer)?;
        let mut fields = Fields::of("readCost", &tokens);
        Ok(ReadCost { gas: fields.u64()?, calldata_gas: fields.u64()? })
    })
}

#[cfg(test)]
#[path = "tests/clock.rs"]
mod tests;
