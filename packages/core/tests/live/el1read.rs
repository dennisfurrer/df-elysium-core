//! Elysium testnet, read only: EL1Read's precompiles where the fork put them, `status()` against
//! the stamp in the same block, and reads still switched off. The last check fails once Kinetiq
//! turns reads on.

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
async fn reads_are_still_switched_off() {
    let client = reader();
    let error = client.read(&el1read::probe()).await.expect_err("EL1Read answered: reads are on");
    assert_eq!(el1read::unavailable(&error), Some(2), "{error}");
}
