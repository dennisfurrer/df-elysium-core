//! The rollup's contracts on HyperEVM, the token bridge's on both chains, and the canonical tokens
//! on Elysium. Every address is the one Kinetiq's docs publish, checked on chain: the rollup's are
//! what `Rollup.inbox()`, `outbox()`, `bridge()` and the rest answer, each router's counterpart is
//! the other chain's router, and each gateway's counterpart is the other chain's gateway.

use crate::utils::Address;

const fn address(text: &str) -> Address {
    match Address::parse_const(text) {
        Some(address) => address,
        None => Address::ZERO,
    }
}

/// One Elysium network's contracts on its parent chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Contracts {
    /// The rollup (BoLD): assertions, their confirmation, and the addresses below.
    pub rollup: Address,
    /// Holds what was bridged, and records every message both ways.
    pub bridge: Address,
    /// Where deposits and retryable tickets go in.
    pub inbox: Address,
    /// Where withdrawals come out, once an assertion past them is confirmed.
    pub outbox: Address,
    /// Where the batch poster delivers Elysium's batches.
    pub sequencer_inbox: Address,
    pub rollup_event_inbox: Address,
    pub challenge_manager: Address,
}

/// Elysium mainnet's, on HyperEVM (999).
pub const MAINNET: Contracts = Contracts {
    rollup: address("0x508C173dFe5F737B3493195Bf785d71fA76fD217"),
    bridge: address("0x503D572157113fAaaD4DbeD2647Bb10b949216B6"),
    inbox: address("0xce59f8B65ad41C9DAE4c07A0571a39824bD92cff"),
    outbox: address("0xeC6B106DfA14428FE5Eec2a4065a7be599f02728"),
    sequencer_inbox: address("0x7f3Ff53aecB87261206ad3bDc27A88b6D8420fa6"),
    rollup_event_inbox: address("0x37C92ba3796febe10A1BD2494A7E6e5357A3E1Fb"),
    challenge_manager: address("0xe9E62B91917b4a1930C2F638Cb67c19387aC57c8"),
};

/// Elysium testnet's, on HyperEVM testnet (998).
pub const TESTNET: Contracts = Contracts {
    rollup: address("0xEbf08e34941fd93a0Fc1cD89dbBF7447267039Df"),
    bridge: address("0x36dAbc3CEE2E1084B7d04c8015Ef68Cac78f4f37"),
    inbox: address("0x11178Df40CBf87a4343f4B3F8B09B366ceFA8Ec0"),
    outbox: address("0x87391D602aaffB3Fe8051EcCDb75d6EEe8C31060"),
    sequencer_inbox: address("0xb5B1a0AebfFeF819Ec3F8c39a17b5C4E70A001E3"),
    rollup_event_inbox: address("0x5ad7539049Ba2184Be320977B866a6341f4A5F1C"),
    challenge_manager: address("0x0754429325CF02835CA17FcFBa9fc059cb2835B6"),
};

/// One network's token bridge. ERC-20s cross through a router on each chain, which hands each
/// token to its gateway. HyperEVM tokens go to Elysium through the canonical (ERC-20) gateways.
/// Elysium tokens go to HyperEVM as mirrors: [`TokenBridge::elysium_bridge_factory`] makes a
/// token's wallet on Elysium and [`TokenBridge::hyperevm_mirror_factory`] its mirror on HyperEVM.
/// Fee-on-transfer and rebasing tokens are not supported. Fields that are `None` are not
/// published for that network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TokenBridge {
    /// The gateway router on HyperEVM.
    pub hyperevm_router: Address,
    /// The ERC-20 gateway on HyperEVM, the router's default.
    pub hyperevm_erc20_gateway: Address,
    /// The gateway router on Elysium.
    pub elysium_router: Address,
    /// The ERC-20 gateway on Elysium, the router's default.
    pub elysium_erc20_gateway: Address,
    /// `ElysiumMirrorFactory` on HyperEVM: makes and registers a mirror of an Elysium token.
    pub hyperevm_mirror_factory: Address,
    /// `ElysiumBridgeFactory` on Elysium: makes an Elysium token's wallet, which locks it.
    pub elysium_bridge_factory: Address,
    /// The WHYPE gateway on HyperEVM.
    pub hyperevm_whype_gateway: Option<Address>,
    /// The WHYPE gateway on Elysium.
    pub elysium_whype_gateway: Option<Address>,
    /// The mirror gateway on HyperEVM.
    pub hyperevm_mirror_gateway: Option<Address>,
    /// The bridge wallet gateway on Elysium.
    pub elysium_bridge_wallet_gateway: Option<Address>,
    /// `HyperCoreDepositFactory` on HyperEVM: deposit wallets between HyperEVM and HyperCore.
    pub hyperevm_hypercore_deposit_factory: Option<Address>,
}

/// Elysium mainnet's token bridge.
pub const MAINNET_TOKEN_BRIDGE: TokenBridge = TokenBridge {
    hyperevm_router: address("0x5D24f760DD7664b4214bDD4B04a3f62B9edd68c0"),
    hyperevm_erc20_gateway: address("0xd97B30dE0bA0C2eAeE942afce77530e06c5F122c"),
    elysium_router: address("0x61EbbC3A29f1970aF2Ce862bA9c5364832E14d17"),
    elysium_erc20_gateway: address("0x5DC84e4Cb0F9082246E92a5585C5395592B1aF1f"),
    hyperevm_mirror_factory: address("0x473D61817Da6ce1a97aDC010FF1e96048504643B"),
    elysium_bridge_factory: address("0x209B0476ec33841c661f41C0C260A3b8aF94164A"),
    hyperevm_whype_gateway: Some(address("0x4ADeEcE99eDfa453e40E79FfD2F179008F5a91EB")),
    elysium_whype_gateway: Some(address("0xb916e67307ad52955d37B6C123CF1A79c10855B6")),
    hyperevm_mirror_gateway: Some(address("0x9a8560FAcBb4B0967B719a70Da2b003112C433aE")),
    elysium_bridge_wallet_gateway: Some(address("0xeab2615dB8D4b6620Be32aCC51D72bae9b478Cd4")),
    hyperevm_hypercore_deposit_factory: Some(address("0x9aD2639eB48FD7dd0f6F310F04aF5A9f7937cf6c")),
};

/// Elysium testnet's token bridge. The ERC-20 gateways are the routers' `defaultGateway()`.
pub const TESTNET_TOKEN_BRIDGE: TokenBridge = TokenBridge {
    hyperevm_router: address("0x1aAE2caD8B0249905492087EF230FcCEa3707C45"),
    hyperevm_erc20_gateway: address("0x792487eF5E423104bec94e8c58E814e5E0450cEA"),
    elysium_router: address("0x89659883a9d980925733B0A698F117AAb65ac718"),
    elysium_erc20_gateway: address("0x30545d8b24185DdFe83E75aB6939f867b664e2E1"),
    hyperevm_mirror_factory: address("0xcaDb9986F3727177d48FA07294E1730f9D19290b"),
    elysium_bridge_factory: address("0xb94A38a4aC46970559E89E566f2486a3Fc56BE5a"),
    hyperevm_whype_gateway: None,
    elysium_whype_gateway: None,
    hyperevm_mirror_gateway: None,
    elysium_bridge_wallet_gateway: None,
    hyperevm_hypercore_deposit_factory: Some(address("0x3eE2213b911014BF4A38d469205A1D9ea6B4a0f6")),
};

/// The canonical tokens on one Elysium network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tokens {
    /// Wrapped HYPE, 18 decimals.
    pub whype: Address,
    /// USDC, 6 decimals.
    pub usdc: Address,
}

/// The canonical tokens on Elysium mainnet.
pub const MAINNET_TOKENS: Tokens = Tokens {
    whype: address("0xbA876237B0F021A6c6D852d6c26E107997cC5E81"),
    usdc: address("0xb47c4C8F73F009CC0C0d3f92B388d13E293F0B65"),
};
