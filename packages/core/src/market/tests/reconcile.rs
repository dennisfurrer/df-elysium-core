use super::*;

const T: u64 = 1_798_551_899_000;

fn book(bid: u64, ask: u64) -> Value {
    Value::Book { bid, ask }
}

/// Five blocks, 50 ms apart; the quote changes at the third.
fn chain() -> Vec<Sample> {
    let quotes = [(100_000, 100_010), (100_000, 100_010), (100_050, 100_060), (100_050, 100_060), (100_050, 100_060)];
    (0u64..)
        .zip(quotes)
        .map(|(at, (bid, ask))| Sample {
            value: book(bid, ask),
            source: Source { height: 10 + at, time_ms: T + 50 * at, epoch: None },
        })
        .collect()
}

fn seen(value: Value, stamp: Stamp) -> Observation {
    Observation { value, stamp, received_ms: T + 400 }
}

#[test]
fn the_same_block_is_compared_with_itself() {
    let report = reconcile(&seen(book(100_050, 100_060), Stamp::BlockTime(T + 100)), &chain(), bps(1));
    assert_eq!((report.status, report.basis), (Status::Equal, Some(Basis::BlockTime)));
    assert_eq!(report.sample.unwrap().source.height, 12);
    assert_eq!((report.behind_chain_ms, report.delivery_ms), (Some(100), Some(300)));
    let by_height = reconcile(&seen(book(100_050, 100_060), Stamp::Height(12)), &chain(), bps(1));
    assert_eq!((by_height.status, by_height.basis), (Status::Equal, Some(Basis::Height)));
    assert_eq!(by_height.delivery_ms, Some(300), "from the chain's time of that block");
}

#[test]
fn a_difference_is_measured_against_the_tolerance() {
    let at = |value, tolerance| reconcile(&seen(value, Stamp::Height(10)), &chain(), tolerance);
    let off = at(book(100_050, 100_010), bps(5));
    assert_eq!((off.status, off.apart_bps), (Status::Close, Some(bps(5))));
    assert_eq!(at(book(100_050, 100_010), bps(4)).status, Status::Diverged);
    let tiny = at(book(100_000, 100_011), Dec::ZERO);
    assert_eq!((tiny.status, tiny.apart_bps), (Status::Diverged, Dec::parse("0.1").ok()), "never shown as none");
    assert_eq!(at(book(100_000, 0), bps(5)).status, Status::NotComparable(Why::EmptySide));
}

#[test]
fn a_block_that_is_not_there_is_not_guessed() {
    let why = |stamp| reconcile(&seen(book(1, 2), stamp), &chain(), bps(1)).status;
    assert_eq!(why(Stamp::BlockTime(T - 1)), Status::NotComparable(Why::TooOld));
    assert_eq!(why(Stamp::BlockTime(T + 201)), Status::NotComparable(Why::NotYet));
    assert_eq!(why(Stamp::BlockTime(T + 101)), Status::NotComparable(Why::NoSuchBlock), "near is not the same");
    let mut twice = chain();
    twice[2].source.time_ms = twice[1].source.time_ms;
    let report = reconcile(&seen(book(1, 2), Stamp::BlockTime(T + 50)), &twice, bps(1));
    assert_eq!(report.status, Status::NotComparable(Why::NoSuchBlock), "two blocks with one time");
    assert_eq!(
        reconcile(&seen(book(1, 2), Stamp::Height(1)), &[], bps(1)).status,
        Status::NotComparable(Why::NoSamples)
    );
    let price = seen(Value::Price(5), Stamp::Height(10));
    assert_eq!(reconcile(&price, &chain(), bps(1)).status, Status::NotComparable(Why::NoSamples));
    let ahead = reconcile(&seen(book(1, 2), Stamp::BlockTime(T + 260)), &chain(), bps(1));
    assert_eq!(ahead.behind_chain_ms, Some(-60));
}

#[test]
fn without_a_stamp_there_is_a_window_and_no_match() {
    let report = reconcile(&seen(book(100_050, 100_060), Stamp::None), &chain(), bps(1));
    assert_eq!((report.status, report.basis), (Status::Seen, Some(Basis::Window)));
    assert_eq!(report.sample.unwrap().source.height, 14, "the newest of equals");
    assert_eq!((report.behind_chain_ms, report.delivery_ms), (None, None), "no source, no lag");
    assert_eq!(reconcile(&seen(book(101_000, 101_010), Stamp::None), &chain(), bps(1)).status, Status::NotSeen);
}

#[test]
fn a_change_the_stream_did_not_send_is_found() {
    let mut watch = Watch::new();
    assert_eq!((watch.silent_ms(5), watch.missed(&chain(), 0)), (None, None));
    assert!(watch.saw(seen(book(100_000, 100_010), Stamp::BlockTime(T))));
    assert_eq!(watch.missed(&chain(), 100).unwrap().source.height, 12);
    assert_eq!(watch.missed(&chain(), 101), None, "it may still be on its way");
    assert_eq!(watch.silent_ms(T + 1_400), Some(1_000));
    assert!(!watch.saw(seen(book(1, 2), Stamp::BlockTime(T - 1))), "an older block");
    assert!(watch.saw(seen(book(100_050, 100_060), Stamp::BlockTime(T + 100))));
    assert_eq!(watch.missed(&chain(), 0), None);
    assert!(watch.saw(seen(book(1, 2), Stamp::None)));
    assert_eq!(watch.missed(&chain(), 0), None, "it does not say its blocks");
}
