//! An order on HyperCore testnet, sent from Elysium testnet through EL1Write: `cargo run -p
//! df-elysium-core --example el1write -- [--perp 3] [--usd 12] [--below 10] [--emitter 0x..]
//! [--core-account 0x..] [--r 0] [--send]`.
//!
//! Without `--send` it only reads and simulates: the emitter's link, the agent its HyperCore account
//! has to approve, and what the lane answers to a buy of `--usd` dollars `--below` percent under the
//! mark price. `--emitter` is any linked account, someone else's by default.
//!
//! With `--send` the emitter is the test key's own address. It is linked to `--core-account` (its own
//! address by default) if it has no link yet, and the order is sent and read back. HyperCore takes it
//! only when that account exists there, has margin and has approved the agent this prints.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::client::{Call, CallRequest, Client, Read};
use df_elysium_core::el1read;
use df_elysium_core::el1write::{self, Action, Lane, Link, Order, Tif, agent};
use df_elysium_core::utils::hex;
use df_elysium_core::{Address, B256, Dec, Network};

/// A contract linked on testnet since 2026-12-24, not ours.
const LINKED: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let send = args.flag("send");
    let reader = Client::reader(Native::new(), Network::Testnet);
    let lane = Lane::Canonical;
    let emitter = match send {
        true => support::signer()?.address(),
        false => support::address(&args, "emitter", LINKED.parse()?)?,
    };

    let submitter = reader.read(&el1write::submitter_in_force(lane, emitter)).await?;
    println!("lane      {}  submitter {submitter}", lane.address());
    println!("emitter   {emitter}");
    let linked = reader.read(&el1write::link_of(emitter)).await?;
    let link = match linked {
        Some(link) => link,
        None => Link {
            epoch: 0,
            highest_r: args.parsed("r", 0)?,
            core_account: support::address(&args, "core-account", emitter)?,
        },
    };
    let state = if linked.is_some() { "linked" } else { "not linked yet" };
    println!("account   {}  {state}, agent number {}", link.core_account, link.highest_r);
    print_agent(emitter, &link);

    let order = order(&reader, &args).await?;
    let payload = Action::Place(order).payload()?;
    println!("\norder     buy {} at {}, asset {}", human(order.sz)?, human(order.limit_px)?, order.asset);
    println!("payload   {}", hex::encode_prefixed(&payload));
    let call = el1write::emit_intent(lane, &payload);
    if linked.is_some() {
        match simulate(&reader, emitter, &call).await {
            Ok(id) => println!("simulated the lane takes it, intent {id}"),
            Err(why) => println!("simulated the lane refuses it: {why}"),
        }
    }
    if !send {
        support::dry();
        return Ok(());
    }

    let client = support::signer()?;
    if linked.is_none() {
        let receipt = client.send_sync(el1write::set_link(&link), Some(10_000)).await?;
        println!("\nlinked    {}", client.network().tx_url(receipt.transaction_hash));
    }
    let receipt = client.send_sync(call, Some(10_000)).await?;
    println!("sent      {}", client.network().tx_url(receipt.transaction_hash));
    let intents = el1write::intents(&receipt.logs);
    let intent = intents.first().ok_or("the lane logged no intent")?;
    println!("intent    {}  client id {:#034x}", intent.id, intent.cloid());

    println!("\nThe lane has it. HyperCore answers later, or not at all if the agent is not approved:");
    for _ in 0..10 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let known = client.read(&el1read::order_by_cloid(link.core_account, order.asset, intent.cloid())).await?;
        println!("  height {}  {:?} {}", known.height, known.order.state, known.order.status);
        if known.order.state != el1read::OrderState::Unknown {
            break;
        }
    }
    Ok(())
}

/// The agent the HyperCore account has to approve before anything it is asked for can happen.
fn print_agent(emitter: Address, link: &Link) {
    let shard = agent::shard(link.core_account);
    match agent::agent(emitter, link.core_account, link.highest_r) {
        Some(address) => println!("agent     {address}  shard {shard}; the account approves it on HyperCore"),
        None => {
            println!("agent     not known: the parent key of shard {shard} is not public. A contract that asks for");
            println!("          a verdict on any intent learns it from the signature (el1write::Answer::signer)");
        }
    }
}

/// A buy of `--usd` dollars, `--below` percent under the mark, on HyperCore's own price steps: five
/// significant digits, and as many decimals as the size leaves of six.
async fn order(client: &Client<Native>, args: &support::Args) -> support::Result<Order> {
    let perp: u32 = args.parsed("perp", 3)?;
    let (usd, below): (u64, u64) = (args.parsed("usd", 12)?, args.parsed("below", 10)?);
    client.read(&el1read::require_live(5_000)).await?;
    let info = client.read(&el1read::perp_asset_info(perp)).await?;
    let mark = client.read(&el1read::mark_px(perp)).await?;
    let under = mark / 100 * 100u64.saturating_sub(below);
    let step = 10u64.pow(under.checked_ilog10().unwrap_or(0).saturating_sub(4));
    let limit = under - under % step;
    if limit == 0 {
        return Err("no price left under the mark".into());
    }
    let decimals = 6u32.checked_sub(u32::from(info.sz_decimals)).ok_or("more than 6 size decimals")?;
    let price = Dec::new(limit.into(), decimals).ok_or("price out of range")?;
    let size =
        Dec::new((usd * 1_000_000).div_ceil(limit).into(), info.sz_decimals.into()).ok_or("size out of range")?;
    let asset = el1read::perp_asset(perp).ok_or("not a perp index")?.id();
    println!("\nmark      {} ({})", el1read::perp_price(mark, info.sz_decimals).ok_or("price")?, info.coin);
    Ok(Order::new(asset, true, price, size, Tif::Gtc)?)
}

/// What the lane would answer `from`: the intent's id, or its refusal.
async fn simulate(client: &Client<Native>, from: Address, call: &Call) -> Result<B256, String> {
    let request = Read::raw(CallRequest::of(Some(from), call), |answer| Ok(answer.to_vec()));
    match client.read(&request).await {
        Ok(answer) => Ok(answer.as_slice().try_into().map(B256).unwrap_or_default()),
        Err(error) => Err(match el1write::lane_error(&error) {
            Some(refusal) => format!("{} {:?}", refusal.name(), refusal.args),
            None => error.to_string(),
        }),
    }
}

/// A price or size times 1e8, as a person reads it.
fn human(raw: u64) -> support::Result<Dec> {
    Ok(Dec::new(raw.into(), el1write::ORDER_DECIMALS).ok_or("out of range")?)
}
