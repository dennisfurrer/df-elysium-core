//! A result computed off-chain (a hedge check, a quote) tied to the HyperCore data it relied on,
//! and refused when that data is not fresh: off-chain with the SDK, and on-chain with
//! `support/El1Freshness.sol`, deployed on Elysium testnet and verified on Conduit's Sourcify.
//!
//! `cargo run -p df-elysium-core --example el1read_record -- [--max-age-ms 1000]
//! [--result "hedge check 42"] [--contract 0x..] [--deploy] [--send]`
//!
//! Without `--send` it only reads, and needs no key. `--send` records the result on-chain from
//! `ELYSIUM_TEST_KEY`; `--deploy --send` first deploys a contract of the key's own.

#[path = "support/mod.rs"]
mod support;

use df_elysium_core::client::native::Native;
use df_elysium_core::client::{Arg, BlockTag, Call, Client, Method, Read, RpcError, SendError, create_address};
use df_elysium_core::el1read::{self, Record, State, Status};
use df_elysium_core::utils::{hex, keccak256};
use df_elysium_core::{Address, B256, Network, U256, deploy};
use df_hyperliquid_core::client::evm::abi::{AbiError, Token};

/// `El1Freshness`'s init code, compiled from `support/El1Freshness.sol` with solc 0.8.30
/// (optimizer on, 200 runs, cancun).
const EL1_FRESHNESS: &str = include_str!("support/El1Freshness.hex");

/// `El1Freshness` on Elysium testnet, verified exact on Conduit's Sourcify.
const DEPLOYED: &str = "0xa2bcd50b4345f140f14cb77c05914297df3c9b39";

const FRESHNESS: Method =
    Method::new("freshness(uint256)", "bool fresh, uint256 height, uint256 timeMs, uint256 ageMs");
const RECORD: Method = Method::new("record(bytes32,uint256)", "");
const LATEST: Method = Method::new(
    "latest(address)",
    "bytes32 result, uint64 elysiumBlock, uint64 hyperCoreHeight, uint64 hyperCoreTimeMs, uint32 ageMs",
);

#[tokio::main]
async fn main() -> support::Result<()> {
    let args = support::Args::read();
    let max_age_ms: u64 = args.parsed("max-age-ms", 1_000)?;
    let text = args.value("result").unwrap_or("hedge check example").to_owned();
    let result = B256(keccak256(text.as_bytes()));
    let send = args.flag("send");
    let reader = Client::reader(Native::new(), Network::Testnet);

    println!("A result tied to the HyperCore data it relied on (Elysium testnet)");
    println!();
    println!("The rule: read status() at the same Elysium block as the data the result uses, and");
    println!("only rely on the result if the state is Fresh, not halted, and the data is at most");
    println!("{max_age_ms} ms old. Keep the Elysium block, HyperCore block and age with the result so a");
    println!("user can see how fresh it is.");

    // 1. Off-chain: pin one block and read status() at it, not at "latest" a second time.
    println!();
    println!("1. Off-chain, with the SDK");
    let block = reader.block_number().await?;
    let status = el1read::status().on(reader.rpc(), BlockTag::Number(block)).await?;
    let verdict = check(&status, max_age_ms);
    println!("  pinned to Elysium block {block}");
    println!(
        "  record: {{ \"result\": \"{text}\", \"elysiumBlock\": {block}, \"hyperCoreBlock\": {}, \"hyperCoreTimeMs\": {}, \"ageMs\": {}, \"state\": \"{:?}\", \"usable\": {} }}",
        status.height,
        status.time_ms,
        status.age_ms,
        status.state,
        verdict.is_ok()
    );
    match &verdict {
        Ok(()) => println!("  usable: the data is current and {} ms old", status.age_ms),
        Err(why) => println!("  NOT usable: {why}; show the result as stale or compute it again"),
    }

    // 2. On-chain, as a view: the same check inside a contract, at the same block.
    let contract: Address = support::address(&args, "contract", DEPLOYED.parse()?)?;
    println!();
    println!("2. On-chain, El1Freshness.freshness({max_age_ms}) at {contract}");
    println!("  Expected: the same HyperCore block and age as step 1, because it reads the same block.");
    let (fresh, height, time_ms, age_ms) =
        freshness(contract, max_age_ms).on(reader.rpc(), BlockTag::Number(block)).await?;
    println!("  fresh {fresh}, HyperCore block {height} at {time_ms} ms, {age_ms} ms old");
    let same = (height, time_ms, age_ms) == (status.height, status.time_ms, status.age_ms);
    println!("  same as step 1: {same}");

    if !send {
        println!();
        println!("3. On-chain, recording the result: run with --send (and ELYSIUM_TEST_KEY) to send");
        println!("  El1Freshness.record(result, {max_age_ms}). It reverts with NotFresh(state, halted, ageMs)");
        println!("  when the data is not usable, so a stale result is never stored. Its gas estimate runs in");
        println!("  a block not yet made, where the data can look up to about 2 s old: the example asks");
        println!("  again when that estimate reverts.");
        return Ok(());
    }

    let client = support::signer()?;
    let me = client.address();
    let contract = match args.flag("deploy") {
        true => {
            let at = create_address(me, client.nonce(me).await?);
            let receipt =
                client.send_sync(deploy::create(&hex::decode(EL1_FRESHNESS.trim())?, &[]), Some(10_000)).await?;
            println!();
            println!("deployed El1Freshness at {at}: {}", client.network().tx_url(receipt.transaction_hash));
            receipt.contract_address.ok_or("the creation made no contract")?
        }
        false => contract,
    };

    println!();
    println!("3. On-chain, El1Freshness.record(keccak256(\"{text}\"), {max_age_ms}) from {me}");
    let call = Call {
        to: Some(contract),
        value: U256::ZERO,
        data: RECORD.calldata(&[Arg::Word(result), Arg::Uint(U256::from(max_age_ms))]),
    };
    // The gas estimate runs record() in a simulated next block that has no stamp yet, so
    // status() there keeps the last stamp and its age grows with the clock: 200 ms to about 2 s,
    // where the block the transaction lands in reads about 250 ms. A tight limit can revert the
    // estimate; ask again a moment later, a few times.
    let mut tries = 0;
    let receipt = loop {
        match client.send_sync(call.clone(), Some(10_000)).await {
            Ok(receipt) => break receipt,
            Err(error) => match not_fresh(&error) {
                Some(age) if tries < 5 => {
                    tries += 1;
                    println!("  the gas estimate saw the data {age} ms old in a block not yet made; asking again");
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                }
                Some(age) => return Err(format!("the data stayed {age} ms old: not usable now").into()),
                None => return Err(error.into()),
            },
        }
    };
    println!("  {}", client.network().tx_url(receipt.transaction_hash));
    if !receipt.succeeded() {
        println!("  reverted: the data was not usable in that block, so nothing was stored");
        return Ok(());
    }
    let at = receipt.block_number.ok_or("no block in the receipt")?;
    let stored = latest(contract, me).on(client.rpc(), BlockTag::Number(at)).await?;
    println!(
        "  stored: Elysium block {}, HyperCore block {}, at {} ms, {} ms old",
        stored.0, stored.1, stored.2, stored.3
    );
    println!("  Expected: the HyperCore block in the stamp of Elysium block {at}.");
    let block = client.block(BlockTag::Number(at), true).await?.ok_or("no such block")?;
    match el1read::header(&block).map(|header| header.record) {
        Some(Record::Stamp(stamp)) => {
            println!("  stamp of block {at}: HyperCore block {}, same: {}", stamp.height, stamp.height == stored.1)
        }
        other => println!("  block {at} carries no stamp ({other:?}): status() kept the previous one"),
    }
    Ok(())
}

/// The check the contract makes: state Fresh, not halted, data at most `max_age_ms` old.
fn check(status: &Status, max_age_ms: u64) -> Result<(), String> {
    match status.state {
        State::Fresh if !status.halted && status.age_ms <= max_age_ms => Ok(()),
        State::Fresh if status.halted => Err("halted".to_owned()),
        State::Fresh => Err(format!("{} ms old, over {max_age_ms}", status.age_ms)),
        other => Err(format!("state {other:?}")),
    }
}

fn freshness(contract: Address, max_age_ms: u64) -> Read<(bool, u64, u64, u64)> {
    Read::new(contract, &FRESHNESS, &[Arg::Uint(U256::from(max_age_ms))], |answer| {
        match FRESHNESS.answer(answer)?.as_slice() {
            [fresh, height, time, age] => Ok((
                fresh.as_bool().ok_or_else(|| bad("fresh"))?,
                height.as_u64().ok_or_else(|| bad("height"))?,
                time.as_u64().ok_or_else(|| bad("timeMs"))?,
                age.as_u64().ok_or_else(|| bad("ageMs"))?,
            )),
            _ => Err(bad("freshness")),
        }
    })
}

/// `(elysiumBlock, hyperCoreHeight, hyperCoreTimeMs, ageMs)` of what `by` recorded last.
fn latest(contract: Address, by: Address) -> Read<(u64, u64, u64, u64)> {
    Read::new(contract, &LATEST, &[Arg::Address(by)], |answer| {
        let tokens = LATEST.answer(answer)?;
        let field = |at: usize, name: &str| tokens.get(at).and_then(Token::as_u64).ok_or_else(|| bad(name));
        Ok((field(1, "elysiumBlock")?, field(2, "hyperCoreHeight")?, field(3, "hyperCoreTimeMs")?, field(4, "ageMs")?))
    })
}

/// The age in `NotFresh(state, halted, ageMs)`, if `error` is that revert.
fn not_fresh(error: &SendError) -> Option<u64> {
    let SendError::Rpc(RpcError::Node { error, .. }) = error else { return None };
    let data = hex::decode(error.data.as_deref()?).ok()?;
    let selector = &keccak256(b"NotFresh(uint256,uint256,uint256)")[..4];
    match data.get(..4) == Some(selector) && data.len() == 100 {
        true => U256::from_be_slice(&data[68..100])?.to_u64(),
        false => None,
    }
}

fn bad(name: &str) -> AbiError {
    AbiError::Type(format!("El1Freshness: {name}"))
}
