//! EL1Write on Elysium testnet, simulated: nothing is sent. Every action is put to the live lane from
//! an account that is linked, the encoders are held against the lane's own, and the agents against
//! what the CoreAccounts on HyperEVM testnet answer and HyperCore testnet lists.

use df_elysium_core::client::native::Native;
use df_elysium_core::client::{BlockTag, Call, CallRequest, Http, HttpMethod, Read, ReadError, Request};
use df_elysium_core::el1write::{
    self, Abstraction, Action, BorrowLendOp, Lane, LaneError, Modify, Options, Order, OutcomeOp, Tif, agent,
};
use df_elysium_core::{Address, B256, Network, U256};

use crate::tap::{parent, reader};

/// A contract linked to a HyperCore account at its own address, both of someone else's.
const EMITTER: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";
const OTHER: &str = "0x2f15bca87b4657eea63b2cc1640e51d6a465206c";
/// Not linked.
const STRANGER: &str = "0x582528641b1eb420c57a335a747b374cd36d885d";

fn address(text: &str) -> Address {
    text.parse().unwrap()
}

async fn read<T>(name: &str, read: Read<T>) -> T {
    reader().read(&read).await.unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// What `call` would answer if `from` sent it.
async fn simulate(from: &str, call: &Call) -> Result<Vec<u8>, ReadError> {
    reader().read(&Read::raw(CallRequest::of(Some(address(from)), call), |answer| Ok(answer.to_vec()))).await
}

fn refused(result: Result<Vec<u8>, ReadError>) -> LaneError {
    let error = result.expect_err("the lane took it");
    el1write::lane_error(&error).unwrap_or_else(|| panic!("no lane error: {error}"))
}

fn order() -> Order {
    Order::new(3, true, "40000".parse().unwrap(), "0.001".parse().unwrap(), Tif::Gtc).unwrap()
}

/// A minute from now, by the chain's clock.
async fn soon() -> u64 {
    read("block_time_ms", df_elysium_core::el1read::block_time_ms()).await + 60_000
}

#[tokio::test]
#[ignore = "testnet"]
async fn the_lane_takes_every_action() {
    let user = address(EMITTER);
    let modify = Modify { target: 5, order: Order { cloid: 6, ..order() } };
    let at = Some(soon().await);
    let name = "desk-1".to_owned();
    let actions = [
        Action::Place(order()),
        Action::CancelByOid { asset: 3, oid: 1 },
        Action::CancelByCloid { asset: 3, cloid: 5 },
        Action::Modify { modify, expires_after: at },
        Action::BatchPlace { orders: vec![order(); 39], expires_after: None },
        Action::BatchPlace { orders: vec![order()], expires_after: at },
        Action::BatchModify { modifies: vec![modify; 2], expires_after: None },
        Action::BatchModify { modifies: vec![modify], expires_after: at },
        Action::BatchCancelByOid(vec![(3, 1), (4, 2)]),
        Action::BatchCancelByCloid(vec![(3, 1), (4, 2)]),
        Action::UpdateLeverage { asset: 3, is_cross: true, leverage: 5 },
        Action::UpdateIsolatedMargin { asset: 3, is_buy: true, add: true, usd: 1_000_000 },
        Action::ScheduleCancel { time_ms: at },
        Action::ScheduleCancel { time_ms: None },
        Action::UsdClassTransfer { usd: 1_000_000, to_perp: true },
        Action::SubAccountTransfer { sub_account: user, deposit: true, usd: 1_000_000 },
        Action::SubAccountSpotTransfer { sub_account: user, deposit: true, token: 0, wei: 1 },
        Action::CreateSubAccount { name: name.clone() },
        Action::ClaimRewards,
        Action::SetReferrer { code: name },
        Action::ToggleBigBlocks { enable: false },
        Action::BorrowLend { operation: BorrowLendOp::Supply, token: 0, wei: 1 },
        Action::SetAbstraction { user, abstraction: Abstraction::Disabled },
        Action::Outcome { operation: OutcomeOp::SplitOutcome, question: 0, outcome: 5, wei: 100_000_000 },
        Action::AgentSendAsset {
            destination: user,
            sub_account: Address::from_bytes([0; 20]),
            source_dex: 0,
            destination_dex: u32::MAX,
            token: 0,
            wei: 1,
        },
        Action::RequestEvmContract { token: 5, contract: user, extra_wei_decimals: 0 },
    ];
    for action in actions {
        let call = el1write::emit_intent(Lane::Canonical, &action.payload().unwrap());
        let id = simulate(EMITTER, &call).await.unwrap_or_else(|error| panic!("{action:?}: {error}"));
        assert_eq!(id.len(), 32, "{action:?}");
    }
}

#[tokio::test]
#[ignore = "testnet"]
async fn both_lanes_take_depth_and_options() {
    let payload = Action::Place(order()).payload().unwrap();
    let price = read("price", el1write::min_callback_gas_price()).await.to_u64().unwrap() * 2;
    let cost = read("cost", el1write::callback_cost(&payload, 200_000, price)).await;
    let fill = read("fill cost", el1write::fill_callback_cost(200_000, price)).await;
    let options = Options {
        confirmations: 2,
        callback_to: Some(address(EMITTER)),
        callback_gas_limit: 200_000,
        callback_gas_price: price,
        max_verdict_fee: cost,
        max_fill_fee: fill,
        max_fills: 2,
        fill_gas_limit: 200_000,
        ..Options::default()
    };
    for lane in Lane::ALL {
        let deeper = el1write::emit_intent_with_confirmations(lane, &payload, 2);
        assert_eq!(simulate(EMITTER, &deeper).await.unwrap().len(), 32);
        let asked = el1write::emit_intent_with_options(lane, &payload, &Options::default(), U256::ZERO);
        assert_eq!(simulate(EMITTER, &asked).await.unwrap().len(), 32, "options that ask for nothing");
        // The value is the caller's to have, so an account without it is refused by its balance, not
        // by the lane: a callback paid for from what the lane already holds shows the options pass.
        let short = el1write::emit_intent_with_options(lane, &payload, &options, U256::ZERO);
        let balance = read("balance", el1write::callback_balance(lane, address(EMITTER))).await;
        match balance >= options.reserve(0).unwrap() {
            true => assert_eq!(simulate(EMITTER, &short).await.unwrap().len(), 32),
            false => assert_eq!(refused(simulate(EMITTER, &short).await).name(), "CallbackEscrowInsufficient"),
        }
    }
}

#[tokio::test]
#[ignore = "testnet"]
async fn refusals_have_names() {
    let payload = Action::Place(order()).payload().unwrap();
    let lane = Lane::Canonical;
    let unlinked = refused(simulate(STRANGER, &el1write::emit_intent(lane, &payload)).await);
    assert_eq!((unlinked.name(), unlinked.args[0].as_address()), ("LinkNotSet", Some(address(STRANGER))));
    let cut = refused(simulate(EMITTER, &el1write::emit_intent(lane, &payload[..196])).await);
    assert_eq!(cut.name(), "MalformedAction");
    assert!(cut.args[0].as_str().unwrap().contains("7 words"), "{cut:?}");
    let deep = refused(simulate(EMITTER, &el1write::emit_intent_with_confirmations(lane, &payload, 65)).await);
    assert_eq!(deep.name(), "ConfirmationsTooDeep");
    let elsewhere = Options {
        callback_to: Some(address(STRANGER)),
        callback_gas_limit: 200_000,
        callback_gas_price: 200_000_000,
        max_verdict_fee: U256::from(100_000_000_000_000u64),
        ..Options::default()
    };
    let wrong = el1write::emit_intent_with_options(lane, &payload, &elsewhere, U256::ZERO);
    assert_eq!(refused(simulate(EMITTER, &wrong).await).name(), "CallbackNotToCaller");
    let back = el1write::advance_highest_r(1);
    assert_eq!(refused(simulate(EMITTER, &back).await).name(), "IndexNotMonotonic");
}

#[tokio::test]
#[ignore = "testnet"]
async fn a_plain_wallet_can_link_itself() {
    let link = el1write::Link { epoch: 0, highest_r: 0, core_account: address(STRANGER) };
    assert_eq!(simulate(STRANGER, &el1write::set_link(&link)).await.unwrap(), Vec::<u8>::new());
}

#[tokio::test]
#[ignore = "testnet"]
async fn the_registry_and_the_lanes_answer() {
    let account = address(EMITTER);
    let link = read("link_of", el1write::link_of(account)).await.expect("no longer linked");
    assert_eq!((link.epoch, link.core_account), (0, account));
    assert_eq!(read("link_of, none", el1write::link_of(address(STRANGER))).await, None);
    assert_eq!(read("lanes", el1write::lanes()).await, Lane::ALL.map(Lane::address));
    assert!(read("is_lane", el1write::is_lane(Lane::Attested.address())).await);
    assert_ne!(read("collector", el1write::callback_collector()).await, Address::from_bytes([0; 20]));
    let (least, most) =
        (read("min gas", el1write::min_callback_gas()).await, read("max gas", el1write::max_callback_gas()).await);
    assert!(least > 0 && least < most, "{least} {most}");
    let payload = Action::Place(order()).payload().unwrap();
    for lane in Lane::ALL {
        let instance = read("submitter_in_force", el1write::submitter_in_force(lane, account)).await;
        assert_ne!(instance, B256::default());
        let declared = read("submitters", el1write::submitters(lane, account)).await;
        let follows = read("follows_operator", el1write::follows_operator(lane, account)).await;
        assert_eq!(follows, declared.in_force == B256::default(), "{declared:?}");
        read("callback_refundable", el1write::callback_refundable(lane, account)).await;
        let id = read("next_intent_id", el1write::next_intent_id(lane, account, &payload)).await;
        assert!(el1write::cloid_for(id) > 1, "{id:?}");
    }
}

/// HyperCore testnet's agents of an account, as its public API lists them.
async fn agents(account: Address) -> Vec<Address> {
    let request = Request {
        method: HttpMethod::Post,
        url: format!("{}/info", Network::Testnet.hyperliquid().api_url()),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: format!(r#"{{"type":"extraAgents","user":"{account}"}}"#).into_bytes(),
    };
    let answer = Native::new().send(request).await.unwrap();
    let list: serde_json::Value = serde_json::from_str(&answer.text()).unwrap();
    list.as_array().unwrap().iter().map(|one| address(one["address"].as_str().unwrap())).collect()
}

#[tokio::test]
#[ignore = "testnet"]
async fn an_account_s_agent_is_the_one_we_derive() {
    let hyperevm = parent();
    for account in [address(EMITTER), address(OTHER)] {
        let state = agent::account_state(account).on(&hyperevm, BlockTag::Latest).await.unwrap();
        assert_eq!((state.shard, state.epoch, state.model), (agent::shard(account), 0, 0), "{state:?}");
        assert_eq!(agent::parent_key(state.shard), Some(state.parent), "the table is out of date");
        let ours = agent::agent(&state.parent, state.emitter, account, state.highest_r).unwrap();
        assert_eq!(ours, state.last_agent);
        assert!(agents(account).await.contains(&ours), "HyperCore does not list {ours}");
        let next = state.highest_r + 1;
        let theirs = agent::agent_on_chain(account, next).on(&hyperevm, BlockTag::Latest).await.unwrap();
        assert_eq!(agent::agent(&state.parent, state.emitter, account, next), Some(theirs), "one not made yet");
    }
}
