//! Reads an Elysium network's chain, ArbOS and gas, and prints what a HYPE transfer costs, split
//! between Elysium's execution and HyperEVM's data: `cargo run -p df-elysium-core --example fees
//! [-- --network mainnet]`.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::client::{BlockTag, Call};
use df_elysium_core::nitro::{gas_info, sys};
use df_elysium_core::utils::hype;
use df_elysium_core::{Address, Client, U256};

#[tokio::main]
async fn main() -> support::Result<()> {
    let client = Client::reader(Native::new(), support::network(&support::Args::read())?);

    let block = client.block(BlockTag::Latest, false).await?.ok_or("no latest block")?;
    let reported = client.read(&sys::arb_os_version()).await?;
    println!("Elysium {}  chain {}", client.network(), client.chain_id().await?);
    println!("        block {}  at HyperEVM block {}", block.number, block.l1_block_number);
    println!("        ArbOS {} (arbOSVersion {reported})  send count {}", sys::arbos(reported), block.send_count);

    let prices = client.read(&gas_info::prices_in_wei()).await?;
    let floor = client.read(&gas_info::minimum_gas_price()).await?;
    println!("\nbase fee {} wei, floor {floor}", prices.per_arb_gas_total);
    println!("HyperEVM data {} wei per unit", prices.per_l1_calldata_unit);

    // The transfer goes to the testnet operator, an account with no code on either network. It is
    // simulated from an address that holds HYPE: the operator itself on testnet, the WHYPE contract
    // on mainnet.
    let recipient: Address = "0xA16A365aE8f34EDaDB8157849d4ACe274bBa9164".parse()?;
    let sender = client.network().tokens().map_or(recipient, |tokens| tokens.whype);
    let transfer = Call { to: Some(recipient), value: U256::ONE, data: Vec::new() };
    let estimate = client.estimate(Some(sender), &transfer).await?;
    println!("\na HYPE transfer: {} gas, {} of it HyperEVM's data", estimate.gas, estimate.gas_for_l1);
    println!("                 {} HYPE, {} HYPE of it data", estimate.hype()?, hype(estimate.cost_for_l1())?);
    Ok(())
}
