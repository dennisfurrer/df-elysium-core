//! Reads against Elysium testnet's own answers, 2026-12-24.

use crate::utils::hex;

use super::*;

fn word(value: u64) -> String {
    format!("{value:064x}")
}

fn bytes(words: &[u64]) -> Vec<u8> {
    hex::decode(&words.iter().map(|value| word(*value)).collect::<String>()).unwrap()
}

#[test]
fn a_read_calls_its_address_with_bare_arguments() {
    let user: Address = "0xfc1e58db628f96f05938a0982577d445c4a301d2".parse().unwrap();
    let call = account_margin_summary(1, user).call;
    assert_eq!(call.to.unwrap().to_hex(), "0x000000000000000000000000000000000000080f");
    let want = format!("{}{}{}", word(1), "0".repeat(24), "fc1e58db628f96f05938a0982577d445c4a301d2");
    assert_eq!(hex::encode(&call.data), want);
}

#[test]
fn every_read_is_at_its_own_address() {
    let at = [
        position(ANY, 0).call.to,
        spot_balance(ANY, 0).call.to,
        user_vault_equity(ANY, ANY).call.to,
        withdrawable(ANY).call.to,
        delegations(ANY).call.to,
        delegator_summary(ANY).call.to,
        mark_px(0).call.to,
        oracle_px(0).call.to,
        spot_px(0).call.to,
        super::super::height().call.to,
        perp_asset_info(0).call.to,
        spot_info(0).call.to,
        token_info(0).call.to,
        token_supply(0).call.to,
        bbo(0).call.to,
        account_margin_summary(0, ANY).call.to,
        core_user_exists(ANY).call.to,
        borrow_lend_user_state(ANY, 0).call.to,
        borrow_lend_reserve_state(0).call.to,
        position2(ANY, 0).call.to,
        outcome_status(0).call.to,
    ];
    for (want, at) in (0x800u16..).zip(at) {
        assert_eq!(at.unwrap(), hyperevm::address(want), "{want:#x}");
    }
}

#[test]
fn answers_decode() {
    assert_eq!(mark_px(0).decode(&bytes(&[0x8_fcaa])).unwrap(), 588_970);
    let quote = bbo(0).decode(&bytes(&[0x8_fb1a, 0x8_fd90])).unwrap();
    assert_eq!((quote.bid, quote.ask), (588_570, 589_200));
    let margin = account_margin_summary(0, ANY).decode(&bytes(&[0x7604_6700, 0, 0, 0x7604_6700])).unwrap();
    assert_eq!((margin.account_value, margin.ntl_pos), (1_980_000_000, 0), "1,980 USDC");
    let flat = position(ANY, 0).decode(&bytes(&[0, 0, 0, 10, 0])).unwrap();
    assert_eq!((flat.szi, flat.leverage, flat.is_isolated), (0, 10, false));
    assert!(core_user_exists(ANY).decode(&bytes(&[1])).unwrap());
    assert!(mark_px(0).decode(&[]).is_err(), "no code at the address: mainnet");
}
