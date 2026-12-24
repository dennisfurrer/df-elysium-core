//! HyperCore prices and an account, read from Elysium testnet through EL1Read: `cargo run -p
//! df-elysium-core --example el1read_reads -- [--perp 3] [--user 0x..] [--max-age-ms 2000]`.
//!
//! It checks how old the data is first: when HyperCore data stops arriving, the reads keep answering
//! with the last data and no error.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::Client;
use df_elysium_core::client::native::Native;
use df_elysium_core::el1read;
use df_elysium_core::{Address, Dec, Network};

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let perp: u32 = args.parsed("perp", 3)?;
    let max_age_ms: u64 = args.parsed("max-age-ms", 2_000)?;
    let user: Address = args.value("user").unwrap_or("0xfc1e58db628f96f05938a0982577d445c4a301d2").parse()?;
    let client = Client::reader(Native::new(), Network::Testnet);

    let status = client.read(&el1read::status()).await?;
    println!("HyperCore block {}, {} ms old", status.height, status.age_ms);
    if !status.is_fresh(max_age_ms) {
        return Err(format!("the data is not current: {status:?}").into());
    }

    let info = client.read(&el1read::perp_asset_info(perp)).await?;
    let price = |raw| el1read::perp_price(raw, info.sz_decimals).ok_or("more than 6 size decimals");
    let quote = client.read(&el1read::bbo(perp)).await?;
    println!("{} (perp {perp})", info.coin);
    println!("  mark    {}", price(client.read(&el1read::mark_px(perp)).await?)?);
    println!("  oracle  {}", price(client.read(&el1read::oracle_px(perp)).await?)?);
    println!("  bid     {}", price(quote.bid)?);
    println!("  ask     {}", price(quote.ask)?);

    let margin = client.read(&el1read::account_margin_summary(0, user)).await?;
    let position = client.read(&el1read::position2(user, perp)).await?;
    let usdc = |raw: i128| Dec::new(raw, 6).ok_or("out of range");
    println!("{user}");
    println!("  account value   {} USDC", usdc(margin.account_value.into())?);
    println!("  notional        {} USDC", usdc(margin.ntl_pos.into())?);
    println!("  position size   {} (in units of 10^-{} {})", position.szi, info.sz_decimals, info.coin);

    println!("A transaction that reads the mark price declares it in its access list:");
    for item in el1read::access_list([&el1read::mark_px(perp).call]).unwrap_or_default() {
        println!("  {}  {:?}", item.address, item.storage_keys.iter().map(|key| key.to_hex()).collect::<Vec<_>>());
    }
    Ok(())
}
