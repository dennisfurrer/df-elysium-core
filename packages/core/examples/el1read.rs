//! EL1Read on Elysium testnet: how fresh its HyperCore data is, the HyperCore block the latest
//! blocks are pinned to, and whether reads are on yet: `cargo run -p df-elysium-core --example
//! el1read`.

use df_elysium_core::Network;
use df_elysium_core::client::native::Native;
use df_elysium_core::client::{BlockTag, Client};
use df_elysium_core::el1read::{self, Record};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::reader(Native::new(), Network::Testnet);

    let status = client.read(&el1read::status()).await?;
    println!("status       {:?}, data {} ms old", status.state, status.age_ms);
    println!("HyperCore    block {} at {} ms", status.height, status.time_ms);

    let head = client.block_number().await?;
    for number in head - 4..=head {
        let block = client.block(BlockTag::Number(number), true).await?.ok_or("no block")?;
        match el1read::header(&block) {
            Some(header) => match &header.record {
                Record::Stamp(stamp) => {
                    let age = header.time_ms(block.timestamp).map(|time| stamp.age_ms(time)).unwrap_or_default();
                    println!("block {number} pinned to HyperCore {} ({age} ms old)", stamp.height);
                }
                other => println!("block {number} carries {other:?}"),
            },
            None => println!("block {number} carries no header (from the delayed inbox)"),
        }
    }

    match client.read(&el1read::probe()).await {
        Ok(answer) => println!("reads        on: 0x800 answered {} bytes", answer.len()),
        Err(error) => match el1read::unavailable(&error) {
            Some(reason) => println!("reads        off: EL1ReadUnavailable({reason})"),
            None => println!("reads        0x800 failed otherwise: {error}"),
        },
    }
    Ok(())
}
