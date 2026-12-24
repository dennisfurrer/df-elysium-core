//! What a lane is asked to do: an [`Action`] and its payload.
//!
//! A payload is a version byte (1), the action id in three bytes, then one word per field. A batch
//! starts with its count, then its deadline if it has one, then its elements.
//!
//! The lane checks the id and the number of words, not the values: a wrong one is refused later, by
//! the signing service or by HyperCore. HyperEVM's CoreWriter ids that move funds away (2 to 6, 8, 9,
//! 12 and 13) are not among EL1Write's.

use df_hyperliquid_core::client::evm::corewriter::{
    Abstraction, Action as CoreAction, BorrowLendOp, ENCODING_VERSION, ORDER_DECIMALS, OutcomeOp, Tif,
};
use df_hyperliquid_core::utils::{BadUnits, exact_units};

use crate::utils::{Address, Dec};
use crate::{B256, U256};

/// The most elements a batch has.
pub const MAX_BATCH: usize = 39;

/// An order. `limit_px` and `sz` are what a person reads times 1e8, whatever the market: not the
/// scale EL1Read answers in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    /// The unified asset id ([`perp_asset`](crate::el1read::perp_asset)).
    pub asset: u32,
    pub is_buy: bool,
    pub limit_px: u64,
    pub sz: u64,
    pub reduce_only: bool,
    pub tif: Tif,
    /// `0` gives it one made from the intent id: [`cloid_for`](super::cloid_for), or
    /// [`batch_cloid`](super::batch_cloid) in a batch.
    pub cloid: u128,
}

impl Order {
    /// An order from the price and size a person reads, opening or closing, with no client id. More
    /// than eight decimals is refused, never rounded. The market's own steps are not checked.
    pub fn new(asset: u32, is_buy: bool, price: Dec, size: Dec, tif: Tif) -> Result<Order, BadUnits> {
        Ok(Order {
            asset,
            is_buy,
            limit_px: exact_units(price, ORDER_DECIMALS)?,
            sz: exact_units(size, ORDER_DECIMALS)?,
            reduce_only: false,
            tif,
            cloid: 0,
        })
    }

    fn core(self) -> CoreAction {
        CoreAction::LimitOrder {
            asset: self.asset,
            is_buy: self.is_buy,
            limit_px: self.limit_px,
            sz: self.sz,
            reduce_only: self.reduce_only,
            tif: self.tif,
            cloid: self.cloid,
        }
    }

    /// Its seven words, as [`CoreAction::LimitOrder`] has them after its header.
    fn words(self) -> Vec<u8> {
        self.core().payload().split_off(HEADER)
    }
}

/// An order to replace, by the client id it was placed with, and what replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modify {
    pub target: u128,
    /// Give it a new `cloid`, so the two can be told apart.
    pub order: Order,
}

/// What a lane is asked to do. Deadlines are unix milliseconds and limit when HyperCore may accept the
/// action, not how long an order rests.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Action {
    /// `1`
    Place(Order),
    /// `10`
    CancelByOid { asset: u32, oid: u64 },
    /// `11`
    CancelByCloid { asset: u32, cloid: u128 },
    /// `0x010000`. In Kinetiq's alpha tests a replacement that would have traded at once could remove
    /// the old order and then fail.
    Modify { modify: Modify, expires_after: Option<u64> },
    /// `0x010102`, or `0x010104` with a deadline.
    BatchPlace { orders: Vec<Order>, expires_after: Option<u64> },
    /// `0x010103`, or `0x010105` with a deadline.
    BatchModify { modifies: Vec<Modify>, expires_after: Option<u64> },
    /// `0x010101`: asset and order id pairs.
    BatchCancelByOid(Vec<(u32, u64)>),
    /// `0x010100`: asset and client id pairs.
    BatchCancelByCloid(Vec<(u32, u128)>),
    /// `0x010001`
    UpdateLeverage { asset: u32, is_cross: bool, leverage: u32 },
    /// `0x010002`: margin added to an isolated position or taken from it, `usd` with 6 decimals.
    UpdateIsolatedMargin { asset: u32, is_buy: bool, add: bool, usd: u64 },
    /// `0x010003`: cancel every order at a time, at least 10 seconds and at most a day ahead. `None`
    /// clears it.
    ScheduleCancel { time_ms: Option<u64> },
    /// `7`: USDC between the account's spot and perp balances, with 6 decimals.
    UsdClassTransfer { usd: u64, to_perp: bool },
    /// `0x010004`: `usd` with 6 decimals.
    SubAccountTransfer { sub_account: Address, deposit: bool, usd: u64 },
    /// `0x010005`: `wei` in the token's `weiDecimals`.
    SubAccountSpotTransfer { sub_account: Address, deposit: bool, token: u64, wei: u64 },
    /// `0x010006`: a name of 1 to 32 printable ASCII characters without spaces.
    CreateSubAccount { name: String },
    /// `0x010007`
    ClaimRewards,
    /// `0x010008`: a code of 1 to 32 printable ASCII characters without spaces.
    SetReferrer { code: String },
    /// `0x010009`
    ToggleBigBlocks { enable: bool },
    /// `15`
    BorrowLend { operation: BorrowLendOp, token: u64, wei: u64 },
    /// `16`
    SetAbstraction { user: Address, abstraction: Abstraction },
    /// `17`
    Outcome { operation: OutcomeOp, question: u32, outcome: u32, wei: u64 },
    /// `0x01000a`: the account's own assets between its dexes. Kinetiq's docs name five fields and the
    /// lane takes six words; that they are those of CoreWriter's action 13 is this crate's reading, not
    /// tried on HyperCore.
    AgentSendAsset {
        destination: Address,
        sub_account: Address,
        source_dex: u32,
        destination_dex: u32,
        token: u64,
        wei: u64,
    },
    /// `0x01000b`: ask to link a token to a contract. Kinetiq's docs do not name its fields and the
    /// lane takes three words; that they are those of HyperCore's own action is this crate's reading,
    /// not tried on HyperCore.
    RequestEvmContract { token: u64, contract: Address, extra_wei_decimals: i8 },
}

/// Why an action has no payload.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BadAction {
    #[error("a batch has 1 to {MAX_BATCH} elements, not {0}")]
    BatchCount(usize),
    #[error("a deadline of 0 means none; leave it out")]
    ZeroDeadline,
    #[error("`{0}` is not 1 to 32 printable ASCII characters without spaces")]
    Name(String),
}

/// The version byte and the id.
const HEADER: usize = 4;

/// The id in a payload's header, if it has one.
#[must_use]
pub fn action_id(payload: &[u8]) -> Option<u32> {
    match payload {
        [ENCODING_VERSION, a, b, c, ..] => Some(u32::from_be_bytes([0, *a, *b, *c])),
        _ => None,
    }
}

impl Action {
    #[must_use]
    pub const fn id(&self) -> u32 {
        match self {
            Action::Place(_) => 1,
            Action::UsdClassTransfer { .. } => 7,
            Action::CancelByOid { .. } => 10,
            Action::CancelByCloid { .. } => 11,
            Action::BorrowLend { .. } => 15,
            Action::SetAbstraction { .. } => 16,
            Action::Outcome { .. } => 17,
            Action::Modify { .. } => 0x01_0000,
            Action::UpdateLeverage { .. } => 0x01_0001,
            Action::UpdateIsolatedMargin { .. } => 0x01_0002,
            Action::ScheduleCancel { .. } => 0x01_0003,
            Action::SubAccountTransfer { .. } => 0x01_0004,
            Action::SubAccountSpotTransfer { .. } => 0x01_0005,
            Action::CreateSubAccount { .. } => 0x01_0006,
            Action::ClaimRewards => 0x01_0007,
            Action::SetReferrer { .. } => 0x01_0008,
            Action::ToggleBigBlocks { .. } => 0x01_0009,
            Action::AgentSendAsset { .. } => 0x01_000a,
            Action::RequestEvmContract { .. } => 0x01_000b,
            Action::BatchCancelByCloid(_) => 0x01_0100,
            Action::BatchCancelByOid(_) => 0x01_0101,
            Action::BatchPlace { expires_after: None, .. } => 0x01_0102,
            Action::BatchModify { expires_after: None, .. } => 0x01_0103,
            Action::BatchPlace { expires_after: Some(_), .. } => 0x01_0104,
            Action::BatchModify { expires_after: Some(_), .. } => 0x01_0105,
        }
    }

    /// The bytes a lane takes, for [`emit_intent`](super::emit_intent).
    pub fn payload(&self) -> Result<Vec<u8>, BadAction> {
        if let Some(core) = self.core() {
            return Ok(core.payload());
        }
        let mut out = vec![ENCODING_VERSION];
        out.extend_from_slice(&self.id().to_be_bytes()[1..]);
        out.extend(self.body()?);
        Ok(out)
    }

    /// The actions HyperEVM's CoreWriter has too, encoded as it does.
    fn core(&self) -> Option<CoreAction> {
        Some(match self {
            Action::Place(order) => order.core(),
            Action::UsdClassTransfer { usd, to_perp } => CoreAction::UsdClassTransfer { ntl: *usd, to_perp: *to_perp },
            Action::CancelByOid { asset, oid } => CoreAction::CancelByOid { asset: *asset, oid: *oid },
            Action::CancelByCloid { asset, cloid } => CoreAction::CancelByCloid { asset: *asset, cloid: *cloid },
            Action::BorrowLend { operation, token, wei } => {
                CoreAction::BorrowLend { operation: *operation, token: *token, wei: *wei }
            }
            Action::SetAbstraction { user, abstraction } => {
                CoreAction::SetAbstraction { user: *user, abstraction: *abstraction }
            }
            Action::Outcome { operation, question, outcome, wei } => {
                CoreAction::Outcome { operation: *operation, question: *question, outcome: *outcome, wei: *wei }
            }
            _ => return None,
        })
    }

    /// The words of the others.
    fn body(&self) -> Result<Vec<u8>, BadAction> {
        let mut out = Words(Vec::new());
        match self {
            Action::Modify { modify, expires_after } => {
                out.modify(modify).uint(deadline(*expires_after)?.unwrap_or_default());
            }
            Action::BatchPlace { orders, expires_after } => {
                out.count(orders.len())?.deadline(*expires_after)?;
                orders.iter().for_each(|order| out.0.extend(order.words()));
            }
            Action::BatchModify { modifies, expires_after } => {
                out.count(modifies.len())?.deadline(*expires_after)?;
                modifies.iter().for_each(|modify| {
                    out.modify(modify);
                });
            }
            Action::BatchCancelByOid(orders) => {
                out.count(orders.len())?;
                orders.iter().for_each(|(asset, oid)| {
                    out.uint(*asset).uint(*oid);
                });
            }
            Action::BatchCancelByCloid(orders) => {
                out.count(orders.len())?;
                orders.iter().for_each(|(asset, cloid)| {
                    out.uint(*asset).uint(*cloid);
                });
            }
            Action::UpdateLeverage { asset, is_cross, leverage } => {
                out.uint(*asset).flag(*is_cross).uint(*leverage);
            }
            Action::UpdateIsolatedMargin { asset, is_buy, add, usd } => {
                out.uint(*asset).flag(*is_buy).flag(*add).uint(*usd);
            }
            Action::ScheduleCancel { time_ms } => {
                out.uint(deadline(*time_ms)?.unwrap_or_default());
            }
            Action::SubAccountTransfer { sub_account, deposit, usd } => {
                out.address(*sub_account).flag(*deposit).uint(*usd);
            }
            Action::SubAccountSpotTransfer { sub_account, deposit, token, wei } => {
                out.address(*sub_account).flag(*deposit).uint(*token).uint(*wei);
            }
            Action::CreateSubAccount { name } | Action::SetReferrer { code: name } => {
                out.name(name)?;
            }
            Action::ToggleBigBlocks { enable } => {
                out.flag(*enable);
            }
            Action::AgentSendAsset { destination, sub_account, source_dex, destination_dex, token, wei } => {
                out.address(*destination).address(*sub_account).uint(*source_dex).uint(*destination_dex);
                out.uint(*token).uint(*wei);
            }
            Action::RequestEvmContract { token, contract, extra_wei_decimals } => {
                out.uint(*token).address(*contract).int8(*extra_wei_decimals);
            }
            // Claiming takes nothing, and the rest are CoreWriter's.
            _ => {}
        }
        Ok(out.0)
    }
}

/// A deadline of zero reads as none on the lane, so it is refused rather than dropped.
fn deadline(at: Option<u64>) -> Result<Option<u64>, BadAction> {
    match at {
        Some(0) => Err(BadAction::ZeroDeadline),
        other => Ok(other),
    }
}

/// Fields written one word each.
struct Words(Vec<u8>);

impl Words {
    fn uint(&mut self, value: impl Into<U256>) -> &mut Words {
        self.0.extend_from_slice(&value.into().to_be_bytes());
        self
    }

    fn flag(&mut self, value: bool) -> &mut Words {
        self.uint(u8::from(value))
    }

    fn address(&mut self, value: Address) -> &mut Words {
        self.0.extend_from_slice(&B256::from_address(value).0);
        self
    }

    /// Two's complement in a word.
    fn int8(&mut self, value: i8) -> &mut Words {
        let mut word = [if value < 0 { 0xff } else { 0 }; 32];
        word[31] = value.to_be_bytes()[0];
        self.0.extend_from_slice(&word);
        self
    }

    /// Text in one word, zeros after it.
    fn name(&mut self, name: &str) -> Result<&mut Words, BadAction> {
        if name.is_empty() || name.len() > 32 || !name.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(BadAction::Name(name.to_owned()));
        }
        let mut word = [0u8; 32];
        word[..name.len()].copy_from_slice(name.as_bytes());
        self.0.extend_from_slice(&word);
        Ok(self)
    }

    fn count(&mut self, count: usize) -> Result<&mut Words, BadAction> {
        match count {
            1..=MAX_BATCH => Ok(self.uint(count as u64)),
            other => Err(BadAction::BatchCount(other)),
        }
    }

    fn deadline(&mut self, at: Option<u64>) -> Result<&mut Words, BadAction> {
        if let Some(at) = deadline(at)? {
            self.uint(at);
        }
        Ok(self)
    }

    fn modify(&mut self, modify: &Modify) -> &mut Words {
        self.uint(modify.target).0.extend(modify.order.words());
        self
    }
}

#[cfg(test)]
#[path = "tests/action.rs"]
mod tests;
