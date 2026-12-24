//! `status()` with its published names, against Elysium testnet's own answers.

use crate::test_support::recorded;
use crate::utils::hex;

use super::*;

fn answer(words: [u64; 8]) -> Vec<u8> {
    hex::decode(&words.map(|word| format!("{word:064x}")).concat()).unwrap()
}

#[test]
fn live_data_reads_live() {
    let health = recorded(&health(), "reads", "status");
    assert_eq!((health.status, health.reason, health.since), (Condition::Live, Reason::None, 1_798_104_893));
    assert_eq!((health.core_height, health.core_time_ms), (826_750_177, 1_798_145_286_609));
    assert_eq!((health.blocks_since_pin, health.core_age_ms, health.epoch), (0, 322, 0));
    assert!(health.is_live(322) && !health.is_live(321));
}

#[test]
fn the_two_stalls_read_halted_and_down() {
    let halted = health().decode(&answer([3, 1, 1_797_581_591, 818_213_500, 1, 159, 96_181, 0])).unwrap();
    assert_eq!((halted.status, halted.reason), (Condition::Halted, Reason::Upgrade), "2026-12-18");
    let down = health().decode(&answer([2, 3, 1_798_077_395, 825_704_890, 1, 5_178, 3_600_039, 0])).unwrap();
    assert_eq!((down.status, down.reason), (Condition::Down, Reason::Unavailable), "2026-12-24");
    assert!(!halted.is_live(u64::MAX) && !down.is_live(u64::MAX));
}

#[test]
fn no_pin_and_unknown_codes_are_not_live() {
    let unpinned = health().decode(&answer([0; 8])).unwrap();
    assert!(!unpinned.is_live(u64::MAX), "height 0 is no pin");
    let other = health().decode(&answer([9, 300, 0, 1, 1, 0, 0, 0])).unwrap();
    assert_eq!((other.status, other.reason), (Condition::Other(9), Reason::Other(u8::MAX)));
    assert!(!other.is_live(u64::MAX));
    for code in 0..=5 {
        assert_eq!((Condition::from_code(code).code(), Reason::from_code(code).code()), (code, code));
    }
}

#[test]
fn it_reads_what_the_older_names_read() {
    let words = answer([2, 3, 1_798_077_395, 825_704_890, 1_798_075_707_916, 5_178, 3_600_039, 0]);
    let (new, old) = (health().decode(&words).unwrap(), crate::el1read::status().decode(&words).unwrap());
    assert_eq!(health().call, crate::el1read::status().call);
    assert_eq!((new.core_height, new.core_time_ms, new.core_age_ms), (old.height, old.time_ms, old.age_ms));
    assert_eq!((new.since, new.reason != Reason::None), (old.changed_at, old.halted));
}
