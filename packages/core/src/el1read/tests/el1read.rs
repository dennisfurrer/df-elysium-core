//! EL1Read against Elysium testnet's own bytes, read on 2026-12-18: `startBlock` inputs and
//! `status()` answers around the HyperCore stall at blocks 36849844 to 36850005, and the revert
//! every read gets.

use crate::utils::hex;

use super::*;

fn bytes(text: &str) -> Vec<u8> {
    hex::decode(text).unwrap()
}

/// Block 36850006's `startBlock` arguments: no parent base fee, HyperEVM block 72565858, Elysium
/// block 36850006, 2 s since the last.
const ARGS: &str = "0x6bf6a42d0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000453446200000000000000000000000000000000000000000000000000000000023249560000000000000000000000000000000000000000000000000000000000000002";

/// The arguments, then `tail`.
fn with(tail: &str) -> Vec<u8> {
    bytes(&format!("{ARGS}{tail}"))
}

/// Block 36850006: the first stamp after the stall.
fn input_36850006() -> Vec<u8> {
    with("0202191c454c315200000000023249560000000030c4f3a8000001a28837453b")
}

#[test]
fn a_stamp_names_the_hypercore_block_and_time() {
    let header = parse(&input_36850006()).unwrap();
    assert_eq!((header.version, header.millis), (2, 537));
    let stamp = *header.stamp().unwrap();
    assert_eq!(stamp, Stamp { block: 36_850_006, height: 818_213_800, time_ms: 1_797_581_653_307 });
    let time = header.time_ms(0x6b24_eb55).unwrap();
    assert_eq!(time, 1_797_581_653_537);
    assert_eq!(stamp.age_ms(time), 230, "what status() reported at the same block");
}

#[test]
fn the_state_change_record_and_the_empty_one_parse() {
    let changed = "0x6bf6a42d0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000453444c00000000000000000000000000000000000000000000000000000000023248f1000000000000000000000000000000000000000000000000000000000000000102029d0d454c315300000000023248f101";
    let header = parse(&bytes(changed)).unwrap();
    assert_eq!((header.millis, &header.record), (669, &Record::StateChange { block: 36_849_905, code: 1 }));
    assert_eq!(header.stamp(), None);

    let empty = parse(&with("02007300")).unwrap();
    assert_eq!(empty.record, Record::Empty);
}

#[test]
fn a_block_from_the_delayed_inbox_and_the_fork_s_first_carry_none() {
    let deposit = "0x6bf6a42d0000000000000000000000000000000000000000000000000000000005f5e100000000000000000000000000000000000000000000000000000000000453c01b00000000000000000000000000000000000000000000000000000000023346e40000000000000000000000000000000000000000000000000000000000000000";
    assert_eq!(parse(&bytes(deposit)), None);
    assert_eq!(parse(&input_36850006()[1..]), None, "not startBlock");
    let mut cut = input_36850006();
    cut.truncate(cut.len() - 1);
    assert_eq!(parse(&cut), None, "a record shorter than its length");
}

#[test]
fn an_unknown_tag_is_kept() {
    let header = parse(&with("02000105454c315801")).unwrap();
    assert_eq!(header.record, Record::Other { tag: *b"EL1X", body: vec![1] });
}

#[test]
fn status_reads_fresh_and_stale() {
    let fresh = "0x00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000006b24eb550000000000000000000000000000000000000000000000000000000030c4f3a8000000000000000000000000000000000000000000000000000001a28837453b000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000e60000000000000000000000000000000000000000000000000000000000000000";
    let read = status();
    assert_eq!(read.call.to, Some(STATUS));
    assert_eq!(hex::encode_prefixed(&read.call.data), "0x200d2ed2");
    let status = read.decode(&bytes(fresh)).unwrap();
    assert_eq!(
        status,
        Status {
            state: State::Fresh,
            halted: false,
            changed_at: 1_797_581_653,
            height: 818_213_800,
            time_ms: 1_797_581_653_307,
            blocks_since_update: 0,
            age_ms: 230,
            last: U256::ZERO,
        }
    );

    let stale = "0x00000000000000000000000000000000000000000000000000000000000000030000000000000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000006b24eb170000000000000000000000000000000000000000000000000000000030c4f27c000000000000000000000000000000000000000000000000000001a28835b556000000000000000000000000000000000000000000000000000000000000009f00000000000000000000000000000000000000000000000000000000000177b50000000000000000000000000000000000000000000000000000000000000000";
    let status = read.decode(&bytes(stale)).unwrap();
    assert_eq!(
        (status.state, status.halted, status.blocks_since_update, status.age_ms),
        (State::Stale, true, 159, 96_181)
    );
    assert_eq!(State::from_code(2), State::Other(2));
    assert_eq!(State::Stale.code(), 3);
}

#[test]
fn the_unavailable_revert_reads_its_reason() {
    let data = bytes("0xf879cf5f0000000000000000000000000000000000000000000000000000000000000002");
    assert_eq!(unavailable_reason(&data), Some(2));
    assert_eq!(unavailable_reason(&data[..35]), None);
    assert_eq!(&crate::utils::keccak256(b"EL1ReadUnavailable(uint8)")[..4], &UNAVAILABLE);
    let probe = probe();
    assert_eq!((probe.call.to, probe.call.data.is_empty()), (Some(FIRST), true));
}

#[test]
fn the_read_range_is_0x800_to_0x8ff() {
    assert_eq!(FIRST.to_hex(), "0x0000000000000000000000000000000000000800");
    assert_eq!(LAST.to_hex(), "0x00000000000000000000000000000000000008ff");
    assert_eq!(STATUS.to_hex(), "0x0000000000000000000000000000000000000e15");
    assert!(is_read_address(FIRST) && is_read_address(LAST));
    assert!(!is_read_address(STATUS) && !is_read_address(crate::nitro::ARB_SYS));
}
