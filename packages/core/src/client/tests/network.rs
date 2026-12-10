//! Everything that names an Elysium network: its chain, nodes, explorer and parent. Testnet's as
//! the chain and its explorer gave them on 2026-10-25 (`eth_chainId` answers `0x185d9`, the
//! explorer's own config names Conduit's RPC and Sourcify). Mainnet's as Kinetiq's docs publish
//! them, checked on 2026-12-10: both of its RPCs answer `0x1863d`, Conduit's Sourcify lists 99901,
//! ArbGasInfo's minimum gas price is 0.5 gwei and the rollup on HyperEVM names every contract.

use super::*;

#[test]
fn testnet_names_its_chain_nodes_explorer_and_parent() {
    let testnet = Network::Testnet;
    assert_eq!(
        (testnet.chain_id(), TESTNET_CHAIN_ID, format!("{:#x}", testnet.chain_id())),
        (99_801, 99_801, "0x185d9".to_owned())
    );
    assert_eq!(testnet.rpc_url(), "https://testnet-rpc.elysium.kinetiq.xyz");
    assert_eq!(testnet.conduit_rpc_url(), "https://rpc-elysium-testnet.t.conduit.xyz");
    assert_eq!(testnet.log_span(), 2_000, "the public node refuses an unfiltered eth_getLogs past it");
    assert_eq!(testnet.verifier_url(), "https://contracts.conduit.xyz");
    assert_eq!(testnet.faucet_url(), "https://elysium.kinetiq.xyz/testnet-faucet");
    assert_eq!(testnet.faucet(), Some(testnet.faucet_url()));
    assert_eq!(testnet.bridge_url(), "https://testnet.elysium.kinetiq.xyz/bridge");
    assert_eq!(testnet.alchemy_rpc_url("KEY"), "https://elysium-testnet.g.alchemy.com/v2/KEY");
    assert_eq!(testnet.alchemy_ws_url("KEY"), "wss://elysium-testnet.g.alchemy.com/v2/KEY");
    assert_eq!(testnet.min_base_fee(), 100_000_000, "0.1 gwei");
    let hash: B256 = "0xc10215c38b8bacde3e39632d81569f3e230ee6940b126ce99f4891fdb5fd72a0".parse().unwrap();
    assert_eq!(
        testnet.tx_url(hash),
        "https://test-explorer.elysium.kinetiq.xyz/tx/0xc10215c38b8bacde3e39632d81569f3e230ee6940b126ce99f4891fdb5fd72a0"
    );
    assert_eq!(testnet.address_url(Address::ZERO), format!("{}/address/{}", testnet.explorer_url(), Address::ZERO));
    assert_eq!(testnet.block_url(15_618_178), "https://test-explorer.elysium.kinetiq.xyz/block/15618178");
    // It settles to HyperEVM testnet, where its rollup lives.
    assert_eq!(testnet.hyperliquid(), df_hyperliquid_core::Network::Testnet);
    assert_eq!(testnet.parent_chain_id(), 998);
    assert_eq!(testnet.contracts().rollup.to_hex(), "0xebf08e34941fd93a0fc1cd89dbbf7447267039df");
    assert!(!testnet.is_mainnet());
    assert_eq!(Network::of_chain(99_801), Some(Network::Testnet));
    assert_eq!(Network::of_chain(998), None, "HyperEVM is the parent, not an Elysium network");
}

#[test]
fn mainnet_names_its_chain_nodes_explorer_and_parent() {
    let mainnet = Network::Mainnet;
    assert_eq!(
        (mainnet.chain_id(), MAINNET_CHAIN_ID, format!("{:#x}", mainnet.chain_id())),
        (99_901, 99_901, "0x1863d".to_owned())
    );
    assert_eq!(mainnet.rpc_url(), "https://rpc.elysium.kinetiq.xyz");
    assert_eq!(mainnet.conduit_rpc_url(), "https://rpc-elysium-mainnet.t.conduit.xyz");
    assert_eq!(mainnet.alchemy_rpc_url("KEY"), "https://elysium-mainnet.g.alchemy.com/v2/KEY");
    assert_eq!(mainnet.alchemy_ws_url("KEY"), "wss://elysium-mainnet.g.alchemy.com/v2/KEY");
    assert_eq!(mainnet.log_span(), 2_000, "the public node refuses an unfiltered eth_getLogs past it");
    assert_eq!(mainnet.verifier_url(), "https://contracts.conduit.xyz");
    assert_eq!(mainnet.faucet(), None, "mainnet has no faucet");
    assert_eq!(mainnet.bridge_url(), "https://elysium.kinetiq.xyz/bridge");
    assert_eq!(mainnet.faucet_url(), mainnet.bridge_url(), "mainnet HYPE is bridged in");
    assert_eq!(mainnet.min_base_fee(), 500_000_000, "0.5 gwei");
    assert_eq!(
        mainnet.address_url(Address::ZERO),
        "https://elysium.kinetiq.xyz/address/0x0000000000000000000000000000000000000000"
    );
    // It settles to HyperEVM, where its rollup lives.
    assert_eq!(mainnet.hyperliquid(), df_hyperliquid_core::Network::Mainnet);
    assert_eq!(mainnet.parent_chain_id(), 999);
    assert_eq!(mainnet.contracts().rollup.to_hex(), "0x508c173dfe5f737b3493195bf785d71fa76fd217");
    assert!(mainnet.is_mainnet());
    assert_eq!(Network::of_chain(99_901), Some(Network::Mainnet));
    assert_eq!(Network::of_chain(999), None, "HyperEVM is the parent, not an Elysium network");
}

#[test]
fn every_published_address_parsed() {
    // `address` falls back to zero for text that does not parse; none of these may.
    for network in Network::ALL {
        let rollup = network.contracts();
        let bridge = network.token_bridge();
        let required = [
            rollup.rollup,
            rollup.bridge,
            rollup.inbox,
            rollup.outbox,
            rollup.sequencer_inbox,
            rollup.rollup_event_inbox,
            rollup.challenge_manager,
            bridge.hyperevm_router,
            bridge.hyperevm_erc20_gateway,
            bridge.elysium_router,
            bridge.elysium_erc20_gateway,
            bridge.hyperevm_mirror_factory,
            bridge.elysium_bridge_factory,
        ];
        let optional = [
            bridge.hyperevm_whype_gateway,
            bridge.elysium_whype_gateway,
            bridge.hyperevm_mirror_gateway,
            bridge.elysium_bridge_wallet_gateway,
            bridge.hyperevm_hypercore_deposit_factory,
        ];
        let tokens = network.tokens().map(|tokens| [tokens.whype, tokens.usdc]);
        let all = required.into_iter().chain(optional.into_iter().flatten()).chain(tokens.into_iter().flatten());
        assert!(all.into_iter().all(|address| address != Address::ZERO), "{network}");
    }
    let tokens = Network::Mainnet.tokens().unwrap();
    assert_eq!(tokens.whype.to_hex(), "0xba876237b0f021a6c6d852d6c26e107997cc5e81");
    assert_eq!(tokens.usdc.to_hex(), "0xb47c4c8f73f009cc0c0d3f92b388d13e293f0b65");
    assert_eq!(Network::Testnet.tokens(), None, "not published");
    assert_ne!(Network::Mainnet.contracts(), Network::Testnet.contracts());
    assert_ne!(Network::Mainnet.token_bridge(), Network::Testnet.token_bridge());
}

#[test]
fn a_network_reads_from_what_a_person_types_and_testnet_is_the_default() {
    for typed in ["testnet", " Testnet ", "TEST"] {
        assert_eq!(typed.parse::<Network>(), Ok(Network::Testnet), "{typed:?}");
    }
    for typed in ["mainnet", " Mainnet ", "MAIN"] {
        assert_eq!(typed.parse::<Network>(), Ok(Network::Mainnet), "{typed:?}");
    }
    assert_eq!("devnet".parse::<Network>(), Err(UnknownNetwork("devnet".to_owned())));
    assert_eq!(Network::ALL.map(|network| network.to_string()), ["mainnet", "testnet"]);
    assert_eq!(Network::default(), Network::Testnet, "real HYPE only when asked for");
}
