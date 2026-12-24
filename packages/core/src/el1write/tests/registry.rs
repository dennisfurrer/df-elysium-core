//! Registry calls against Kinetiq's selectors, and its answers on testnet, 2026-12-24.

use crate::el1write::Lane;
use crate::test_support::{address, el1, el1_logs, recorded, text};
use crate::utils::hex;

use super::*;

const EMITTER: &str = "0x33d185c9389587bd23a44d13e1f58270a4fff8f1";

#[test]
fn selectors_are_the_published_ones() {
    let published = [
        (LINK_OF, "529a5e26"),
        (SET_LINK, "aae8ce58"),
        (ADVANCE_HIGHEST_R, "ba52f45e"),
        (LANES, "8ead9394"),
        (IS_LANE, "c09cf64a"),
        (CALLBACK_COLLECTOR, "f32b499b"),
        (CALLBACK_COST_OF, "f0b3aae0"),
        (FILL_CALLBACK_COST, "b27b8fcd"),
        (MIN_CALLBACK_GAS, "b2177f9a"),
        (MAX_CALLBACK_GAS, "a8e224a4"),
        (MIN_CALLBACK_GAS_PRICE, "072e608f"),
    ];
    for (method, selector) in published {
        assert_eq!(hex::encode(&method.selector()), selector, "{}", method.signature);
    }
}

#[test]
fn a_link_reads_and_writes_the_registry_s_word() {
    let link = recorded(&link_of(address(EMITTER)), "writes", "registry linkOf(address)").unwrap();
    assert_eq!(link, Link { epoch: 0, highest_r: 0x7766, core_account: address(EMITTER) });
    let word = el1("writes", "registry encodeLink(uint32,uint32,address)");
    assert_eq!(hex::encode_prefixed(&link.to_word().to_be_bytes()), text(&word["answer"]), "as the registry packs it");
    let other = Link { epoch: 3, ..link };
    assert_eq!(Link::from_word(other.to_word()), Some(other));
    assert_eq!(set_link(&link).data[4..], link.to_word().to_be_bytes());
    assert_eq!((advance_highest_r(9).to, advance_highest_r(9).data[35]), (Some(REGISTRY), 9));
}

#[test]
fn no_link_is_none_and_a_bad_word_an_error() {
    assert_eq!(link_of(address(EMITTER)).decode(&[0; 32]).unwrap(), None);
    let mut above = [0u8; 32];
    above[3] = 1;
    assert!(link_of(address(EMITTER)).decode(&above).is_err());
}

#[test]
fn the_registry_knows_its_lanes_and_prices() {
    let known = recorded(&lanes(), "writes", "registry lanes()");
    assert_eq!(known, Lane::ALL.map(Lane::address));
    assert!(recorded(&is_lane(Lane::Canonical.address()), "writes", "registry isLane(address)"));
    let collector = recorded(&callback_collector(), "writes", "registry callbackCollector()");
    assert_eq!(collector, address("0xa2af9b4257c44dfa95a70b658e00706aa778017f"));
    assert_eq!(recorded(&min_callback_gas(), "writes", "registry minCallbackGas()"), 25_000);
    assert_eq!(recorded(&max_callback_gas(), "writes", "registry maxCallbackGas()"), 31_964_632);
    let price = recorded(&min_callback_gas_price(), "writes", "registry minCallbackGasPrice()");
    assert_eq!(price, U256::from(100_000_000u64), "0.1 gwei");
}

#[test]
fn quotes_go_by_the_action() {
    let quote = el1("writes", "registry callbackCostOf(bytes,uint64,uint64)");
    let data = hex::decode(text(&quote["data"])).unwrap();
    let payload = &data[4 + 4 * 32..4 + 4 * 32 + 228];
    let read = callback_cost(payload, 200_000, 200_000_000);
    let cost = recorded(&read, "writes", "registry callbackCostOf(bytes,uint64,uint64)");
    assert_eq!(cost, U256::from(48_758_000_000_000u64));
    let fill = fill_callback_cost(200_000, 200_000_000);
    let cost = recorded(&fill, "writes", "registry fillCallbackCost(uint64,uint64)");
    assert_eq!(cost, U256::from(48_981_400_000_000u64));
}

#[test]
fn a_rotation_logs_the_new_number() {
    let logs = el1_logs(2);
    let values = HIGHEST_R_ADVANCED.decode(&logs[0]).unwrap();
    assert_eq!((logs[0].address, values[0].as_address()), (REGISTRY, Some(address(EMITTER))));
    assert_eq!((values[1].as_u32(), values[2].as_u32()), (Some(0), Some(0x22ef)));
    let topic = "0xd4c6167d67bc4927834b4c709fffe7e13de75b2fe4a71a9be83d27e918f12fd4";
    assert_eq!(LINK_SET.topic().to_hex(), topic);
}
