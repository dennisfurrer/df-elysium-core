//! Access lists against `eth_createAccessList`'s own answer on Elysium testnet, 2026-12-24.

use super::super::{account_margin_summary, height, mark_px, position, status, withdrawable};
use super::*;

const USER: &str = "0xfc1e58db628f96f05938a0982577d445c4a301d2";
const OTHER: &str = "0x582528641b1eb420c57a335a747b374cd36d885d";

#[test]
fn the_list_is_the_one_the_node_makes() {
    let (user, other): (Address, Address) = (USER.parse().unwrap(), OTHER.parse().unwrap());
    let margin = account_margin_summary(0, user);
    let calls = [
        &margin.call,
        &position(user, 3).call,
        &mark_px(3).call,
        &mark_px(4).call,
        &account_margin_summary(0, other).call,
        &margin.call,
        &withdrawable(user).call,
        &height().call,
        &status().call,
    ];
    let list = access_list(calls).unwrap();
    let said: Vec<(String, Vec<String>)> = list
        .iter()
        .map(|item| (item.address.to_hex(), item.storage_keys.iter().map(|key| key.to_hex()).collect()))
        .collect();
    let want = [
        (
            "0x0000000000000000000000000000000000000803",
            vec!["0x000000000000000000000000fc1e58db628f96f05938a0982577d445c4a301d2"],
        ),
        (
            "0x0000000000000000000000000000000000000806",
            vec![
                "0x0000000000000000000000000000000000000000000000000000000000000003",
                "0x0000000000000000000000000000000000000000000000000000000000000004",
            ],
        ),
        (
            "0x0000000000000000000000000000000000000e16",
            vec![
                "0x0000000040000000000000000000000000fc1e58db628f96f05938a0982577d4",
                "0x000145c4a301d200000000000000000000000000000000000000000000000000",
                "0x0002000000000000030000000000000000000000000000000000000000000000",
                "0x01000f0040000000000000000000000000000000000000000000000000000000",
                "0x01010000000000000000000000000000000000582528641b1eb420c57a335a74",
                "0x01027b374cd36d885d0000000000000000000000000000000000000000000000",
                "0x02000f0040000000000000000000000000000000000000000000000000000000",
                "0x02010000000000000000000000000000000000fc1e58db628f96f05938a09825",
                "0x020277d445c4a301d20000000000000000000000000000000000000000000000",
            ],
        ),
    ];
    let want: Vec<(String, Vec<String>)> = want
        .into_iter()
        .map(|(address, keys)| (address.to_owned(), keys.into_iter().map(str::to_owned).collect()))
        .collect();
    assert_eq!(said, want);
}

#[test]
fn nothing_to_declare_and_too_much() {
    assert_eq!(access_list([&height().call, &status().call]).unwrap(), Vec::new());
    let user: Address = USER.parse().unwrap();
    let calls: Vec<_> = (0u16..257).map(|perp| position(user, perp).call).collect();
    assert_eq!(access_list(&calls[..256]).unwrap()[0].storage_keys.len(), 768);
    assert_eq!(access_list(&calls), None, "a read's number is one byte");
}
