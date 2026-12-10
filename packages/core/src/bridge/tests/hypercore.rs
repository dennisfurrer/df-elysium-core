//! Deposit wallets against EACCAT (spot token 1332) on mainnet as read on 2026-12-10: its wallet
//! `0x86f2..141f` answers `walletFor`, `predictWallet` and `walletBySalt` for this salt, its
//! system address is `0x20..0534`, and its underlying has 18 decimals against HyperCore's 8
//! (`evmExtraWeiDecimals` 10). Calldata against Foundry's `cast calldata`.

use crate::utils::hex;

use super::*;

fn address(text: &str) -> Address {
    text.parse().unwrap()
}

#[test]
fn a_spot_token_s_system_address_is_0x20_then_its_index() {
    assert_eq!(system_address(1332).to_hex(), "0x2000000000000000000000000000000000000534");
    assert_eq!(system_address(296).to_hex(), "0x2000000000000000000000000000000000000128");
    assert_eq!(system_address(1234).to_hex(), "0x20000000000000000000000000000000000004d2", "the docs' example");
    assert_eq!(system_address(0).to_hex(), "0x2000000000000000000000000000000000000000");
}

#[test]
fn a_wallet_s_salt_and_its_reads_name_the_factory() {
    let underlying = address("0x5Ad6fb021897aD25aA755F67D8Cb934a49704Aaf");
    let deployer = address("0x23817fb5cb329d3f59b80dec6719b1aac7efe79f");
    assert_eq!(
        salt(underlying, 1332, deployer).to_hex(),
        "0xafcfce9959826669d716d0ad6815e3b3b12bf8366379cdc03e97f40b49e4f12e"
    );
    let factory = Network::Mainnet.token_bridge().hyperevm_hypercore_deposit_factory;
    assert_eq!(wallet_for(Network::Mainnet, underlying, 1332, deployer).unwrap().call.to, factory);
    assert_eq!(
        create_wallet(Network::Testnet, underlying, 1, deployer).unwrap().to,
        Network::Testnet.token_bridge().hyperevm_hypercore_deposit_factory
    );
}

#[test]
fn a_deposit_names_core_spot_and_carries_no_value() {
    let wallet = address("0x86f273a9dfb892cb09d9e54fd2e72f2e41f8141f");
    let call = deposit_for(
        wallet,
        address("0x00000000000000000000000000000000000c0ffe"),
        U256::from_u64(1_000_000_000_000_000_000),
    );
    assert_eq!((call.to, call.value), (Some(wallet), U256::ZERO));
    assert_eq!(
        hex::encode_prefixed(&call.data),
        "0xc23c545a00000000000000000000000000000000000000000000000000000000000c0ffe0000000000000000000000000000000000000000000000000de0b6b3a764000000000000000000000000000000000000000000000000000000000000ffffffff"
    );
    assert_eq!(&deposit(wallet, U256::ONE).data[..4], &DEPOSIT.selector());
}

#[test]
fn amounts_scale_by_the_extra_decimals_and_must_be_whole_core_wei() {
    let one = U256::from_u64(1_000_000_000_000_000_000);
    assert_eq!(core_wei(one, 10), Ok(U256::from_u64(100_000_000)), "1e18 at 18 decimals is 1e8 at 8");
    let unaligned = one.checked_add(U256::ONE).unwrap();
    assert_eq!(
        core_wei(unaligned, 10),
        Err(NotAligned { amount: unaligned, unit: U256::from_u64(10_000_000_000) }),
        "as the wallet refuses it"
    );
    assert_eq!(core_wei(U256::from_u64(5), 0), Ok(U256::from_u64(5)));
    assert_eq!(core_wei(U256::from_u64(1_000_000), -2), Ok(U256::from_u64(100_000_000)), "6 decimals to 8");
    assert_eq!(evm_amount(U256::from_u64(100_000_000), 10), Some(one));
    assert_eq!(evm_amount(U256::from_u64(100_000_000), -2), Some(U256::from_u64(1_000_000)));
    assert_eq!(evm_amount(U256::from_u64(101), -2), None, "a fraction of a unit");
}
