//! How fresh EL1Read's HyperCore data is, block by block, and a check an application can run
//! before it relies on a result: `cargo run -p df-elysium-core --example el1read_freshness --
//! [--blocks 30] [--from 36849830] [--max-age-ms 1000]`.
//!
//! For each block it reads the block's own stamp and `status()` at that block, and says whether
//! they agree and whether the data would pass the check. `--from` replays any earlier range: from
//! 36849830 it shows the stall of 2026-12-18, where the data went Lagging, then Stale, then
//! recovered at block 36850006.

#[path = "support/mod.rs"]
mod support;

use std::time::Duration;

use df_elysium_core::Network;
use df_elysium_core::client::native::Native;
use df_elysium_core::client::{BlockTag, Client};
use df_elysium_core::el1read::{self, Record, State, Status};

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let count: u64 = args.parsed("blocks", 30)?;
    let max_age_ms: u64 = args.parsed("max-age-ms", 1_000)?;
    let client = Client::reader(Native::new(), Network::Testnet);
    let head = client.block_number().await?;
    let from = match args.value("from") {
        Some(from) => from.parse()?,
        None => head.saturating_sub(count),
    };

    println!("EL1Read freshness on Elysium testnet, blocks {from} to {}", from + count - 1);
    println!();
    println!("What is compared:");
    println!("  stamp     the HyperCore block this Elysium block records (ArbOS's first transaction)");
    println!("  status()  what 0x...0e15 reports at the same block");
    println!("Expected:");
    println!("  - status() reports the block's own stamp: the same HyperCore height and time, and an");
    println!("    age equal to the block's time in ms minus the HyperCore time. It does not lag.");
    println!("  - A block from the delayed inbox (a deposit) has no stamp. status() keeps the last");
    println!("    one, so its age grows and 'unchanged' counts up. The same happens when HyperCore");
    println!("    itself has not moved on, and the sequencer stamps the same height again.");
    println!("  - If HyperCore data stops arriving: Lagging above about 2 s, then Stale above about");
    println!("    40 s, when the sequencer stops stamping and writes empty records.");
    println!("The check passes when: state is Fresh, not halted, and the age is at most {max_age_ms} ms.");
    println!();
    println!("    block   HyperCore    age ms  unchanged     status  stamp     check");

    let (mut passed, mut failed, mut agreed, mut disagreed) = (0u64, 0u64, 0u64, 0u64);
    let mut oldest = 0u64;
    for number in from..from + count {
        let block = client.block(BlockTag::Number(number), true).await?.ok_or("no such block")?;
        let status = el1read::status().on(client.rpc(), BlockTag::Number(number)).await?;
        let header = el1read::header(&block);
        let stamp = match header.as_ref().map(|header| &header.record) {
            Some(Record::Stamp(stamp)) => {
                let time = header.as_ref().and_then(|header| header.time_ms(block.timestamp));
                let same = status.height == stamp.height
                    && status.time_ms == stamp.time_ms
                    && time.map(|time| stamp.age_ms(time)) == Some(status.age_ms);
                if same {
                    agreed += 1;
                    "agrees".to_owned()
                } else {
                    disagreed += 1;
                    format!("DIFFERS: stamp {} at {}", stamp.height, stamp.time_ms)
                }
            }
            Some(Record::Empty) => "empty".to_owned(),
            Some(Record::StateChange { code, .. }) => format!("EL1S {code}"),
            Some(Record::Other { tag, .. }) => format!("tag {}", String::from_utf8_lossy(tag)),
            None => "none: from the delayed inbox".to_owned(),
        };
        let verdict = check(&status, max_age_ms);
        match &verdict {
            Ok(()) => passed += 1,
            Err(_) => failed += 1,
        }
        oldest = oldest.max(status.age_ms);
        println!(
            "{number:>9}  {:>10}  {:>8}  {:>9}  {:>9}  {stamp:<9} {}",
            status.height,
            status.age_ms,
            status.blocks_since_update,
            name(status.state),
            verdict.err().unwrap_or_else(|| "ok".to_owned())
        );
        // Kinetiq's public node answers HTTP 429 to a burst.
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    println!();
    println!("stamps that agree with status(): {agreed}, that differ: {disagreed} (expected 0)");
    println!("check passed {passed}, failed {failed}; oldest data {oldest} ms");
    Ok(())
}

/// What an application can check before it relies on a result read at the same block: the state
/// is Fresh, the sequencer is still stamping, and the data is at most `max_age_ms` old.
fn check(status: &Status, max_age_ms: u64) -> Result<(), String> {
    if status.state != State::Fresh {
        return Err(format!("state {}", name(status.state)));
    }
    if status.halted {
        return Err("halted".to_owned());
    }
    if status.age_ms > max_age_ms {
        return Err(format!("{} ms old", status.age_ms));
    }
    Ok(())
}

fn name(state: State) -> String {
    match state {
        State::Fresh => "Fresh".to_owned(),
        State::Lagging => "Lagging".to_owned(),
        State::Stale => "Stale".to_owned(),
        State::Other(code) => format!("state {code}"),
    }
}
