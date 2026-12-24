//! The registry at `0x3335`: which HyperCore account an emitter trades for, the lanes, and what
//! callbacks cost. Both lanes share it.

use df_hyperliquid_core::client::evm::abi::{AbiError, Token};

use crate::U256;
use crate::client::read::one;
use crate::client::{Arg, Call, Event, Method, Read};
use crate::utils::Address;

/// The registry.
pub const REGISTRY: Address = Address::from_bytes([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x33, 0x35]);

pub const LINK_OF: Method = Method::new("linkOf(address)", "uint256 link");
pub const SET_LINK: Method = Method::new("setLink(uint256)", "");
pub const ADVANCE_HIGHEST_R: Method = Method::new("advanceHighestR(uint32)", "");
pub const LANES: Method = Method::new("lanes()", "address[] lanes");
pub const IS_LANE: Method = Method::new("isLane(address)", "bool");
pub const CALLBACK_COLLECTOR: Method = Method::new("callbackCollector()", "address collector");
pub const CALLBACK_COST_OF: Method = Method::new("callbackCostOf(bytes,uint64,uint64)", "uint256 cost");
pub const FILL_CALLBACK_COST: Method = Method::new("fillCallbackCost(uint64,uint64)", "uint256 cost");
pub const MIN_CALLBACK_GAS: Method = Method::new("minCallbackGas()", "uint64 min");
pub const MAX_CALLBACK_GAS: Method = Method::new("maxCallbackGas()", "uint64 max");
pub const MIN_CALLBACK_GAS_PRICE: Method = Method::new("minCallbackGasPrice()", "uint256 price");

/// An emitter's link changed: the old one and the new, each as [`Link::from_word`] reads it.
pub const LINK_SET: Event =
    Event::new("LinkSet(address,uint256,uint256)", "address indexed account, uint256 previous, uint256 link");
/// An emitter moved on to a new agent.
pub const HIGHEST_R_ADVANCED: Event =
    Event::new("HighestRAdvanced(address,uint32,uint32)", "address indexed account, uint32 previous, uint32 highestR");

/// Which HyperCore account an emitter trades for, and which of its agents signs. The registry keeps
/// what the emitter says: only the HyperCore account itself can approve the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Link {
    /// Which generation of the service's keys. `0` on testnet.
    pub epoch: u32,
    /// The agent's number, `r` in [`agent`](super::agent::agent). It only goes up, and changing the account
    /// takes a higher one.
    pub highest_r: u32,
    pub core_account: Address,
}

impl Link {
    /// The word the registry keeps: the account in the low 160 bits, then the agent's number, then the
    /// epoch.
    #[must_use]
    pub fn to_word(&self) -> U256 {
        let mut word = [0u8; 32];
        word[4..8].copy_from_slice(&self.epoch.to_be_bytes());
        word[8..12].copy_from_slice(&self.highest_r.to_be_bytes());
        word[12..].copy_from_slice(self.core_account.bytes());
        U256::from_be_bytes(word)
    }

    /// A registry word. `None` for zero, which is no link, and for one with bits above the epoch.
    #[must_use]
    pub fn from_word(word: U256) -> Option<Link> {
        let bytes = word.to_be_bytes();
        let (above, rest) = bytes.split_first_chunk::<4>()?;
        let (epoch, rest) = rest.split_first_chunk::<4>()?;
        let (highest_r, account) = rest.split_first_chunk::<4>()?;
        let core_account = Address::from_bytes(account.try_into().ok()?);
        (*above == [0; 4] && !word.is_zero()).then_some(Link {
            epoch: u32::from_be_bytes(*epoch),
            highest_r: u32::from_be_bytes(*highest_r),
            core_account,
        })
    }
}

/// An emitter's link, `None` when it has none.
#[must_use]
pub fn link_of(emitter: Address) -> Read<Option<Link>> {
    Read::new(REGISTRY, &LINK_OF, &[Arg::Address(emitter)], |answer| {
        let word = one(&LINK_OF, answer, Token::as_u256)?;
        match (word.is_zero(), Link::from_word(word)) {
            (true, _) => Ok(None),
            (false, Some(link)) => Ok(Some(link)),
            (false, None) => Err(AbiError::Type("linkOf: not a link".to_owned())),
        }
    })
}

/// Links the caller. Orders already placed stay on the account they were placed for.
#[must_use]
pub fn set_link(link: &Link) -> Call {
    Call { to: Some(REGISTRY), value: U256::ZERO, data: SET_LINK.calldata(&[Arg::Uint(link.to_word())]) }
}

/// Moves the caller's link on to a higher agent number, the account staying the same.
#[must_use]
pub fn advance_highest_r(highest_r: u32) -> Call {
    let data = ADVANCE_HIGHEST_R.calldata(&[Arg::u64(u64::from(highest_r))]);
    Call { to: Some(REGISTRY), value: U256::ZERO, data }
}

/// Every lane there is.
#[must_use]
pub fn lanes() -> Read<Vec<Address>> {
    Read::new(REGISTRY, &LANES, &[], |answer| {
        let tokens = LANES.answer(answer)?;
        crate::client::read::Fields::of("lanes", &tokens).addresses()
    })
}

#[must_use]
pub fn is_lane(address: Address) -> Read<bool> {
    Read::new(REGISTRY, &IS_LANE, &[Arg::Address(address)], |answer| one(&IS_LANE, answer, Token::as_bool))
}

/// Who delivers callbacks and settles what they cost. Zero turns callback requests off.
#[must_use]
pub fn callback_collector() -> Read<Address> {
    Read::new(REGISTRY, &CALLBACK_COLLECTOR, &[], |answer| one(&CALLBACK_COLLECTOR, answer, Token::as_address))
}

/// The wei a verdict on `payload` costs with that gas and gas price. A batch's verdict is longer, so
/// it costs more.
#[must_use]
pub fn callback_cost(payload: &[u8], gas_limit: u64, gas_price: u64) -> Read<U256> {
    let args = [Arg::Bytes(payload), Arg::u64(gas_limit), Arg::u64(gas_price)];
    Read::new(REGISTRY, &CALLBACK_COST_OF, &args, |answer| one(&CALLBACK_COST_OF, answer, Token::as_u256))
}

/// The wei one fill report costs with that gas and gas price.
#[must_use]
pub fn fill_callback_cost(gas_limit: u64, gas_price: u64) -> Read<U256> {
    Read::new(REGISTRY, &FILL_CALLBACK_COST, &[Arg::u64(gas_limit), Arg::u64(gas_price)], |answer| {
        one(&FILL_CALLBACK_COST, answer, Token::as_u256)
    })
}

/// The least gas a callback can ask for.
#[must_use]
pub fn min_callback_gas() -> Read<u64> {
    Read::new(REGISTRY, &MIN_CALLBACK_GAS, &[], |answer| one(&MIN_CALLBACK_GAS, answer, Token::as_u64))
}

/// The most gas a verdict's callback can ask for. Fill reports and batches can have less.
#[must_use]
pub fn max_callback_gas() -> Read<u64> {
    Read::new(REGISTRY, &MAX_CALLBACK_GAS, &[], |answer| one(&MAX_CALLBACK_GAS, answer, Token::as_u64))
}

/// The lowest wei per gas a callback can offer.
#[must_use]
pub fn min_callback_gas_price() -> Read<U256> {
    Read::new(REGISTRY, &MIN_CALLBACK_GAS_PRICE, &[], |answer| one(&MIN_CALLBACK_GAS_PRICE, answer, Token::as_u256))
}

#[cfg(test)]
#[path = "tests/registry.rs"]
mod tests;
