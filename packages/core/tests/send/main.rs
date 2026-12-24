//! Real transactions on Elysium testnet, run by hand with `just send`: from the key in
//! `ELYSIUM_TEST_KEY` (testnet only), each with no value and a few tens of thousands of gas. A
//! self transfer answered with its receipt, two sends back to back on the kept nonce, a contract
//! created both ways, its code found where the crate says it lands, EL1Read reads made on-chain, and
//! an EL1Write intent with its signed answer. A test without the key, or with nothing to pay gas, says
//! so and does nothing.

// A test crate: clippy's allowance for tests covers `#[test]` functions only, not their helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use df_elysium_core::account::LocalKey;
use df_elysium_core::client::Call;
use df_elysium_core::client::native::Native;
use df_elysium_core::client::{BlockTag, LogFilter, Receipt, create_address};
use df_elysium_core::el1read;
use df_elysium_core::el1write::{self, Action, Answer, Lane, Link, Options, Verdict, agent};
use df_elysium_core::utils::keccak256;
use df_elysium_core::{Address, B256, Client, Network, U256, deploy, transfer};

/// Copies one byte of code, `STOP`: the smallest contract there is.
const INIT_CODE: [u8; 12] = [0x60, 0x01, 0x80, 0x60, 0x0b, 0x60, 0x00, 0x39, 0x60, 0x00, 0xf3, 0x00];

/// A sender on testnet, or why there is none.
async fn sender() -> Option<Client<Native, LocalKey>> {
    let Ok(secret) = std::env::var("ELYSIUM_TEST_KEY") else {
        println!("ELYSIUM_TEST_KEY is not set: nothing sent");
        return None;
    };
    let client = Client::new(Native::new(), Network::Testnet, LocalKey::from_hex(&secret).unwrap());
    let held = client.balance(client.address()).await.unwrap();
    if held.is_zero() {
        println!("{} holds no HYPE on Elysium testnet: nothing sent", client.address());
        return None;
    }
    Some(client)
}

/// The receipt of `hash`, once it is in a block: a second or two at most.
async fn landed(client: &Client<Native, LocalKey>, hash: B256) -> Receipt {
    for _ in 0..50 {
        if let Some(receipt) = client.receipt(hash).await.unwrap() {
            return receipt;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("{hash} did not land in ten seconds");
}

#[tokio::test]
#[ignore = "sends"]
async fn a_self_transfer_answers_its_receipt_and_costs_what_it_says() {
    let Some(client) = sender().await else { return };
    let me = client.address();
    let before = client.balance(me).await.unwrap();
    let receipt = client.send_sync(transfer::hype_wei(me, U256::ZERO), Some(5_000)).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    assert!(receipt.gas_used > 21_000 && receipt.gas_used_for_l1 > 0, "HyperEVM's data is paid for: {receipt:?}");
    let fee = receipt.fee().unwrap();
    let after = client.balance(me).await.unwrap();
    assert_eq!(before.checked_sub(after), Some(fee), "the balance falls by the receipt's fee, exactly");
    println!(
        "{}: {} gas, {} of it HyperEVM's data",
        Network::Testnet.tx_url(receipt.transaction_hash),
        receipt.gas_used,
        receipt.gas_used_for_l1
    );
}

#[tokio::test]
#[ignore = "sends"]
async fn two_sends_back_to_back_take_consecutive_nonces_from_the_kept_one() {
    let Some(client) = sender().await else { return };
    let me = client.address();
    let first = client.prepare(transfer::hype_wei(me, U256::ZERO)).await.unwrap();
    let first_hash = client.send_prepared(&first).await.unwrap();
    let second = client.prepare(transfer::hype_wei(me, U256::ZERO)).await.unwrap();
    assert_eq!(second.nonce, first.nonce + 1, "kept, not read again");
    let second_hash = client.send_prepared(&second).await.unwrap();
    let (first, second) = (landed(&client, first_hash).await, landed(&client, second_hash).await);
    assert!(first.succeeded() && second.succeeded());
    assert!(first.block_number <= second.block_number, "in order");
    assert_eq!(client.nonce(me).await.unwrap(), client.nonces().kept().unwrap(), "the node agrees with the kept nonce");
}

#[tokio::test]
#[ignore = "sends"]
async fn a_contract_created_either_way_is_where_the_crate_says() {
    let Some(client) = sender().await else { return };
    let me = client.address();

    let creation = client.prepare(deploy::create(&INIT_CODE, &[])).await.unwrap();
    let receipt = client.send_prepared_sync(&creation, None).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    let at = create_address(me, creation.nonce);
    assert_eq!(receipt.contract_address, Some(at));
    assert_eq!(client.code(at).await.unwrap(), [0x00], "STOP, deployed");

    // A salt of its own each run: CREATE2 lands once per salt.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let salt = B256(keccak256(&[me.bytes().as_slice(), &now.to_be_bytes()].concat()));
    let receipt = client.send_sync(deploy::create2(salt, &INIT_CODE), None).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    let at = deploy::create2_address(deploy::CREATE2_DEPLOYER, salt, deploy::init_code_hash(&INIT_CODE));
    assert_eq!(client.code(at).await.unwrap(), [0x00], "at the CREATE2 address, whoever sent it");
    println!("{}", Network::Testnet.address_url(at));
}

/// Init code that makes one read and deploys its answer as the contract's code.
fn reading(call: &df_elysium_core::client::CallRequest) -> Call {
    let mut code = Vec::new();
    for (at, word) in (0u8..).step_by(32).zip(call.data.chunks(32)) {
        code.push(0x7f); // PUSH32 the argument
        code.extend_from_slice(word);
        code.extend_from_slice(&[0x60, at, 0x52]); // MSTORE it
    }
    let size = u8::try_from(call.data.len()).unwrap();
    let at = call.to.unwrap();
    let to = at.bytes();
    code.extend_from_slice(&[0x60, 0, 0x60, 0, 0x60, size, 0x60, 0, 0x61, to[18], to[19], 0x5a, 0xfa]); // STATICCALL
    code.push(0x50); // POP
    code.extend_from_slice(&[0x3d, 0x60, 0, 0x60, 0, 0x3e, 0x3d, 0x60, 0, 0xf3]); // RETURN the answer
    Call { to: None, value: U256::ZERO, data: code }
}

#[tokio::test]
#[ignore = "sends"]
async fn a_contract_reads_hypercore_in_a_transaction() {
    let Some(client) = sender().await else { return };
    let mark = el1read::mark_px(3);
    let list = el1read::access_list([&mark.call]).unwrap();
    let tx = client.prepare_with(reading(&mark.call), list).await.unwrap();
    let receipt = client.send_prepared_sync(&tx, Some(5_000)).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    let price = mark.decode(&client.code(receipt.contract_address.unwrap()).await.unwrap()).unwrap();
    assert!(price > 0);
    println!("mark price {price} read in {}", Network::Testnet.tx_url(receipt.transaction_hash));

    let margin = el1read::account_margin_summary(0, "0xfc1e58db628f96f05938a0982577d445c4a301d2".parse().unwrap());
    let tx = client.prepare_reading(reading(&margin.call)).await.unwrap();
    assert_eq!(tx.access_list, el1read::access_list([&margin.call]).unwrap());
    let receipt = client.send_prepared_sync(&tx, Some(5_000)).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    let onchain = margin.decode(&client.code(receipt.contract_address.unwrap()).await.unwrap()).unwrap();
    assert!(onchain.account_value > 0, "{onchain:?}");
    println!("{onchain:?} read in {}", Network::Testnet.tx_url(receipt.transaction_hash));
}

/// Links the test key's own address if it has no link yet.
async fn linked(client: &Client<Native, LocalKey>) -> Link {
    let me = client.address();
    if let Some(link) = client.read(&el1write::link_of(me)).await.unwrap() {
        return link;
    }
    let link = Link { epoch: 0, highest_r: 0, core_account: me };
    let receipt = client.send_sync(el1write::set_link(&link), Some(5_000)).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    assert_eq!(el1write::LINK_SET.decode(&receipt.logs[0]).unwrap()[2].as_u256(), Some(link.to_word()));
    link
}

/// A cancel of an order that does not exist: nothing can come of it on HyperCore.
fn harmless() -> Vec<u8> {
    Action::CancelByCloid { asset: 3, cloid: 7 }.payload().unwrap()
}

#[tokio::test]
#[ignore = "sends"]
async fn a_wallet_s_own_intent_is_logged_as_it_was_sent() {
    let Some(client) = sender().await else { return };
    let link = linked(&client).await;
    let call = el1write::emit_intent_with_confirmations(Lane::Canonical, &harmless(), 2);
    let receipt = client.send_sync(call, Some(5_000)).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    let intents = el1write::intents(&receipt.logs);
    assert_eq!(intents.len(), 1);
    let intent = &intents[0];
    assert_eq!((intent.lane, intent.account), (Some(Lane::Canonical), client.address()));
    assert_eq!((intent.link, intent.confirmations, intent.blocking), (Some(link), 2, false));
    assert_eq!((intent.origin, intent.tx_hash), (client.address(), receipt.transaction_hash));
    assert_eq!(intent.payload, harmless());
    println!("{}: {} gas", Network::Testnet.tx_url(receipt.transaction_hash), receipt.gas_used);
}

/// Init code that makes `calls` and deploys a contract that takes any call and does nothing.
fn creating(calls: &[Call]) -> Call {
    /// What each call's code takes, and what ends it all.
    const STEP: usize = 75;
    const END: usize = 14;
    let word = |value: usize| u16::try_from(value).unwrap().to_be_bytes();
    let (mut code, mut tail) = (Vec::new(), Vec::new());
    let (fail, data) = (calls.len() * STEP + END - 5, calls.len() * STEP + END);
    for call in calls {
        let size = word(call.data.len());
        code.push(0x61); // PUSH2 the data's length
        code.extend_from_slice(&size);
        code.push(0x61); // PUSH2 where it is in the code
        code.extend_from_slice(&word(data + tail.len()));
        code.extend_from_slice(&[0x5f, 0x39, 0x5f, 0x5f, 0x61]); // PUSH0, CODECOPY, no answer kept, PUSH2 length
        code.extend_from_slice(&size);
        code.extend_from_slice(&[0x5f, 0x7f]); // PUSH0, PUSH32 the value
        code.extend_from_slice(&call.value.to_be_bytes());
        code.push(0x73); // PUSH20 the contract
        code.extend_from_slice(call.to.unwrap().bytes());
        code.extend_from_slice(&[0x5a, 0xf1, 0x15, 0x61]); // GAS, CALL, ISZERO, PUSH2 where failing goes
        code.extend_from_slice(&word(fail));
        code.push(0x57); // JUMPI
        tail.extend_from_slice(&call.data);
    }
    code.extend_from_slice(&[0x60, 1, 0x5f, 0x5f, 0x53, 0x5f, 0xf3, 0x00, 0x00]); // RETURN one byte, STOP
    code.extend_from_slice(&[0x5b, 0x5f, 0x5f, 0xfd, 0x00]); // JUMPDEST, REVERT
    assert_eq!(code.len(), data);
    code.extend(tail);
    let value = calls.iter().fold(U256::ZERO, |sum, call| sum.saturating_add(call.value));
    Call { to: None, value, data: code }
}

/// The answer to `intent`, from the transactions that delivered callbacks since `block`.
async fn answered(client: &Client<Native, LocalKey>, intent: B256, block: u64) -> Option<Answer> {
    let delivered = LogFilter {
        address: vec![el1write::VERDICT_DISPATCHER],
        from_block: Some(BlockTag::Number(block)),
        ..LogFilter::default()
    };
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        for log in client.logs(&delivered).await.unwrap() {
            let sent = client.transaction(log.transaction_hash.unwrap()).await.unwrap().unwrap();
            if let Some(answer) = el1write::dispatched(&sent.input).into_iter().find(|answer| answer.intent == intent) {
                return Some(answer);
            }
        }
    }
    None
}

/// The account is an address nobody has, so it approved nothing. The answer comes all the same, and
/// who signed it is the agent this crate works out for that contract and that account.
#[tokio::test]
#[ignore = "sends"]
async fn an_unapproved_agent_still_signs_the_answer() {
    let Some(client) = sender().await else { return };
    let me = client.address();
    let nobody = |seed: u8| Address::from_bytes(keccak256(&[seed])[..20].try_into().unwrap());
    let account = (0u8..=255).map(nobody).find(|one| agent::parent_key(agent::shard(*one)).is_some()).unwrap();
    let lane = Lane::Canonical;
    let price = client.read(&el1write::min_callback_gas_price()).await.unwrap().to_u64().unwrap() * 2;
    let cost = client.read(&el1write::callback_cost(&harmless(), 100_000, price)).await.unwrap();

    let nonce = client.nonce(me).await.unwrap();
    let emitter = create_address(me, nonce);
    let options = Options {
        callback_to: Some(emitter),
        callback_gas_limit: 100_000,
        callback_gas_price: price,
        max_verdict_fee: cost.checked_add(cost).unwrap(),
        ..Options::default()
    };
    let calls = [
        el1write::set_link(&Link { epoch: 0, highest_r: 5, core_account: account }),
        el1write::emit_intent_with_options(lane, &harmless(), &options, options.reserve(0).unwrap()),
    ];
    let receipt = client.send_sync(creating(&calls), Some(5_000)).await.unwrap();
    assert!(receipt.succeeded(), "{receipt:?}");
    assert_eq!(receipt.contract_address, Some(emitter));
    let intents = el1write::intents(&receipt.logs);
    assert_eq!((intents.len(), intents[0].account), (1, emitter));
    println!("{}: {} gas", Network::Testnet.tx_url(receipt.transaction_hash), receipt.gas_used);

    let answer = answered(&client, intents[0].id, receipt.block_number.unwrap()).await.expect("no answer in 30 s");
    let signer = answer.signer(Network::Testnet.chain_id()).unwrap();
    println!("{:?} for {} trading for {account}, signed by {signer}", answer.status, answer.receiver);
    assert_eq!((answer.receiver, answer.status, answer.filled_sz), (emitter, Verdict::NotSubmitted, 0));
    assert_eq!(Some(signer), agent::agent(emitter, account, 5));
}
