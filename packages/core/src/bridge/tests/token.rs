//! Router transfers against Foundry's `cast calldata` (1.5) for the same arguments, and fees
//! against the figures a simulated USDC deposit on mainnet carried on 2026-12-10: 740 bytes of
//! gateway calldata, HyperEVM's base fee near 0.1 gwei, and a value one wei short refused with
//! `InsufficientValue`.

use crate::utils::hex;

use super::*;

const RECIPIENT: &str = "0x00000000000000000000000000000000000c0ffe";
const USDC_ON_HYPEREVM: &str = "0xb88339CB7199b77E23DB6E890353E22632Ba630f";
const PROBE_MIRROR: &str = "0xe127edcd03fe8478ac3822f31323b7bbc9194656";

fn address(text: &str) -> Address {
    text.parse().unwrap()
}

#[test]
fn a_transfer_from_hyperevm_encodes_its_submission_cost_and_carries_its_fees() {
    let fees = TokenFees {
        max_gas: MAX_GAS,
        gas_price_bid: U256::from_u64(1_000_000_000),
        max_submission_cost: U256::from_u64(1_168_000_000_000),
    };
    let call =
        to_elysium(Network::Mainnet, address(USDC_ON_HYPEREVM), address(RECIPIENT), U256::from_u64(1_000_000), &fees)
            .unwrap();
    assert_eq!(call.to, Some(Network::Mainnet.token_bridge().hyperevm_router));
    assert_eq!(call.value, U256::from_u64(301_168_000_000_000), "submission plus gas at the bid");
    assert_eq!(
        hex::encode_prefixed(&call.data),
        "0xd2ce7d65000000000000000000000000b88339cb7199b77e23db6e890353e22632ba630f00000000000000000000000000000000000000000000000000000000000c0ffe00000000000000000000000000000000000000000000000000000000000f424000000000000000000000000000000000000000000000000000000000000493e0000000000000000000000000000000000000000000000000000000003b9aca0000000000000000000000000000000000000000000000000000000000000000c000000000000000000000000000000000000000000000000000000000000000600000000000000000000000000000000000000000000000000000010ff239a00000000000000000000000000000000000000000000000000000000000000000400000000000000000000000000000000000000000000000000000000000000000"
    );
}

#[test]
fn a_transfer_from_elysium_carries_no_value_and_no_data() {
    let call = to_hyperevm(
        Network::Mainnet,
        address(PROBE_MIRROR),
        address(RECIPIENT),
        U256::from_u64(1_000_000_000_000_000_000),
    );
    assert_eq!((call.to, call.value), (Some(Network::Mainnet.token_bridge().elysium_router), U256::ZERO));
    assert_eq!(
        hex::encode_prefixed(&call.data),
        "0xd2ce7d65000000000000000000000000e127edcd03fe8478ac3822f31323b7bbc919465600000000000000000000000000000000000000000000000000000000000c0ffe0000000000000000000000000000000000000000000000000de0b6b3a76400000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c00000000000000000000000000000000000000000000000000000000000000000"
    );
    assert_eq!(
        to_hyperevm(Network::Testnet, address(PROBE_MIRROR), address(RECIPIENT), U256::ONE).to,
        Some(Network::Testnet.token_bridge().elysium_router)
    );
}

#[test]
fn fees_double_both_prices_and_bid_at_least_one_gwei() {
    let quoted = TokenFees::quote(740, U256::from_u64(100_000_000), U256::from_u64(500_000_000));
    assert_eq!(quoted.max_gas, 300_000);
    assert_eq!(quoted.gas_price_bid, U256::from_u64(1_000_000_000), "twice mainnet's 0.5 gwei");
    // (1400 + 6 * 740) units at twice 0.1 gwei.
    assert_eq!(quoted.max_submission_cost, U256::from_u64(5_840 * 200_000_000));
    assert_eq!(quoted.value(), Some(U256::from_u64(300_000 * 1_000_000_000 + 5_840 * 200_000_000)));
    let testnet = TokenFees::quote(740, U256::from_u64(100_000_000), U256::from_u64(100_000_000));
    assert_eq!(testnet.gas_price_bid, U256::from_u64(MIN_GAS_PRICE_BID), "0.2 gwei is under the floor");
    let busy = TokenFees::quote(740, U256::ZERO, U256::from_u64(3_000_000_000));
    assert_eq!(busy.gas_price_bid, U256::from_u64(6_000_000_000));
    let huge = TokenFees { max_gas: u64::MAX, gas_price_bid: U256::MAX, max_submission_cost: U256::ZERO };
    assert_eq!(
        (huge.value(), to_elysium(Network::Mainnet, Address::ZERO, Address::ZERO, U256::ONE, &huge)),
        (None, None)
    );
}

#[test]
fn router_reads_go_to_the_right_chain_s_router_and_a_transfer_id_reads_from_its_bytes() {
    let bridge = Network::Mainnet.token_bridge();
    assert_eq!(gateway(Network::Mainnet, address(USDC_ON_HYPEREVM)).call.to, Some(bridge.hyperevm_router));
    assert_eq!(elysium_gateway(Network::Mainnet, address(USDC_ON_HYPEREVM)).call.to, Some(bridge.elysium_router));
    assert_eq!(elysium_token(Network::Mainnet, address(USDC_ON_HYPEREVM)).call.to, Some(bridge.hyperevm_router));
    // `outboundTransfer`'s answer on HyperEVM in the simulation: message 0x29bf1e inside `bytes`.
    let mut answer = Vec::new();
    for word in [0x20u64, 0x20, 0x29_bf1e] {
        answer.extend_from_slice(&U256::from_u64(word).to_be_bytes());
    }
    assert_eq!(transfer_id(&answer), Some(U256::from_u64(0x29_bf1e)));
    assert_eq!(transfer_id(&[]), None);
}
