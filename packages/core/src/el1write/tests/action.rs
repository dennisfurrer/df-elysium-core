//! Payloads against the lane's own encoders and a mined order, Elysium testnet, 2026-12-24.

use crate::el1write::intents;
use crate::test_support::{by_cast, el1_logs, text};
use crate::utils::hex;

use super::*;

const LONG: Order = Order {
    asset: 3,
    is_buy: true,
    limit_px: 4_360_000_000_000,
    sz: 50_000,
    reduce_only: false,
    tif: Tif::Gtc,
    cloid: 0,
};
const DEADLINE: Option<u64> = Some(1_798_150_000_000);

fn encoded(action: &Action) -> String {
    hex::encode_prefixed(&action.payload().unwrap())
}

fn by_lane(encoder: &str) -> String {
    text(&by_cast("writes", &format!("lane {encoder}"))[0]).to_owned()
}

#[test]
fn batches_are_what_the_lane_encodes() {
    let close = Order {
        asset: 4,
        is_buy: false,
        limit_px: 200_000_000_000,
        sz: 1_000_000,
        reduce_only: true,
        tif: Tif::Ioc,
        cloid: 9,
    };
    let orders = vec![LONG, close];
    assert_eq!(encoded(&Action::BatchPlace { orders, expires_after: None }), by_lane("encodeBatchLimitOrder"));
    let one = Action::BatchPlace { orders: vec![LONG], expires_after: DEADLINE };
    assert_eq!(encoded(&one), by_lane("encodeBatchLimitOrderDeadline"));

    let modifies = vec![Modify { target: 5, order: Order { cloid: 6, ..LONG } }];
    let batch = Action::BatchModify { modifies: modifies.clone(), expires_after: None };
    assert_eq!(encoded(&batch), by_lane("encodeBatchModify"));
    assert_eq!(
        encoded(&Action::BatchModify { modifies, expires_after: DEADLINE }),
        by_lane("encodeBatchModifyDeadline")
    );

    assert_eq!(encoded(&Action::BatchCancelByCloid(vec![(3, 5), (4, 6)])), by_lane("encodeBatchCancelByCloid"));
    assert_eq!(encoded(&Action::BatchCancelByOid(vec![(3, 123), (4, 124)])), by_lane("encodeBatchCancelByOid"));
}

#[test]
fn an_order_and_its_cancel_are_what_a_contract_sent() {
    let placed = &intents(&el1_logs(0))[0];
    let order = Order::new(3, true, "43600".parse().unwrap(), "0.0005".parse().unwrap(), Tif::Gtc).unwrap();
    assert_eq!(order, LONG);
    let logged = Order { cloid: placed.cloid(), ..order };
    assert_eq!(Action::Place(logged).payload().unwrap(), placed.payload, "the log has the client id it was given");
    assert_eq!((placed.payload.len(), action_id(&placed.payload)), (228, Some(1)));

    let canceled = &intents(&el1_logs(1))[0];
    let cancel = Action::CancelByCloid { asset: 3, cloid: placed.cloid() };
    assert_eq!((cancel.payload().unwrap(), action_id(&canceled.payload)), (canceled.payload.clone(), Some(11)));
}

#[test]
fn every_action_has_its_id_and_word_count() {
    let user = Address::from_bytes([7; 20]);
    let name = "desk-1".to_owned();
    let modify = Modify { target: 5, order: LONG };
    let actions = [
        (Action::Place(LONG), 1, 7),
        (Action::UsdClassTransfer { usd: 1_000_000, to_perp: true }, 7, 2),
        (Action::CancelByOid { asset: 3, oid: 1 }, 10, 2),
        (Action::CancelByCloid { asset: 3, cloid: 1 }, 11, 2),
        (Action::BorrowLend { operation: BorrowLendOp::Supply, token: 0, wei: 1 }, 15, 3),
        (Action::SetAbstraction { user, abstraction: Abstraction::Disabled }, 16, 2),
        (Action::Outcome { operation: OutcomeOp::SplitOutcome, question: 0, outcome: 5, wei: 1 }, 17, 4),
        (Action::Modify { modify, expires_after: None }, 0x01_0000, 9),
        (Action::UpdateLeverage { asset: 3, is_cross: true, leverage: 5 }, 0x01_0001, 3),
        (Action::UpdateIsolatedMargin { asset: 3, is_buy: true, add: false, usd: 1 }, 0x01_0002, 4),
        (Action::ScheduleCancel { time_ms: None }, 0x01_0003, 1),
        (Action::SubAccountTransfer { sub_account: user, deposit: true, usd: 1 }, 0x01_0004, 3),
        (Action::SubAccountSpotTransfer { sub_account: user, deposit: true, token: 0, wei: 1 }, 0x01_0005, 4),
        (Action::CreateSubAccount { name: name.clone() }, 0x01_0006, 1),
        (Action::ClaimRewards, 0x01_0007, 0),
        (Action::SetReferrer { code: name }, 0x01_0008, 1),
        (Action::ToggleBigBlocks { enable: true }, 0x01_0009, 1),
        (
            Action::AgentSendAsset {
                destination: user,
                sub_account: Address::from_bytes([0; 20]),
                source_dex: 0,
                destination_dex: u32::MAX,
                token: 0,
                wei: 1,
            },
            0x01_000a,
            6,
        ),
        (Action::RequestEvmContract { token: 5, contract: user, extra_wei_decimals: -2 }, 0x01_000b, 3),
    ];
    for (action, id, words) in actions {
        let payload = action.payload().unwrap();
        assert_eq!((action.id(), action_id(&payload)), (id, Some(id)), "{action:?}");
        assert_eq!(payload.len(), HEADER + words * 32, "{action:?}");
    }
}

#[test]
fn deadlines_names_and_signs_fill_their_words() {
    let modify = Modify { target: 5, order: LONG };
    let payload = Action::Modify { modify, expires_after: DEADLINE }.payload().unwrap();
    assert_eq!(payload[payload.len() - 8..], 1_798_150_000_000u64.to_be_bytes());
    assert_eq!(payload[HEADER + 31], 5, "the target comes first");
    let name = Action::CreateSubAccount { name: "desk-1".to_owned() }.payload().unwrap();
    assert_eq!((&name[HEADER..HEADER + 6], &name[HEADER + 6..]), (&b"desk-1"[..], &[0u8; 26][..]));
    let user = Address::from_bytes([7; 20]);
    let link = Action::RequestEvmContract { token: 5, contract: user, extra_wei_decimals: -2 }.payload().unwrap();
    assert_eq!((link[HEADER + 64], link[link.len() - 1]), (0xff, 0xfe));
}

#[test]
fn what_the_lane_would_refuse_is_refused_here() {
    let empty = Action::BatchPlace { orders: Vec::new(), expires_after: None };
    assert_eq!(empty.payload(), Err(BadAction::BatchCount(0)));
    let full = |count| Action::BatchCancelByOid(vec![(3, 1); count]).payload();
    assert!(full(MAX_BATCH).is_ok());
    assert_eq!(full(MAX_BATCH + 1), Err(BadAction::BatchCount(40)));
    let late = Action::BatchPlace { orders: vec![LONG], expires_after: Some(0) };
    assert_eq!(late.payload(), Err(BadAction::ZeroDeadline));
    assert_eq!(Action::ScheduleCancel { time_ms: Some(0) }.payload(), Err(BadAction::ZeroDeadline));
    for name in ["", "two words", "a-name-of-more-than-32-characters", "caf\u{e9}"] {
        let named = Action::SetReferrer { code: name.to_owned() }.payload();
        assert_eq!(named, Err(BadAction::Name(name.to_owned())));
    }
    assert!(Order::new(3, true, "0.000000001".parse().unwrap(), "1".parse().unwrap(), Tif::Gtc).is_err());
    assert_eq!(action_id(&[2, 0, 0, 1]), None, "another version");
    assert_eq!(action_id(&[1, 0, 0]), None);
}
