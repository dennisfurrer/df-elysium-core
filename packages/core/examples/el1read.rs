//! EL1Read on Elysium testnet: the precompiles' code, how fresh their HyperCore data is, the
//! HyperCore block each of the latest blocks is pinned to, and which reads are on. Each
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
    println!("(2026-12-17 16:00 UTC); it answers since 2026-12-24. The example el1read_reads makes typed");
    println!("reads. Kinetiq's docs: https://elysium.kinetiq.xyz/docs/el1read");

    section("1. The precompiles");
    println!("Expected: code 0xfe (a precompile) at the read address and the status address.");
    for (name, at) in [("reads ", el1read::FIRST), ("status", el1read::STATUS)] {
        let code = client.code(at).await?;
        let said = if code == [0xfe] { "0xfe, a precompile" } else { "not the expected 0xfe" };
        println!("  {name}  {at}  code {said}");
    }

    section("2. Freshness of the HyperCore data: status() at 0x...0e15");
    println!("Expected: state Fresh and data about 200 to 400 ms old. The state turns Lagging above");
    println!("2 s, Stale while HyperCore is halted for an upgrade, and 2 in any other outage.");
    let status = client.read(&el1read::status()).await?;
    let state = match status.state {
        State::Fresh => "Fresh: HyperCore data is arriving".to_owned(),
        State::Lagging => "Lagging: the data is more than about 2 s old".to_owned(),
        State::Stale => "Stale: HyperCore is halted for an upgrade".to_owned(),
        State::Other(2) => "2: the data stopped arriving".to_owned(),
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

    section("4. The HyperCore block height: 0x...0809");
    println!("Expected: a height above the one in section 2, by about 14 blocks for each second since.");
    println!("  HyperCore block   {}", client.read(&el1read::height()).await?);

    section("5. Which of the 256 read addresses answer: 0x...0800 to 0x...08ff");
    println!("All are called in one eth_call, with one zero word. Expected: most of 0x...0800 to");
    println!("0x...0814 answer. Those that need two arguments, such as 0x...0800, refuse one word");
    println!("and fail with 0 bytes. One call makes 32 reads at most, so most of the others fail,");
    println!("the reads at 0x...08ef and above included.");
    let mut off = 0;
    for one in client.read(&el1read::scan(&[0; 32])).await? {
        match (one.success, one.unavailable()) {
            (true, _) => println!("  {}  answers, {} bytes", one.address, one.size),
            (false, Some(2)) => off += 1,
            (false, Some(reason)) => println!("  {}  EL1ReadUnavailable({reason})", one.address),
            (false, None) => println!("  {}  another failure, {} bytes", one.address, one.size),
        }
    }
    println!("  {off} addresses did not answer: EL1ReadUnavailable(2)");
    Ok(())
}

fn section(title: &str) {
    println!();
    println!("{title}");
}
