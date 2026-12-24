//! Elysium testnet, read only: EL1Read's precompiles where the fork put them, `status()` against
//! the stamp in the same block, the height at `0x809`, every read against HyperEVM testnet's answer
//! to the same call, and the access list against the node's own.

use std::fmt::Debug;

use df_elysium_core::Address;
use df_elysium_core::client::{BlockTag, Call, Read};
use df_elysium_core::el1read::{self, State};
use df_elysium_core::{U256, client::rpc::nitro};

use crate::tap::{parent, reader};

/// An account with USDC on HyperCore testnet, and HYPE on Elysium testnet's side for gas.
const TRADER: &str = "0xfc1e58db628f96f05938a0982577d445c4a301d2";
/// Holds a little HYPE on Elysium testnet.
const FUNDED: &str = "0x582528641b1eb420c57a335a747b374cd36d885d";

#[tokio::test]
#[ignore = "testnet"]
async fn the_precompiles_arrived_with_the_fork() {
    let client = reader();
    let before = BlockTag::Number(el1read::TESTNET_FIRST_BLOCK - 1);
    let first = BlockTag::Number(el1read::TESTNET_FIRST_BLOCK);
    for at in [el1read::FIRST, el1read::LAST, el1read::STATUS] {
        assert!(client.rpc().code(at, before).await.unwrap().is_empty(), "{at} before the fork");
        assert_eq!(client.rpc().code(at, first).await.unwrap(), vec![0xfe], "{at} from the fork");
    }
    let block = client.block(first, false).await.unwrap().unwrap();
    assert_eq!(block.timestamp, el1read::TESTNET_FIRST_TIME);
    assert_eq!(block.arbos_version(), 61, "no ArbOS upgrade");
}

#[tokio::test]
#[ignore = "testnet"]
async fn status_reports_the_stamp_in_the_same_block() {
    let client = reader();
    let head = client.block_number().await.unwrap();
    // A block from the delayed inbox carries no stamp: look back until one does.
    for number in (head - 20..head - 2).rev() {
        let block = client.block(BlockTag::Number(number), true).await.unwrap().unwrap();
        let Some(header) = el1read::header(&block) else { continue };
        let Some(stamp) = header.stamp() else { continue };
        assert_eq!((header.version, stamp.block), (2, number));
        let status = el1read::status().on(client.rpc(), BlockTag::Number(number)).await.unwrap();
        assert_eq!((status.height, status.time_ms), (stamp.height, stamp.time_ms));
        assert_eq!(status.age_ms, stamp.age_ms(header.time_ms(block.timestamp).unwrap()));
        assert_eq!(status.state, State::Fresh, "{status:?}");
        assert!(status.height > 818_000_000 && status.age_ms < 2_000, "{status:?}");
        return;
    }
    panic!("no stamped block in the last 20");
}

#[tokio::test]
#[ignore = "testnet"]
async fn the_height_is_the_one_status_reports() {
    let client = reader();
    let block = BlockTag::Number(client.block_number().await.unwrap() - 2);
    let height = el1read::height().on(client.rpc(), block).await.unwrap();
    assert_eq!(height, el1read::status().on(client.rpc(), block).await.unwrap().height);
}

/// Holds Elysium's answer against HyperEVM's to the same call. Prices move between the two calls, so
/// it asks up to six times.
async fn same<T: Debug + PartialEq>(name: &str, read: Read<T>) {
    let (elysium, hyperevm) = (reader(), parent());
    let mut last = None;
    for _ in 0..6 {
        let ours = elysium.read(&read).await.unwrap_or_else(|error| panic!("{name}: {error}"));
        let theirs = read.on(&hyperevm, BlockTag::Latest).await.unwrap_or_else(|error| panic!("{name}: {error}"));
        if ours == theirs {
            return;
        }
        last = Some((ours, theirs));
    }
    panic!("{name}: Elysium and HyperEVM differ: {last:?}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn account_reads_answer_what_hyperevm_answers() {
    let user: Address = TRADER.parse().unwrap();
    let vault: Address = "0xa15099a30bbf2e68942d6f4c43d70d04faeab0a0".parse().unwrap();
    same("position", el1read::position(user, 3)).await;
    same("position2", el1read::position2(user, 3)).await;
    same("spot_balance", el1read::spot_balance(user, 0)).await;
    same("user_vault_equity", el1read::user_vault_equity(user, vault)).await;
    same("withdrawable", el1read::withdrawable(user)).await;
    same("delegations", el1read::delegations(user)).await;
    same("delegator_summary", el1read::delegator_summary(user)).await;
    same("account_margin_summary", el1read::account_margin_summary(0, user)).await;
    same("core_user_exists", el1read::core_user_exists(user)).await;
    same("core_user_exists, unknown", el1read::core_user_exists(Address::from_bytes([0xde; 20]))).await;
}

#[tokio::test]
#[ignore = "testnet"]
async fn market_reads_answer_what_hyperevm_answers() {
    same("mark_px", el1read::mark_px(3)).await;
    same("oracle_px", el1read::oracle_px(3)).await;
    same("spot_px", el1read::spot_px(1035)).await;
    same("bbo, spot", el1read::bbo(10_000)).await;
    same("perp_asset_info", el1read::perp_asset_info(3)).await;
    same("spot_info", el1read::spot_info(1035)).await;
    same("token_info", el1read::token_info(0)).await;
    same("token_supply", el1read::token_supply(0)).await;
    same("borrow_lend_reserve_state", el1read::borrow_lend_reserve_state(0)).await;
    same("outcome_status", el1read::outcome_status(0)).await;
    let quote = reader().read(&el1read::bbo(3)).await.unwrap();
    assert!(quote.bid > 0 && quote.bid < quote.ask, "{quote:?}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn a_refused_input_and_an_old_block_revert() {
    let client = reader();
    let error = client.read(&el1read::mark_px(999_999)).await.expect_err("no such perp");
    assert_eq!(el1read::unavailable(&error), None, "refused, not off: {error}");
    let old = BlockTag::Number(client.block_number().await.unwrap() - 1_000);
    let error = el1read::mark_px(3).on(client.rpc(), old).await.expect_err("an old block answered");
    assert_eq!(el1read::unavailable(&error), Some(2), "{error}");
}

#[tokio::test]
#[ignore = "testnet"]
async fn a_scan_finds_the_reads() {
    let client = reader();
    let all = client.read(&el1read::scan(&[0; 32])).await.unwrap();
    assert_eq!(all.len(), 256);
    for low in [0x03, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0e, 0x10, 0x12, 0x14] {
        assert!(all[low].success && all[low].size >= 32, "{:?}", all[low]);
    }
    let before = BlockTag::Number(el1read::TESTNET_FIRST_BLOCK - 1);
    let all = el1read::scan(&[]).on(client.rpc(), before).await.unwrap();
    assert!(all.iter().all(|one| one.success && one.size == 0), "no code before the fork");
}

#[tokio::test]
#[ignore = "testnet"]
async fn a_transaction_must_declare_its_reads_as_the_node_does() {
    let client = reader();
    let (from, user): (Address, Address) = (FUNDED.parse().unwrap(), TRADER.parse().unwrap());
    for read in [el1read::mark_px(3).call, el1read::account_margin_summary(0, user).call] {
        let call = Call { to: read.to, value: U256::ZERO, data: read.data.clone() };
        let bare = client.run(nitro::estimate_gas_with(from, &call, &[])).await.expect_err("undeclared");
        assert!(bare.to_string().contains("undeclared precompile read"), "{bare}");
        let list = el1read::access_list([&read]).unwrap();
        let node = client.run(nitro::create_access_list(from, &call, 300_000, BlockTag::Latest)).await.unwrap();
        assert_eq!((&node.access_list, &node.error), (&list, &None));
        let gas = client.run(nitro::estimate_gas_with(from, &call, &list)).await.unwrap();
        assert!(gas > U256::from(21_000u64), "{gas:?}");
    }
}
