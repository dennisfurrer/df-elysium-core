use std::cell::{Cell, RefCell};
use std::future::ready;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use crate::client::rpc::RpcError;
use df_hyperliquid_core::client::evm::rpc::NodeError;

use super::*;

fn node(code: i64) -> MarketError {
    let error = NodeError { code, message: "Rate Limit Exceeded".to_owned(), data: None };
    MarketError::Read(ReadError::Rpc(RpcError::Node { method: "eth_call", error }))
}

fn wire(error: TransportError) -> MarketError {
    MarketError::Read(ReadError::Rpc(RpcError::Transport(error)))
}

/// Everything here is ready at once, so one poll finishes it.
fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("not ready"),
    }
}

#[test]
fn waits_grow_to_a_limit_and_end() {
    let backoff = Backoff { retries: 4, first_ms: 500, most_ms: 1_500 };
    let waits: Vec<_> = (0..5).map(|tried| backoff.wait_ms(tried, &node(-32_017))).collect();
    assert_eq!(waits, [Some(500), Some(1_000), Some(1_500), Some(1_500), None]);
    assert_eq!(Backoff { retries: 100, ..backoff }.wait_ms(90, &node(-32_005)), Some(1_500), "no overflow");
}

#[test]
fn a_node_that_says_when_is_obeyed() {
    let after = |ms| wire(TransportError::RateLimited { retry_after_ms: ms });
    let backoff = Backoff::default();
    assert_eq!(backoff.wait_ms(0, &after(Some(3_000))), Some(3_000));
    assert_eq!(backoff.wait_ms(0, &after(None)), Some(500));
    assert_eq!(backoff.wait_ms(0, &after(Some(60_000))), None, "longer than this may wait");
}

#[test]
fn only_what_can_pass_is_tried_again() {
    let backoff = Backoff::default();
    let status = |status| wire(TransportError::Status { status, body: String::new() });
    assert!(backoff.wait_ms(0, &status(503)).is_some());
    assert!(backoff.wait_ms(0, &wire(TransportError::Unreachable("reset".to_owned()))).is_some());
    for error in [status(400), node(3), node(-32_000), MarketError::NoSource, MarketError::Empty] {
        assert_eq!(backoff.wait_ms(0, &error), None, "{error}");
    }
}

#[test]
fn it_sleeps_between_tries_and_gives_the_last_error() {
    let (slept, tries) = (RefCell::new(Vec::new()), Cell::new(0));
    let run = |good_at: u32| {
        slept.borrow_mut().clear();
        tries.set(0);
        now(retrying(
            Backoff::default(),
            |ms| {
                slept.borrow_mut().push(ms);
                ready(())
            },
            || {
                tries.set(tries.get() + 1);
                ready(if tries.get() == good_at { Ok(7) } else { Err(node(-32_017)) })
            },
        ))
    };
    assert_eq!(run(3), Ok(7));
    assert_eq!(*slept.borrow(), [500, 1_000]);
    assert_eq!(run(9), Err(node(-32_017)));
    assert_eq!((tries.get(), slept.borrow().len()), (4, 3), "the first and three more");
}
