//! A report built by the byte table of Kinetiq's docs: no recorded one was public on 2026-12-24.

use super::*;

fn report(flags: u8) -> Vec<u8> {
    let mut bytes = vec![2, 0x01, 0x02, flags];
    bytes.extend_from_slice(&3u32.to_be_bytes());
    for value in [11u64, 12, 4_360_000_000_000, 50_000, 60_000, 70_000] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&(3u128 << 70).to_be_bytes());
    for value in [1_798_145_277_091u64, 826_750_029] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&[9; 32]);
    bytes
}

#[test]
fn every_field_is_read_from_its_bytes() {
    let bytes = report(0);
    assert_eq!(bytes.len(), REPORT_LENGTH);
    let fill = FillReport::decode(&bytes).unwrap();
    assert_eq!((fill.element, fill.seq, fill.step), (2, 258, 3));
    assert_eq!((fill.tid, fill.oid, fill.px, fill.sz), (11, 12, 4_360_000_000_000, 50_000));
    assert_eq!((fill.order_cum_sz, fill.cum_sz, fill.cum_quote), (60_000, 70_000, 3 << 70));
    assert_eq!((fill.time_ms, fill.core_height), (1_798_145_277_091, 826_750_029));
    assert_eq!(fill.placed_by, B256([9; 32]));
}

#[test]
fn flags_are_bits() {
    let flags = |bits| {
        let fill = FillReport::decode(&report(bits)).unwrap();
        [fill.is_final(), fill.is_crossed(), fill.is_terminal(), fill.is_stopped()]
    };
    assert_eq!(flags(0), [false; 4]);
    assert_eq!(flags(1 | 4), [true, false, true, false]);
    assert_eq!(flags(2 | 8), [false, true, false, true]);
}

#[test]
fn another_length_is_refused() {
    let bytes = report(0);
    assert_eq!(FillReport::decode(&bytes[1..]), None);
    assert_eq!(FillReport::decode(&[bytes, vec![0]].concat()), None);
}
