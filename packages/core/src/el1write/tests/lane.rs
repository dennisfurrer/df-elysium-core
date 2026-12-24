//! Lane calls against Kinetiq's selectors, and its answers on testnet, 2026-12-24.

use crate::el1write::Action;
use crate::test_support::{address, by_cast, el1, recorded, text};
use crate::utils::hex;

use super::*;

const EMITTER: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";

/// The recorded order: buy 0.0005 BTC at 43,600.
fn order() -> Vec<u8> {
    let recorded = el1("writes", "lane nextIntentId(address,bytes)");
    let data = hex::decode(text(&recorded["data"])).unwrap();
    data[4 + 3 * 32..4 + 3 * 32 + 228].to_vec()
}

#[test]
fn selectors_are_the_published_ones() {
    let published = [
        (EMIT_INTENT, "4ca7fe31"),
        (EMIT_INTENT_WITH_CONFIRMATIONS, "aca02ebd"),
        (EMIT_INTENT_WITH_OPTIONS, "06972d5e"),
        (NEXT_INTENT_ID, "c99ae859"),
        (SUBMITTER_IN_FORCE, "a003caa0"),
        (SUBMITTER_OF, "84268288"),
        (FOLLOWS_OPERATOR, "4659f742"),
        (FOLLOW_OPERATOR, "c2019053"),
        (DECLARE_SUBMITTER, "cb740b3d"),
        (CALLBACK_BALANCE_OF, "8c3899d6"),
        (CALLBACK_REFUNDABLE_OF, "bdbb5a8b"),
        (FUND_CALLBACKS, "06b60c3c"),
        (WITHDRAW_CALLBACKS, "c31b19b0"),
    ];
    for (method, selector) in published {
        assert_eq!(hex::encode(&method.selector()), selector, "{}", method.signature);
    }
}

#[test]
fn an_intent_is_the_payload_as_bytes() {
    let call = emit_intent(Lane::Canonical, &order());
    let refused = el1("writes", "lane emitIntent unlinked");
    assert_eq!(hex::encode_prefixed(&call.data), text(&refused["data"]), "as cast encodes it");
    assert_eq!((call.to, call.value), (Some(Lane::Canonical.address()), U256::ZERO));
    let later = emit_intent_with_confirmations(Lane::Attested, &order(), 2);
    assert_eq!((later.to, later.data[4 + 31], later.data[4 + 63]), (Some(Lane::Attested.address()), 0x40, 2));
}

#[test]
fn options_sit_between_the_offset_and_the_payload() {
    let to = address(EMITTER);
    let options = Options {
        confirmations: 1,
        callback_to: Some(to),
        callback_gas_limit: 200_000,
        blocking: true,
        add_fills: 9,
        ..Options::default()
    };
    let call = emit_intent_with_options(Lane::Canonical, &order(), &options, U256::from(5u64));
    let word = |index: usize| &call.data[4 + index * 32..4 + (index + 1) * 32];
    assert_eq!((U256::from_be_slice(word(0)), word(1)[31]), (Some(U256::from(13u64 * 32)), 1));
    assert_eq!((&word(2)[12..], U256::from_be_slice(word(3))), (&to.bytes()[..], Some(U256::from(200_000u64))));
    assert_eq!((word(8)[31], word(12)[31]), (1, 9));
    assert_eq!(U256::from_be_slice(word(13)), Some(U256::from(228u64)), "the payload's length");
    assert_eq!((call.data.len(), call.value), (4 + 14 * 32 + 256, U256::from(5u64)));
}

#[test]
fn answers_read_what_cast_reads() {
    let lane = Lane::Canonical;
    let account = address(EMITTER);
    let id = recorded(&next_intent_id(lane, account, &order()), "writes", "lane nextIntentId(address,bytes)");
    assert_eq!(id.to_hex(), text(&by_cast("writes", "lane nextIntentId(address,bytes)")[0]));
    let instance = recorded(&submitter_in_force(lane, account), "writes", "lane submitterInForce(address)");
    assert_eq!(instance.to_hex(), "0x9f29b7aeb519839710cd7efa6164a8613142d848e53047a5e8a35113c7fb2512");
    let declared = recorded(&submitters(lane, account), "writes", "lane submitterOf(address)");
    assert_eq!((declared.in_force, declared.not_before_parent), (B256::default(), 0), "zero while it follows");
    assert!(recorded(&follows_operator(lane, account), "writes", "lane followsOperator(address)"));
    let balance = recorded(&callback_balance(lane, account), "writes", "lane callbackBalanceOf(address)");
    assert_eq!(balance, U256::from(332_045_900_000_000u64));
    let unsettled = recorded(&callback_refundable(lane, account), "writes", "lane callbackRefundableOf(address)");
    assert_eq!(unsettled, U256::ZERO);
}

#[test]
fn balances_and_submitters_change_by_call() {
    let account = address(EMITTER);
    let funded = fund_callbacks(Lane::Attested, account, U256::from(7u64));
    assert_eq!((funded.value, &funded.data[16..36]), (U256::from(7u64), &account.bytes()[..]));
    let back = withdraw_callbacks(Lane::Canonical, U256::from(7u64));
    assert_eq!((back.value, back.data[35]), (U256::ZERO, 7));
    let revoked = revoke_submitter(Lane::Canonical, 9);
    assert_eq!((&revoked.data[4..36], revoked.data[67]), (&[0u8; 32][..], 9));
    assert_eq!(follow_operator(Lane::Canonical, 9).data[35], 9);
}

#[test]
fn lanes_are_known_by_their_address() {
    assert_eq!(Lane::Canonical.address().to_hex(), "0x0000000000000000000000000000000000003333");
    assert_eq!(Lane::at(Lane::Attested.address()), Some(Lane::Attested));
    assert_eq!(Lane::at(crate::el1write::REGISTRY), None);
    assert!(Action::ClaimRewards.payload().is_ok());
}
