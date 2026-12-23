//! Elysium testnet, read only: EL1Read's precompiles where the fork put them, `status()` against
//! the stamp in the same block, the height at `0x809`, and every other read still switched off. The
//! last check fails once Kinetiq turns another address on.

use df_elysium_core::client::BlockTag;
use df_elysium_core::el1read::{self, State};

use crate::tap::reader;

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

#[tokio::test]
#[ignore = "testnet"]
async fn only_the_height_is_switched_on() {
    let client = reader();
    for calldata in [&[][..], &[0; 32], &[0; 64]] {
        let all = client.read(&el1read::scan(calldata)).await.unwrap();
        assert_eq!(all.len(), 256);
        for one in all {
            let want = if one.address == el1read::HEIGHT { None } else { Some(2) };
            assert_eq!((one.success, one.unavailable()), (want.is_none(), want), "{one:?}");
        }
    }
    let before = BlockTag::Number(el1read::TESTNET_FIRST_BLOCK - 1);
    let all = el1read::scan(&[]).on(client.rpc(), before).await.unwrap();
    assert!(all.iter().all(|one| one.success && one.size == 0), "no code before the fork");
    let error = client.read(&el1read::probe()).await.expect_err("EL1Read answered: reads are on");
    assert_eq!(el1read::unavailable(&error), Some(2), "{error}");
}
