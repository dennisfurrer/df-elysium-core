//! Elysium mainnet and HyperEVM, read only: every mainnet address and figure the crate names, held
//! against what each chain answers. Nothing is ever sent.

use df_elysium_core::bridge::claim;
use df_elysium_core::client::native::Native;
use df_elysium_core::client::read::Read;
use df_elysium_core::client::{BlockTag, Method, Rpc};
use df_elysium_core::deploy::CREATE2_DEPLOYER;
use df_elysium_core::nitro::{gas_info, sys};
use df_elysium_core::transfer::multicall::MULTICALL3;
use df_elysium_core::transfer::{PERMIT2, erc20};
use df_elysium_core::utils::Address;
use df_elysium_core::{Client, Network, U256};
use df_hyperliquid_core::client::evm::abi::{self, AbiError, Token};

use crate::support::address;

const MAINNET: Network = Network::Mainnet;

fn an_address(answer: &[u8]) -> Result<Address, AbiError> {
    abi::decode(&abi::params("address")?, answer)?
        .first()
        .and_then(Token::as_address)
        .ok_or(AbiError::Short(answer.len()))
}

fn getter(at: Address, name: &'static str) -> Read<Address> {
    Read::new(at, &Method::new(name, "address"), &[], an_address)
}

fn parent() -> Rpc<Native> {
    Rpc::new(Native::new(), MAINNET.hyperliquid().evm_rpc_url())
}

async fn on_elysium(client: &Client<Native>, at: Address, name: &'static str) -> Address {
    client.read(&getter(at, name)).await.unwrap()
}

async fn on_hyperevm(parent: &Rpc<Native>, at: Address, name: &'static str) -> Address {
    getter(at, name).on(parent, BlockTag::Latest).await.unwrap()
}

#[tokio::test]
#[ignore = "mainnet"]
async fn both_nodes_answer_mainnet_s_chain_its_arbos_and_its_fee_floor() {
    for url in [MAINNET.rpc_url(), MAINNET.conduit_rpc_url()] {
        let client = Client::at(Native::new(), url, MAINNET, ());
        assert_eq!(client.chain_id().await, Ok(99_901), "{url}");
    }
    let client = Client::reader(Native::new(), MAINNET);
    assert_eq!(client.read(&sys::arb_chain_id()).await, Ok(99_901));
    assert_eq!(sys::arbos(client.read(&sys::arb_os_version()).await.unwrap()), 61, "ArbOS 61, as the docs say");
    assert_eq!(client.read(&gas_info::minimum_gas_price()).await, Ok(U256::from_u64(MAINNET.min_base_fee())));
    for at in [MULTICALL3, PERMIT2, CREATE2_DEPLOYER, address("0xba5Ed099633D3B313e4D5F7bdc1305d3c28ba5Ed")] {
        assert!(!client.code(at).await.unwrap().is_empty(), "{at} is deployed");
    }
    let tokens = MAINNET.tokens().unwrap();
    assert_eq!(client.read(&erc20::symbol(tokens.whype)).await.unwrap(), "WHYPE");
    assert_eq!(client.read(&erc20::decimals(tokens.whype)).await, Ok(18));
    assert_eq!(client.read(&erc20::symbol(tokens.usdc)).await.unwrap(), "USDC");
    assert_eq!(client.read(&erc20::decimals(tokens.usdc)).await, Ok(6));
}

#[tokio::test]
#[ignore = "mainnet"]
async fn the_rollup_names_the_contracts_the_crate_names() {
    let parent = parent();
    let contracts = MAINNET.contracts();
    for (name, expected) in [
        ("inbox()", contracts.inbox),
        ("outbox()", contracts.outbox),
        ("bridge()", contracts.bridge),
        ("sequencerInbox()", contracts.sequencer_inbox),
        ("rollupEventInbox()", contracts.rollup_event_inbox),
        ("challengeManager()", contracts.challenge_manager),
    ] {
        assert_eq!(getter(contracts.rollup, name).on(&parent, BlockTag::Latest).await.unwrap(), expected, "{name}");
    }
    // 86,400 HyperEVM blocks of a second: the docs' 24 hours.
    assert_eq!(claim::confirm_period_blocks(&contracts).on(&parent, BlockTag::Latest).await, Ok(86_400));
}

#[tokio::test]
#[ignore = "mainnet"]
async fn each_router_and_gateway_names_its_counterpart_on_the_other_chain() {
    for network in Network::ALL {
        let (client, parent) =
            (Client::reader(Native::new(), network), Rpc::new(Native::new(), network.hyperliquid().evm_rpc_url()));
        let bridge = network.token_bridge();
        assert_eq!(
            on_elysium(&client, bridge.elysium_router, "counterpartGateway()").await,
            bridge.hyperevm_router,
            "{network}"
        );
        assert_eq!(
            on_hyperevm(&parent, bridge.hyperevm_router, "counterpartGateway()").await,
            bridge.elysium_router,
            "{network}"
        );
        assert_eq!(
            on_elysium(&client, bridge.elysium_router, "defaultGateway()").await,
            bridge.elysium_erc20_gateway,
            "{network}"
        );
        assert_eq!(
            on_hyperevm(&parent, bridge.hyperevm_router, "defaultGateway()").await,
            bridge.hyperevm_erc20_gateway,
            "{network}"
        );
        assert_eq!(
            on_hyperevm(&parent, bridge.hyperevm_erc20_gateway, "counterpartGateway()").await,
            bridge.elysium_erc20_gateway,
            "{network}"
        );
        assert_eq!(
            on_hyperevm(&parent, bridge.hyperevm_router, "inbox()").await,
            network.contracts().inbox,
            "{network}"
        );
        if let (Some(hyperevm), Some(elysium)) = (bridge.hyperevm_whype_gateway, bridge.elysium_whype_gateway) {
            assert_eq!(on_hyperevm(&parent, hyperevm, "counterpartGateway()").await, elysium, "{network}");
        }
        for at in [bridge.elysium_bridge_factory].into_iter().chain(bridge.elysium_bridge_wallet_gateway) {
            assert!(!client.code(at).await.unwrap().is_empty(), "{network}: {at} is deployed on Elysium");
        }
        let hyperevm = Client::parent(Native::new(), network, ());
        let on_parent = [bridge.hyperevm_mirror_factory]
            .into_iter()
            .chain(bridge.hyperevm_mirror_gateway)
            .chain(bridge.hyperevm_hypercore_deposit_factory);
        for at in on_parent {
            assert!(!hyperevm.code(at).await.unwrap().is_empty(), "{network}: {at} is deployed on HyperEVM");
        }
    }
}
