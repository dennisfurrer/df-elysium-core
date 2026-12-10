//! A mirror's registration against Foundry's `cast calldata` (1.5), with Kinetiq's docs' sample
//! fees (`maxGas` 300,000, `maxSubmissionCost` 4e14, a 1 gwei bid), for the PROBE token paired on
//! mainnet.

use crate::bridge::token::TokenFees;
use crate::utils::hex;

use super::*;

fn address(text: &str) -> Address {
    text.parse().unwrap()
}

fn sample() -> Registration {
    let fees = TokenFees {
        max_gas: 300_000,
        gas_price_bid: U256::from_u64(1_000_000_000),
        max_submission_cost: U256::from_u64(400_000_000_000_000),
    };
    Registration::from_fees(fees, address("0x00000000000000000000000000000000000c0ffe"))
}

#[test]
fn a_registration_carries_both_values_and_encodes_the_tuple_inline() {
    let registration = sample();
    assert_eq!(registration.value_for_gateway(), Some(U256::from_u64(700_000_000_000_000)));
    assert_eq!(registration.value(), Some(U256::from_u64(1_400_000_000_000_000)), "msg.value = gateway + router");
    let metadata = Metadata { name: "Probe Token".to_owned(), symbol: "PROBE".to_owned(), decimals: 18 };
    let token = address("0x8484a00afaed93b7c0c980c99adb5715a3b6235f");
    let call = create_and_register_mirror(Network::Mainnet, token, &metadata, &registration).unwrap();
    assert_eq!(
        (call.to, call.value),
        (Some(Network::Mainnet.token_bridge().hyperevm_mirror_factory), registration.value().unwrap())
    );
    assert_eq!(
        hex::encode_prefixed(&call.data),
        "0x781fe7bc0000000000000000000000008484a00afaed93b7c0c980c99adb5715a3b6235f000000000000000000000000000000000000000000000000000000000000018000000000000000000000000000000000000000000000000000000000000001c0000000000000000000000000000000000000000000000000000000000000001200000000000000000000000000000000000000000000000000016bcc41e9000000000000000000000000000000000000000000000000000000016bcc41e9000000000000000000000000000000000000000000000000000000000000000493e000000000000000000000000000000000000000000000000000000000000493e0000000000000000000000000000000000000000000000000000000003b9aca0000000000000000000000000000000000000000000000000000027ca57357c00000000000000000000000000000000000000000000000000000027ca57357c00000000000000000000000000000000000000000000000000000000000000c0ffe000000000000000000000000000000000000000000000000000000000000000b50726f626520546f6b656e000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000550524f4245000000000000000000000000000000000000000000000000000000"
    );
    let again = register_mirror(Network::Mainnet, address("0xe127edcd03fe8478ac3822f31323b7bbc9194656"), &registration)
        .unwrap();
    assert_eq!(
        hex::encode_prefixed(&again.data),
        "0x1f2c58ac000000000000000000000000e127edcd03fe8478ac3822f31323b7bbc919465600000000000000000000000000000000000000000000000000016bcc41e9000000000000000000000000000000000000000000000000000000016bcc41e9000000000000000000000000000000000000000000000000000000000000000493e000000000000000000000000000000000000000000000000000000000000493e0000000000000000000000000000000000000000000000000000000003b9aca0000000000000000000000000000000000000000000000000000027ca57357c00000000000000000000000000000000000000000000000000000027ca57357c00000000000000000000000000000000000000000000000000000000000000c0ffe"
    );
}

#[test]
fn the_wallet_is_made_on_elysium_and_each_view_asks_its_own_chain_s_factory() {
    let bridge = Network::Testnet.token_bridge();
    let token = address("0x8484a00afaed93b7c0c980c99adb5715a3b6235f");
    let call = create_wallet(Network::Testnet, token);
    assert_eq!((call.to, call.value), (Some(bridge.elysium_bridge_factory), U256::ZERO));
    assert_eq!(hex::encode_prefixed(&call.data[..4]), "0x".to_owned() + &hex::encode(&CREATE_L2_WALLET.selector()));
    for read in [
        wallet_for(Network::Testnet, token),
        predict_wallet(Network::Testnet, token),
        mirror_of(Network::Testnet, token),
    ] {
        assert_eq!(read.call.to, Some(bridge.elysium_bridge_factory));
    }
    let metadata = Metadata { name: "Probe Token".to_owned(), symbol: "PROBE".to_owned(), decimals: 18 };
    let on_hyperevm = [
        predict_mirror(Network::Testnet, token, &metadata),
        mirror_for(Network::Testnet, token, &metadata),
        wallet_of(Network::Testnet, token),
        elysium_token_of(Network::Testnet, token),
    ];
    for read in on_hyperevm {
        assert_eq!(read.call.to, Some(bridge.hyperevm_mirror_factory));
    }
    let word = crate::B256::from_address(token).0;
    assert_eq!(wallet_for(Network::Testnet, token).decode(&word), Ok(token));
    let huge = Registration { gas_price_bid: U256::MAX, ..sample() };
    assert_eq!(create_and_register_mirror(Network::Testnet, token, &metadata, &huge), None);
}
