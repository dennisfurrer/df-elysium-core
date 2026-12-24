//! The options of a mined order that asked for a verdict, and what they set aside.

use super::*;

#[test]
fn the_reserve_covers_every_report() {
    let options = Options {
        max_verdict_fee: U256::from(200u64),
        max_fill_fee: U256::from(100u64),
        max_fills: 3,
        ..Options::default()
    };
    assert_eq!(options.reserve(0), Some(U256::from(500u64)), "the example of Kinetiq's docs");
    let more = Options { max_fills: 0, add_fills: 3, ..options };
    assert_eq!(more.reserve(2), Some(U256::from(800u64)), "three more for each of two orders");
    assert_eq!(Options::default().reserve(39), Some(U256::ZERO));
    let huge = Options { max_fill_fee: U256::from_be_bytes([0xff; 32]), ..options };
    assert_eq!(huge.reserve(0), None);
}

#[test]
fn the_default_asks_for_nothing() {
    let words = Options::default().args();
    assert!(words.iter().all(|word| match word {
        Arg::Uint(value) => value.is_zero(),
        Arg::Word(value) => *value == B256::default(),
        Arg::Bool(value) => !value,
        _ => false,
    }));
}
