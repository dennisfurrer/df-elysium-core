//! The code's offsets, and its answers read back. The live suite runs it on testnet.

use crate::el1read::{health, mark_px};

use super::*;

#[test]
fn the_code_jumps_where_it_says() {
    let code = code();
    assert_eq!((code.len(), code[1], code[6]), (85, 85, 85), "the records start after it");
    assert_eq!((code[13], code[78]), (0x5b, 0x5b), "both targets are JUMPDESTs");
}

#[test]
fn a_record_is_a_word_and_the_calldata() {
    let read = gather([&mark_px(3).call, &health().call]).unwrap();
    assert_eq!(read.call.to, None, "it runs as init code");
    let records = &read.call.data[85..];
    let mut head = vec![0, 0, 0, 0, 0, 3, 0x0d, 0x40, 0, 0, 0, 32];
    head.extend_from_slice(mark_px(3).call.to.unwrap().bytes());
    assert_eq!(records[..32], head);
    assert_eq!(records[32..64], mark_px(3).call.data);
    assert_eq!((records.len(), records[75]), (64 + 32 + 4, 4));
}

#[test]
fn answers_of_any_length_read_back() {
    let record = |success: u8, data: &[u8]| {
        let mut word = [0u8; 32];
        word[15] = success;
        word[31] = data.len() as u8;
        [&word, data].concat()
    };
    let read = gather([]).unwrap();
    let answer = [record(1, &[7; 32]), record(0, &[]), record(1, &[1, 2, 3])].concat();
    let found = read.decode(&answer).unwrap();
    assert_eq!(
        found.iter().map(|one| (one.success, one.data.len())).collect::<Vec<_>>(),
        [(true, 32), (false, 0), (true, 3)]
    );
    assert!(read.decode(&answer[..answer.len() - 1]).is_err());
    assert!(read.decode(&answer[..40]).is_err());
}

#[test]
fn what_no_node_takes_is_refused() {
    let long = CallRequest::to(super::super::HEIGHT, vec![0; 65_536]);
    assert!(gather([&long]).is_none());
    assert!(gather([&CallRequest::default()]).is_none(), "no address");
    let half = CallRequest::to(super::super::HEIGHT, vec![0; 30_000]);
    assert!(gather([&half]).is_some());
    assert!(gather([&half, &half]).is_none(), "more than 49,152 bytes");
}
