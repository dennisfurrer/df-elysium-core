//! EL1Read on Elysium testnet: the precompiles' code, how fresh their HyperCore data is, the
//! HyperCore block each of the latest blocks is pinned to, and whether reads are on yet. Each
//! section prints what it checks and what to expect: `cargo run -p df-elysium-core --example
//! el1read`.

use df_elysium_core::Network;
use df_elysium_core::client::native::Native;
use df_elysium_core::client::{BlockTag, Client};
use df_elysium_core::el1read::{self, Record, State};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::reader(Native::new(), Network::Testnet);

    println!("EL1Read on Elysium testnet");
    println!();
    println!("EL1Read is Elysium's precompile for reading HyperCore data (prices, order books,");
    println!("balances) from a contract. Kinetiq installed it on testnet at block {}", el1read::TESTNET_FIRST_BLOCK);
    println!("(2026-12-17 16:00 UTC) and has not published its interface yet. Reads are switched");
    println!("off for now; this example shows what can be checked today.");

    section("1. The precompiles");
    println!("Expected: code 0xfe (a precompile) at the read address and the status address.");
    for (name, at) in [("reads ", el1read::FIRST), ("status", el1read::STATUS)] {
        let code = client.code(at).await?;
        let said = if code == [0xfe] { "0xfe, a precompile" } else { "not the expected 0xfe" };
        println!("  {name}  {at}  code {said}");
    }

    section("2. Freshness of the HyperCore data: status() at 0x...0e15");
    println!("Expected: state Fresh and data about 200 to 400 ms old. The state turns Lagging");
    println!("above about 2 s and Stale above about 40 s, when the sequencer stops stamping blocks.");
    let status = client.read(&el1read::status()).await?;
    let state = match status.state {
        State::Fresh => "Fresh: HyperCore data is arriving".to_owned(),
        State::Lagging => "Lagging: the data is more than about 2 s old".to_owned(),
        State::Stale => "Stale: the data is more than about 40 s old".to_owned(),
        State::Other(code) => format!("{code}: a state not seen before"),
    };
    println!("  state             {state}");
    println!("  data age          {} ms", status.age_ms);
    println!("  HyperCore block   {} (time {} unix ms)", status.height, status.time_ms);
    println!("  blocks unchanged  {} (blocks since the HyperCore height last moved on)", status.blocks_since_update);
    println!("  last stall        {} unix s (when the state last went to Stale or back)", status.changed_at);

    section("3. The HyperCore block each of the latest blocks is pinned to");
    println!("Each block built by the sequencer records the HyperCore block it was built against, in");
    println!("ArbOS's first transaction of the block. Expected: HyperCore heights that rise and data");
    println!("about 200 to 400 ms old. A block from the delayed inbox (a deposit) records nothing.");
    let head = client.block_number().await?;
    for number in head - 4..=head {
        let block = client.block(BlockTag::Number(number), true).await?.ok_or("no block")?;
        let line = match el1read::header(&block) {
            Some(header) => match &header.record {
                Record::Stamp(stamp) => {
                    let age = header.time_ms(block.timestamp).map(|time| stamp.age_ms(time)).unwrap_or_default();
                    format!("HyperCore block {}, data {age} ms old", stamp.height)
                }
                Record::Empty => "no HyperCore data: the sequencer had none fresh".to_owned(),
                other => format!("{other:?}"),
            },
            None => "no record: from the delayed inbox".to_owned(),
        };
        println!("  block {number}  {line}");
    }

    section("4. Reads at 0x...0800");
    println!("Expected today: every read reverts with EL1ReadUnavailable(2). Any other answer means");
    println!("Kinetiq has turned reads on.");
    match client.read(&el1read::probe()).await {
        Ok(answer) => println!("  ON: 0x800 answered {} bytes; reads are switched on", answer.len()),
        Err(error) => match el1read::unavailable(&error) {
            Some(2) => println!("  off, as expected: EL1ReadUnavailable(2)"),
            Some(reason) => println!("  off with a new reason: EL1ReadUnavailable({reason})"),
            None => println!("  changed: 0x800 failed with something else: {error}"),
        },
    }
    Ok(())
}

fn section(title: &str) {
    println!();
    println!("{title}");
}
