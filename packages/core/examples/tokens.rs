//! A token's way across: for a HyperEVM token, its representation on Elysium, its gateway (the
//! spender to approve) and what sending one unit costs; for an Elysium token, its wallet and
//! mirror. Reads only: `cargo run -p df-elysium-core --example tokens -- --network mainnet
//! [--token 0x..] [--elysium-token 0x..]`. Mainnet's defaults are USDC and Kinetiq's PROBE token.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::bridge::{mirror, token};
use df_elysium_core::client::Client;
use df_elysium_core::client::native::Native;
use df_elysium_core::transfer::erc20;
use df_elysium_core::utils::hype;
use df_elysium_core::{Address, U256};

const USDC_ON_HYPEREVM: &str = "0xb88339CB7199b77E23DB6E890353E22632Ba630f";
const PROBE: &str = "0x8484a00afaed93b7c0c980c99adb5715a3b6235f";

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let network = support::network(&args)?;
    let client = Client::reader(Native::new(), network);
    let parent = Client::parent(Native::new(), network, ());

    let hyperevm_token = support::address(&args, "token", USDC_ON_HYPEREVM.parse()?)?;
    let representation = parent.read(&token::elysium_token(network, hyperevm_token)).await?;
    let gateway = parent.read(&token::gateway(network, hyperevm_token)).await?;
    println!("HyperEVM token {hyperevm_token} on {network}");
    println!("  on Elysium   {representation}");
    println!("  approve to   {gateway} on HyperEVM, then to_elysium; back with to_hyperevm on Elysium");

    let from = support::key().map_or(Address::ZERO, |key| key.address());
    let calldata = parent.read(&token::outbound_calldata(gateway, hyperevm_token, from, from, U256::ONE)).await?;
    let fees = token::TokenFees::quote(calldata.len(), parent.gas_price().await?, client.gas_price().await?);
    let value = fees.value().ok_or("fees past 256 bits")?;
    println!(
        "  one unit     {} HYPE: {} gas at {} wei, submission {} wei ({} bytes)",
        hype(value)?,
        fees.max_gas,
        fees.gas_price_bid,
        fees.max_submission_cost,
        calldata.len()
    );

    let default = if network.is_mainnet() { PROBE.parse()? } else { Address::ZERO };
    let elysium_token = support::address(&args, "elysium-token", default)?;
    if elysium_token == Address::ZERO {
        println!("\nrun with --elysium-token 0x.. for an Elysium token's wallet and mirror");
        return Ok(());
    }
    let symbol = client.read(&erc20::symbol(elysium_token)).await?;
    let wallet = client.read(&mirror::wallet_for(network, elysium_token)).await?;
    let mirrored = client.read(&mirror::mirror_of(network, elysium_token)).await?;
    println!("\nElysium token {elysium_token} ({symbol})");
    match wallet == Address::ZERO {
        true => println!("  not paired: create_wallet on Elysium and create_and_register_mirror on HyperEVM"),
        false => {
            let locked = client.read(&erc20::balance(elysium_token, wallet)).await?;
            let minted = parent.read(&erc20::total_supply(mirrored)).await?;
            println!("  wallet       {wallet} on Elysium, holding {locked}");
            println!("  mirror       {mirrored} on HyperEVM, {minted} minted");
            println!("  approve to   the wallet, then to_hyperevm naming the mirror; back with to_elysium");
        }
    }
    Ok(())
}
