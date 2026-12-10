//! An Elysium token's pair: a wallet on Elysium that locks it, and a mirror on HyperEVM that is
//! minted 1:1 against what is locked. Anyone may set a pair up, once, with two transactions in
//! either order: [`create_wallet`] on Elysium and [`create_and_register_mirror`] on HyperEVM, the
//! second carrying [`Registration::value`]. Both addresses are CREATE2 from the token's address and
//! its live `name`, `symbol` and `decimals`, so each chain can work out the other's.
//!
//! Then the token crosses through the routers ([`crate::bridge::token`]), named by its mirror:
//! approve the token to its wallet and call [`to_hyperevm`](crate::bridge::token::to_hyperevm) on
//! Elysium to lock it; call [`to_elysium`](crate::bridge::token::to_elysium) on HyperEVM to burn
//! the mirror and release it. A token without `IERC20Metadata` cannot be mirrored. A token whose
//! metadata changes gets a new pair; only the pair of its live metadata is canonical.

use df_hyperliquid_core::client::evm::abi::Token;

use crate::bridge::token::TokenFees;
use crate::client::read::one;
use crate::client::{Arg, Call, Method, Network, Read};
use crate::utils::Address;
use crate::{B256, U256};

/// `ElysiumBridgeFactory`, on Elysium.
pub const CREATE_L2_WALLET: Method = Method::new("createL2Wallet(address)", "address l2Wallet");
pub const L2_WALLET_FOR: Method = Method::new("l2WalletFor(address)", "address");
pub const PREDICT_L2_WALLET: Method = Method::new("predictL2Wallet(address)", "address");
pub const EXPECTED_L1_MIRROR: Method = Method::new("expectedL1Mirror(address)", "address");

/// `ElysiumMirrorFactory`, on HyperEVM.
pub const CREATE_AND_REGISTER_L1_MIRROR: Method = Method::new(
    "createAndRegisterL1Mirror(address,string,string,uint8,\
     (uint256,uint256,uint256,uint256,uint256,uint256,uint256,address))",
    "address l1Mirror",
);
pub const REGISTER_L1_MIRROR: Method =
    Method::new("registerL1Mirror(address,(uint256,uint256,uint256,uint256,uint256,uint256,uint256,address))", "");
pub const PREDICT_L1_MIRROR: Method = Method::new("predictL1Mirror(address,string,string,uint8)", "address");
pub const L1_MIRROR_FOR: Method = Method::new("l1MirrorFor(address,string,string,uint8)", "address");
pub const EXPECTED_L2_WALLET: Method = Method::new("expectedL2Wallet(address)", "address");
pub const ELYSIUM_TOKEN_OF: Method = Method::new("elysiumTokenOf(address)", "address");

/// Both factories: the init code hash their CREATE2 addresses are derived with. The two chains'
/// must agree.
pub const L2_WALLET_INIT_CODE_HASH: Method = Method::new("l2WalletInitCodeHash()", "bytes32");
pub const L1_MIRROR_INIT_CODE_HASH: Method = Method::new("l1MirrorInitCodeHash()", "bytes32");

/// A token's metadata, read live from it on Elysium ([`crate::transfer::erc20`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub name: String,
    pub symbol: String,
    pub decimals: u8,
}

/// `RegistrationParams`: the two retryables a mirror's registration sends to Elysium, one to the
/// gateway and one to the router, priced with one bid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registration {
    pub max_submission_cost_for_gateway: U256,
    pub max_submission_cost_for_router: U256,
    pub max_gas_for_gateway: u64,
    pub max_gas_for_router: u64,
    /// The fee cap of both retryables on Elysium, in wei per gas.
    pub gas_price_bid: U256,
    /// Who is refunded on Elysium what the retryables do not use. Kinetiq's docs say an EOA.
    pub credit_back: Address,
}

impl Registration {
    /// Both retryables priced as `fees`, as Kinetiq's docs' sample does.
    #[must_use]
    pub const fn from_fees(fees: TokenFees, credit_back: Address) -> Registration {
        Registration {
            max_submission_cost_for_gateway: fees.max_submission_cost,
            max_submission_cost_for_router: fees.max_submission_cost,
            max_gas_for_gateway: fees.max_gas,
            max_gas_for_router: fees.max_gas,
            gas_price_bid: fees.gas_price_bid,
            credit_back,
        }
    }

    /// `valueForGateway`: `maxSubmissionCostForGateway + maxGasForGateway * gasPriceBid`.
    #[must_use]
    pub fn value_for_gateway(&self) -> Option<U256> {
        U256::from_u64(self.max_gas_for_gateway)
            .checked_mul(self.gas_price_bid)?
            .checked_add(self.max_submission_cost_for_gateway)
    }

    /// `valueForRouter`: `maxSubmissionCostForRouter + maxGasForRouter * gasPriceBid`.
    #[must_use]
    pub fn value_for_router(&self) -> Option<U256> {
        U256::from_u64(self.max_gas_for_router)
            .checked_mul(self.gas_price_bid)?
            .checked_add(self.max_submission_cost_for_router)
    }

    /// What the registration carries: `valueForGateway + valueForRouter`. The factory refuses any
    /// other value with `MsgValueMismatch`. `None` past 256 bits.
    #[must_use]
    pub fn value(&self) -> Option<U256> {
        self.value_for_gateway()?.checked_add(self.value_for_router()?)
    }

    /// The tuple's eight words, in its fields' order.
    fn args(&self) -> Option<[Arg<'static>; 8]> {
        Some([
            Arg::Uint(self.max_submission_cost_for_gateway),
            Arg::Uint(self.max_submission_cost_for_router),
            Arg::u64(self.max_gas_for_gateway),
            Arg::u64(self.max_gas_for_router),
            Arg::Uint(self.gas_price_bid),
            Arg::Uint(self.value_for_gateway()?),
            Arg::Uint(self.value_for_router()?),
            Arg::Address(self.credit_back),
        ])
    }
}

/// Creates `token`'s wallet on Elysium, from its live metadata. Reverts with `L2WalletExists`
/// once it has one.
#[must_use]
pub fn create_wallet(network: Network, token: Address) -> Call {
    Call {
        to: Some(network.token_bridge().elysium_bridge_factory),
        value: U256::ZERO,
        data: CREATE_L2_WALLET.calldata(&[Arg::Address(token)]),
    }
}

/// Creates `token`'s mirror on HyperEVM and registers it with both gateways and routers, carrying
/// [`Registration::value`]. `metadata` must be the token's live metadata, exactly. Sent again with
/// the same arguments, it re-sends both messages. `None` past 256 bits.
#[must_use]
pub fn create_and_register_mirror(
    network: Network,
    token: Address,
    metadata: &Metadata,
    registration: &Registration,
) -> Option<Call> {
    let mut args = vec![
        Arg::Address(token),
        Arg::Bytes(metadata.name.as_bytes()),
        Arg::Bytes(metadata.symbol.as_bytes()),
        Arg::u64(u64::from(metadata.decimals)),
    ];
    args.extend(registration.args()?);
    Some(Call {
        to: Some(network.token_bridge().hyperevm_mirror_factory),
        value: registration.value()?,
        data: CREATE_AND_REGISTER_L1_MIRROR.calldata(&args),
    })
}

/// Registers a `mirror` created already, or re-sends its registration's messages.
#[must_use]
pub fn register_mirror(network: Network, mirror: Address, registration: &Registration) -> Option<Call> {
    let mut args = vec![Arg::Address(mirror)];
    args.extend(registration.args()?);
    Some(Call {
        to: Some(network.token_bridge().hyperevm_mirror_factory),
        value: registration.value()?,
        data: REGISTER_L1_MIRROR.calldata(&args),
    })
}

/// Every view here answers one address.
fn address_read(at: Address, method: &Method, args: &[Arg<'_>]) -> Read<Address> {
    Read::new(at, method, args, |answer| one(&ANSWERS_ADDRESS, answer, Token::as_address))
}

const ANSWERS_ADDRESS: Method = Method::new("a view that answers an address", "address");

/// `token`'s wallet on Elysium, the spender to approve before a lock; zero if it has none. Read on
/// Elysium.
#[must_use]
pub fn wallet_for(network: Network, token: Address) -> Read<Address> {
    address_read(network.token_bridge().elysium_bridge_factory, &L2_WALLET_FOR, &[Arg::Address(token)])
}

/// Where `token`'s wallet is, or will be, on Elysium. Read on Elysium.
#[must_use]
pub fn predict_wallet(network: Network, token: Address) -> Read<Address> {
    address_read(network.token_bridge().elysium_bridge_factory, &PREDICT_L2_WALLET, &[Arg::Address(token)])
}

/// `token`'s mirror on HyperEVM from its live metadata: the address to name in a transfer. Read on
/// Elysium.
#[must_use]
pub fn mirror_of(network: Network, token: Address) -> Read<Address> {
    address_read(network.token_bridge().elysium_bridge_factory, &EXPECTED_L1_MIRROR, &[Arg::Address(token)])
}

/// Where the mirror of `token` with `metadata` is, or will be, on HyperEVM. Read on HyperEVM.
#[must_use]
pub fn predict_mirror(network: Network, token: Address, metadata: &Metadata) -> Read<Address> {
    let args = metadata_args(token, metadata);
    address_read(network.token_bridge().hyperevm_mirror_factory, &PREDICT_L1_MIRROR, &args)
}

/// The mirror of `token` with `metadata` on HyperEVM; zero if it has not been created. Read on
/// HyperEVM.
#[must_use]
pub fn mirror_for(network: Network, token: Address, metadata: &Metadata) -> Read<Address> {
    let args = metadata_args(token, metadata);
    address_read(network.token_bridge().hyperevm_mirror_factory, &L1_MIRROR_FOR, &args)
}

fn metadata_args<'a>(token: Address, metadata: &'a Metadata) -> [Arg<'a>; 4] {
    [
        Arg::Address(token),
        Arg::Bytes(metadata.name.as_bytes()),
        Arg::Bytes(metadata.symbol.as_bytes()),
        Arg::u64(u64::from(metadata.decimals)),
    ]
}

/// The wallet on Elysium a `mirror` is paired with. Read on HyperEVM.
#[must_use]
pub fn wallet_of(network: Network, mirror: Address) -> Read<Address> {
    address_read(network.token_bridge().hyperevm_mirror_factory, &EXPECTED_L2_WALLET, &[Arg::Address(mirror)])
}

/// The Elysium token a `mirror` stands for; zero for any token that is not a mirror. Read on
/// HyperEVM.
#[must_use]
pub fn elysium_token_of(network: Network, mirror: Address) -> Read<Address> {
    address_read(network.token_bridge().hyperevm_mirror_factory, &ELYSIUM_TOKEN_OF, &[Arg::Address(mirror)])
}

/// A factory's init code hash for wallets: read it on both chains' factories to check they agree.
#[must_use]
pub fn wallet_init_code_hash(factory: Address) -> Read<B256> {
    Read::new(factory, &L2_WALLET_INIT_CODE_HASH, &[], |answer| {
        crate::client::read::one_word(&L2_WALLET_INIT_CODE_HASH, answer)
    })
}

/// A factory's init code hash for mirrors.
#[must_use]
pub fn mirror_init_code_hash(factory: Address) -> Read<B256> {
    Read::new(factory, &L1_MIRROR_INIT_CODE_HASH, &[], |answer| {
        crate::client::read::one_word(&L1_MIRROR_INIT_CODE_HASH, answer)
    })
}

#[cfg(test)]
#[path = "tests/mirror.rs"]
mod tests;
