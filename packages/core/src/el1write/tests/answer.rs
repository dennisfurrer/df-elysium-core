//! Answers: five real ones delivered on Elysium testnet on 2026-12-24, and the digests viem computes
//! for made up ones. The batch digest was also held against five real batch answers that evening.

use crate::client::TESTNET_CHAIN_ID;
use crate::test_support::{address, el1_callbacks};
use crate::utils::hex;

use super::*;

const EMITTER: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";
/// `onVerdict` and `onBatchVerdict` calldata from viem 2.38.
const SINGLE_CALL: &str = "0xcee539e2abababababababababababababababababababababababababababababababab0000000000000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000003147344d000000000000000000000000000000000000000000000000000000000000c35000000000000000000000000000000000000000000000000000000000000000a00000000000000000000000000000000000000000000000000000000000000041111111111111111111111111111111111111111111111111111111111111111122222222222222222222222222222222222222222222222222222222222222221b00000000000000000000000000000000000000000000000000000000000000";
const BATCH_CALL: &str = "0x60df6ab0abababababababababababababababababababababababababababababababab0000000000000000000000000000000000000000000000000000000000000007000000000000000000000000000000000000000000000000000000003147344d00000000000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000000000000180000000000000000000000000000000000000000000000000000000000000020000000000000000000000000000000000000000000000000000000000000002800000000000000000000000000000000000000000000000000000000000000300000000000000000000000000000000000000000000000000000000000000000300000000000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000000003000000000000000000000000000000000000000000000000000000000000000200000000000000000000000000000000000000000000000000000000000000030000000000000000000000000000000000000000000000000000000000000005000000000000000000000000000000000000000000000000000000000000000600000000000000000000000000000000000000100000000000000000000000090000000000000000000000000000000000000000000000000000000000000003000000000000000000000000000000000000000000000000000000000000000700000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008000000000000000000000000000000000000000000000000000000000000000300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c3500000000000000000000000000000000000000000000000000000000000000041111111111111111111111111111111111111111111111111111111111111111122222222222222222222222222222222222222222222222222222222222222221b00000000000000000000000000000000000000000000000000000000000000";

/// Every real answer, one to a transaction.
fn real() -> Vec<Answer> {
    el1_callbacks().iter().flat_map(|input| dispatched(input)).collect()
}

#[test]
fn real_answers_read_from_their_transactions() {
    let answers = real();
    assert_eq!(answers.len(), 5);
    assert!(answers.iter().all(|answer| answer.receiver == address(EMITTER)));
    assert!(answers.iter().all(|answer| (answer.status, answer.filled_sz) == (Verdict::Accepted, 0)));
    let order = answers[1];
    assert_eq!(order.intent.to_hex(), "0xaf26ad01ad6cfd797b4c8297a13e1e092f48a8ad4ad603a0e93ba7ed1b108f8b");
    assert_eq!(order.core_height, 826_367_358, "the order placed by the recorded intent");
}

/// The link moved from agent number `0x22ef` to `0x7766` between the fourth and the fifth.
#[cfg(feature = "sign")]
#[test]
fn real_answers_are_signed_by_the_account_s_agent() {
    let account = address(EMITTER);
    let agents = [0x22ef, 0x22ef, 0x22ef, 0x22ef, 0x7766].map(|r| crate::el1write::agent::agent(account, account, r));
    for (answer, agent) in real().iter().zip(agents) {
        assert_eq!(Some(answer.signer(TESTNET_CHAIN_ID).unwrap()), agent, "{answer:?}");
    }
}

#[cfg(feature = "sign")]
#[test]
fn a_changed_answer_or_another_chain_recovers_someone_else() {
    let answer = real()[1];
    let agent = answer.signer(TESTNET_CHAIN_ID).unwrap();
    let changed = [
        Answer { status: Verdict::Rejected, ..answer },
        Answer { filled_sz: 1, ..answer },
        Answer { core_height: answer.core_height + 1, ..answer },
        Answer { receiver: Address::from_bytes([1; 20]), ..answer },
        Answer { intent: B256([1; 32]), ..answer },
    ];
    for other in changed {
        assert_ne!(other.signer(TESTNET_CHAIN_ID).ok(), Some(agent), "{other:?}");
    }
    assert_ne!(answer.signer(crate::client::MAINNET_CHAIN_ID).ok(), Some(agent));
    assert!(Answer { signature: [0; 65], ..answer }.signer(TESTNET_CHAIN_ID).is_err());
}

#[test]
fn a_receiver_s_calldata_reads_and_hashes_as_viem_has_it() {
    let calldata = hex::decode(SINGLE_CALL).unwrap();
    let answer = Answer::decode(address(EMITTER), &calldata).unwrap();
    assert_eq!((answer.intent, answer.status), (B256([0xab; 32]), Verdict::Accepted));
    assert_eq!((answer.core_height, answer.filled_sz, answer.signature[64]), (826_750_029, 50_000, 27));
    let digest = hex::encode_prefixed(&answer.digest(TESTNET_CHAIN_ID));
    assert_eq!(digest, "0x9b231b49d3715556cee614ee2680ecada8f86f6326e378d21b7f458a8441912c");
    assert!(Answer::decode(address(EMITTER), &hex::decode(BATCH_CALL).unwrap()).is_err(), "another hook");
    assert!(Answer::decode(address(EMITTER), &calldata[..100]).is_err());
}

#[test]
fn a_batch_reads_and_hashes_as_viem_has_it() {
    let calldata = hex::decode(BATCH_CALL).unwrap();
    let batch = BatchAnswer::decode(address(EMITTER), &calldata).unwrap();
    assert_eq!((batch.status, batch.elements.len()), (Verdict::Partial, 3));
    let last = Element { status: ElementStatus::Filled, key: (1 << 100) + 9, oid: 8, filled_sz: 50_000 };
    assert_eq!((batch.elements[1].status, batch.elements[2]), (ElementStatus::Error, last));
    let digest = hex::encode_prefixed(&batch.digest(TESTNET_CHAIN_ID).unwrap());
    assert_eq!(digest, "0xad1116e9fca701f78a4cf240134698f310b67fc96fa724d2599d5470b8a9fc58");

    // A list one shorter than the others: the length word of the client ids, from 3 to 2.
    let mut uneven = calldata;
    let keys = 4 + usize::from(uneven[4 + 4 * 32 + 31]) + usize::from(uneven[4 + 4 * 32 + 30]) * 256;
    assert_eq!(uneven[keys + 31], 3);
    uneven[keys + 31] = 2;
    assert!(BatchAnswer::decode(address(EMITTER), &uneven).is_err());
    let too_many = BatchAnswer { elements: vec![last; 256], ..batch };
    assert_eq!(too_many.digest(TESTNET_CHAIN_ID), None);
}

#[test]
fn several_answers_in_one_transaction_all_read() {
    let input = &el1_callbacks()[0];
    let one = &input[68..68 + 147];
    let dispatch = |items: &[u8]| DISPATCH.calldata(&[crate::client::Arg::Bytes(items)]);
    assert_eq!(&dispatch(one), input, "the layout is the whole of it");
    let twice = [one, one].concat();
    assert_eq!(dispatched(&dispatch(&twice)).len(), 2);
    let then_another_kind = [one, &[3, 1, 2]].concat();
    assert_eq!(dispatched(&dispatch(&then_another_kind)).len(), 1);
    assert_eq!(dispatched(&dispatch(&one[..146])), [], "cut short");
    assert_eq!(dispatched(&[0; 40]), [], "another call");
}

#[test]
fn a_batch_s_answer_travels_as_a_whole_call() {
    let calldata = hex::decode(BATCH_CALL).unwrap();
    let input = &el1_callbacks()[0];
    let one = &input[68..68 + 147];
    let dispatch = |items: &[u8]| DISPATCH.calldata(&[crate::client::Arg::Bytes(items)]);
    let length = u16::try_from(calldata.len()).unwrap().to_be_bytes();
    let batch = [&[CALL][..], address(EMITTER).bytes(), &[0, 1, 0xec, 0x30], &length, &calldata].concat();
    let expected = BatchAnswer::decode(address(EMITTER), &calldata).unwrap();
    assert_eq!(dispatched_batches(&dispatch(&batch)), std::slice::from_ref(&expected));

    let mixed = dispatch(&[one, &batch, one].concat());
    assert_eq!((dispatched(&mixed).len(), dispatched_batches(&mixed)), (2, vec![expected]));
    assert_eq!(dispatched_batches(&dispatch(&batch[..batch.len() - 1])), [], "cut short");
    assert_eq!(dispatched_batches(input), [], "no batch in it");
}

#[test]
fn the_dispatcher_is_the_published_one() {
    assert_eq!(VERDICT_DISPATCHER, address("0xbe24c17bd7737129602484d028338d8ca3d6dc64"));
}

/// Two deliveries on testnet, 2026-12-29. Their signer is the agent worked out from the receiver's link.
#[test]
fn real_fill_reports_are_signed_by_the_receivers_agent() {
    let file: serde_json::Value = serde_json::from_str(include_str!("../../../vectors/el1_fills.json")).unwrap();
    let mut seen = 0;
    for delivery in file.as_array().unwrap() {
        let input = crate::utils::hex::decode(delivery["input"].as_str().unwrap()).unwrap();
        for fill in dispatched_fills(&input) {
            seen += 1;
            let signer = fill.signer(TESTNET_CHAIN_ID).unwrap();
            assert_eq!(Some(signer), crate::el1write::agent::agent(fill.receiver, fill.receiver, 0x6482), "{fill:?}");
            assert!(fill.report.sz > 0 || fill.report.is_terminal(), "a report without a trade ends the order");
            let mut other = fill;
            other.fill[40] ^= 1;
            assert_ne!(other.signer(TESTNET_CHAIN_ID).ok(), Some(signer), "a changed report");
            assert_ne!(fill.signer(crate::client::MAINNET_CHAIN_ID).ok(), Some(signer));
        }
    }
    assert_eq!(seen, 2);
}
