//! Batches of prices through the client: how many requests go out, and what a rate limit does.

use std::cell::RefCell;
use std::future::ready;

use df_elysium_core::client::TransportError;
use df_elysium_core::client::rpc::RpcError;
use df_elysium_core::client::{Client, ReadError};
use df_elysium_core::market::{Backoff, Batch, Consistency, Feed, MarketError, PerpIndex, Policy, Skew, retrying};
use df_elysium_core::utils::hex;
use df_elysium_core::{Network, U256};

use crate::support::node::{Chain, Node};

const HEIGHT: u64 = 832_915_296;
const TIME: u64 = 1_798_551_899_454;
const LIMITED: &str = r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32017,"message":"Rate Limit Exceeded."}}"#;

fn words(values: &[u64]) -> Vec<u8> {
    values.iter().flat_map(|value| U256::from_u64(*value).to_be_bytes()).collect()
}

fn json(data: &[u8]) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":1,"result":"0x{}"}}"#, hex::encode(data))
}

fn health(height: u64) -> Vec<u8> {
    words(&[0, 0, 0, height, TIME, 0, 246, 0])
}

/// What the gathering code returns for these answers.
fn gathered(answers: &[Vec<u8>]) -> String {
    let mut all = Vec::new();
    for answer in answers {
        let mut head = [0u8; 32];
        head[15] = 1;
        head[28..].copy_from_slice(&u32::try_from(answer.len()).unwrap().to_be_bytes());
        all.extend_from_slice(&head);
        all.extend_from_slice(answer);
    }
    json(&all)
}

/// One request's answer: the state, the block and its time, then `count` prices, at a height or live.
fn part(count: u64, block: u64, pinned: bool) -> String {
    let mut answers = vec![health(HEIGHT + block), words(&[block]), words(&[TIME + 246])];
    let price = |index| if pinned { words(&[32, 32, 1_000 + index]) } else { words(&[1_000 + index]) };
    answers.extend((0..count).map(price));
    gathered(&answers)
}

fn marks(count: u32) -> impl Iterator<Item = Feed> {
    (0..count).map(|index| Feed::Mark(PerpIndex::new(0, index).unwrap()))
}

fn client(answers: &[&str]) -> Client<Node> {
    Client::reader(Node::testnet().answers(Chain::Elysium, "eth_call", answers), Network::Testnet)
}

#[tokio::test]
async fn forty_prices_take_one_request_live_and_four_at_a_height() {
    let live = client(&[&part(40, 1, false)]);
    let view = live.market(&Batch::new(Consistency::Live).feeds(marks(40))).await.unwrap();
    assert_eq!((view.requests(), live.http().sent().len(), view.quotes().count()), (1, 1, 40));
    assert!(!view.guarantees().same_source);

    let (first, last) = (part(16, 1, true), part(8, 3, true));
    let pinned = client(&[&json(&health(HEIGHT)), &first, &first, &last]);
    let view = pinned.market(&Batch::new(Consistency::SameSource).feeds(marks(40))).await.unwrap();
    assert_eq!((view.requests(), pinned.http().sent().len(), view.quotes().count()), (4, 4, 40));
    let sure = view.guarantees();
    assert_eq!((sure.same_call, sure.same_elysium_block, sure.same_source), (false, false, true));
    assert_eq!(view.strict(&Policy::new(2_000).pinned(), &Skew::SAME_SOURCE, view.now()).unwrap().len(), 40);

    // The next read can use the height that came with this one.
    let next = client(&[&part(1, 1, true)]);
    let batch = Batch::new(Consistency::At(view.newest.unwrap())).feeds(marks(1));
    assert_eq!(next.market(&batch).await.unwrap().requests(), 1);
}

#[tokio::test]
async fn a_rate_limit_is_waited_out_and_nothing_else_is() {
    let batch = Batch::new(Consistency::Live).feeds(marks(2));
    let limited = client(&[LIMITED, LIMITED, &part(2, 1, false)]);
    assert!(limited.market(&batch).await.is_err(), "on its own it does not try again");
    let slept = RefCell::new(Vec::new());
    let sleep = |ms| {
        slept.borrow_mut().push(ms);
        ready(())
    };
    let view = retrying(Backoff::default(), sleep, || limited.market(&batch)).await.unwrap();
    assert_eq!((view.quotes().count(), slept.borrow().as_slice()), (2, [500].as_slice()));

    let gone = Client::reader(
        Node::testnet().answer(Chain::Elysium, "eth_call", LIMITED).retry_after(Chain::Elysium, 60),
        Network::Testnet,
    );
    let error = retrying(Backoff::default(), sleep, || gone.market(&batch)).await.unwrap_err();
    assert_eq!(
        error,
        MarketError::Read(ReadError::Rpc(RpcError::Transport(TransportError::RateLimited {
            retry_after_ms: Some(60_000)
        })))
    );
    assert_eq!(gone.http().sent().len(), 1, "a minute is longer than it waits");
}

#[tokio::test]
async fn nothing_pinned_and_nothing_asked_are_errors() {
    let none = client(&[&json(&words(&[0; 8]))]);
    let ask = Batch::new(Consistency::SameSource).feeds(marks(1));
    assert_eq!(none.market(&ask).await, Err(MarketError::NoSource));
    assert_eq!(none.market(&Batch::new(Consistency::Live)).await, Err(MarketError::Empty));
    assert_eq!(none.http().sent().len(), 1);
}
